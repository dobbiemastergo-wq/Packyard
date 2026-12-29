//! Worlds that someone downloaded, as a zip or a folder, and wants to play in a
//! pack.

use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
};

use serde::Serialize;
use walkdir::WalkDir;

use super::{
    Store,
    backups::{WORLDS, copy},
    read_pack,
    world_ids::forget_id,
    worlds::{Staged, free_name, name_of},
};
use crate::{
    Error, Result,
    archive::Archive,
    join::can_open,
    level::{self, Level},
    paths::file_name_for,
    versions::is_newer,
};

const LEVEL: &str = "level.dat";
/// How many folders deep a world can be in what was downloaded.
const DEEP: usize = 3;
/// Someone can drop their whole disk.
const MAX_LOOK: usize = 20_000;
/// These say that a zip is a pack, which can have worlds in it.
const PACKS: [&str; 3] = ["modrinth.index.json", "manifest.json", "instance.cfg"];

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Map {
    pub path: PathBuf,
    /// Names of the worlds in it.
    pub names: Vec<String>,
    /// The Minecraft version of a world that is newer than the pack's.
    pub newer: Option<String>,
}

/// What some files and folders turned out to be.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Sorted {
    pub maps: Vec<Map>,
    /// Why these maps can't be used.
    pub refused: Vec<String>,
    /// What isn't a map.
    pub others: Vec<PathBuf>,
}

/// A world in a download.
struct Found {
    /// Where it is: a folder on the disk, or the start of the names in the zip.
    at: String,
    /// What to call its folder.
    folder: String,
    level: Level,
}

impl Store {
    /// Finds the worlds among files and folders on this PC. Changes nothing.
    pub fn sort_maps(&self, id: &str, paths: &[PathBuf]) -> Result<Sorted> {
        let minecraft = read_pack(&self.folder(id)?)?.minecraft;
        let mut sorted = Sorted::default();
        for path in paths {
            let path = world_of(path);
            let found = match look(&path) {
                Ok(found) => found,
                Err(why) => {
                    sorted.refused.push(format!("{} {why}", label(&path)));
                    continue;
                }
            };
            if found.is_empty() {
                sorted.others.push(path);
                continue;
            }
            let names = found.iter().map(|f| name_of(&f.level, &f.folder));
            let versions = found.iter().filter_map(|f| f.level.minecraft.clone());
            let newest = versions.reduce(|a, b| if is_newer(&b, &a) { b } else { a });
            sorted.maps.push(Map {
                names: names.collect(),
                newer: newest.filter(|version| is_newer(version, &minecraft)),
                path,
            });
        }
        Ok(sorted)
    }

    /// Puts the worlds in a download in the pack, beside those that are there.
    /// Returns their names.
    pub fn add_map(&self, id: &str, path: &Path) -> Result<Vec<String>> {
        let pack = self.ready_for_worlds(id)?;
        let path = world_of(path);
        let found = look(&path).map_err(|why| Error::msg(format!("{} {why}", label(&path))))?;
        if found.is_empty() {
            return Err(Error::msg(format!("{} has no world in it", label(&path))));
        }
        let temp = Staged::new(&pack)?;
        let mut zip = if path.is_file() {
            Some(Archive::open(&path)?)
        } else {
            None
        };
        for (i, world) in found.iter().enumerate() {
            let to = temp.0.join(i.to_string());
            match &mut zip {
                Some(zip) => zip.unpack(&to, |name| {
                    let inner = name.strip_prefix(&world.at)?;
                    (inner != "session.lock").then(|| inner.to_owned())
                })?,
                None => copy(Path::new(&world.at), &to)?,
            }
            forget_id(&to)?;
        }

        self.ready(id)?;
        let saves = pack.join("files").join(WORLDS);
        fs::create_dir_all(&saves)?;
        let mut names = Vec::new();
        for (i, world) in found.iter().enumerate() {
            let folder = free_name(&saves, &world.folder);
            fs::rename(temp.0.join(i.to_string()), saves.join(&folder))?;
            names.push(name_of(&world.level, &folder));
        }
        Ok(names)
    }
}

fn label(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// Someone who unpacked a map can point at the file in it that makes it a world.
fn world_of(path: &Path) -> PathBuf {
    let parent = path.parent().filter(|_| path.ends_with(LEVEL));
    parent.unwrap_or(path).to_owned()
}

/// The worlds in a zip or folder. An error is the rest of a sentence that starts
/// with the name of the file.
fn look(path: &Path) -> std::result::Result<Vec<Found>, &'static str> {
    const DAMAGED: &str = "has a world in it that is damaged, or not completely downloaded.";
    const BEDROCK: &str = "is a map for Minecraft: Bedrock Edition. Packs are for Java Edition.";
    let ending = path.extension().unwrap_or_default().to_ascii_lowercase();
    if path.is_file() && ending == "mcworld" {
        return Err(BEDROCK);
    }
    let own = path.file_name().unwrap_or_default().to_string_lossy();
    if path.is_dir() {
        let mut all: Vec<PathBuf> = Vec::new();
        let entries = WalkDir::new(path).max_depth(DEEP).sort_by_file_name();
        for entry in entries.into_iter().take(MAX_LOOK).flatten() {
            if entry.file_name() == LEVEL && entry.file_type().is_file() {
                all.extend(entry.path().parent().map(Path::to_owned));
            }
        }
        let inside = |a: &PathBuf, b: &PathBuf| a != b && a.starts_with(b);
        let outer = all.iter().filter(|a| !all.iter().any(|b| inside(a, b)));
        return outer
            .map(|folder| {
                let level = level::read(&folder.join(LEVEL));
                let bedrock = folder.join("db").is_dir();
                Ok(Found {
                    level: level.ok_or(if bedrock { BEDROCK } else { DAMAGED })?,
                    // What can't be written as text can't be found back either.
                    at: folder.to_str().ok_or(DAMAGED)?.to_owned(),
                    folder: folder_name(&label(folder)),
                })
            })
            .collect();
    }
    if ending != "zip" {
        return Ok(Vec::new());
    }
    // Something else says what is wrong with a zip that can't be opened.
    let Ok(mut zip) = Archive::open(path) else {
        return Ok(Vec::new());
    };
    if zip.names().iter().any(|n| PACKS.contains(&n.as_str())) {
        return Ok(Vec::new());
    }
    let starts = zip.names().iter().filter_map(|n| n.strip_suffix(LEVEL));
    let starts: Vec<String> = starts
        .filter(|s| s.is_empty() || s.ends_with('/'))
        .filter(|s| s.matches('/').count() <= DEEP && !s.starts_with("__MACOSX/"))
        .map(str::to_owned)
        .collect();
    let inside = |a: &str, b: &str| a != b && a.starts_with(b);
    let outer = starts
        .iter()
        .filter(|a| !starts.iter().any(|b| inside(a, b)));
    let own = own.strip_suffix(".zip").unwrap_or(&own);
    outer
        .map(|at| {
            let level = zip.read(&format!("{at}{LEVEL}")).ok().flatten();
            let level = level.and_then(|l| level::read_from(Cursor::new(l)));
            let db = format!("{at}db/");
            let bedrock = zip.names().iter().any(|n| n.starts_with(&db));
            let folder = at.trim_end_matches('/').rsplit('/').next();
            Ok(Found {
                level: level.ok_or(if bedrock { BEDROCK } else { DAMAGED })?,
                folder: folder_name(folder.filter(|f| !f.is_empty()).unwrap_or(own)),
                at: at.clone(),
            })
        })
        .collect()
}

/// A name that Windows accepts, and that the game can go straight to.
fn folder_name(name: &str) -> String {
    let name = file_name_for(name);
    if can_open(&name) { name } else { "Map".into() }
}
