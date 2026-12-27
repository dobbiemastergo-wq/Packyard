use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{Origin, Source, Store, added, origin::Known, read_pack, write_pack, zipping};
use crate::{
    Api, Error, Pack, Progress, Result, ServerPack,
    api::hash_file,
    archive::Archive,
    content::{list_rest, own_mod},
    curseforge::{self, same_name},
    mrpack, other_packs,
    paths::safe_file_name,
    server_pack,
};

pub(super) const MISSING: &str = "missing.json";

#[derive(Debug, Serialize)]
pub struct Imported {
    pub pack: Pack,
    /// What the player has to download.
    pub missing: Vec<Missing>,
    pub note: Option<String>,
}

/// Something a pack should have, that only its CurseForge page offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Missing {
    /// Nothing when the pack file doesn't say.
    pub name: Option<String>,
    pub page: String,
    /// The folder it belongs in.
    pub folder: String,
    /// Its numbers on CurseForge, from the pack file.
    pub project: Option<u64>,
    pub file: Option<u64>,
}

/// Where a pack stands after a download was looked for or added.
#[derive(Debug, Serialize)]
pub struct Collected {
    pub pack: Pack,
    pub missing: Vec<Missing>,
    /// Names of what was added just now.
    pub added: Vec<String>,
}

impl Store {
    pub async fn import(&self, api: &Api, file: &Path, progress: Progress<'_>) -> Result<Pack> {
        Ok(self.import_any(api, file, progress).await?.pack)
    }

    /// Makes a pack from any kind of pack file. What is in it decides, not its name.
    pub async fn import_any(
        &self,
        api: &Api,
        file: &Path,
        progress: Progress<'_>,
    ) -> Result<Imported> {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let source = Source::File {
            name: name.into_owned(),
            sha512: hash_file(file)?.1,
        };
        self.import_as(api, file, source, progress).await
    }

    pub(super) async fn import_as(
        &self,
        api: &Api,
        file: &Path,
        source: Source,
        progress: Progress<'_>,
    ) -> Result<Imported> {
        let temp = self.temp()?;
        let imported = unpack(api, file, &temp.path, source, progress).await?;
        temp.keep_as(&self.root.join(&imported.pack.id))?;
        Ok(imported)
    }

    /// Makes a zip with what a server for this pack needs. With `host` it can also
    /// be started on this PC.
    pub async fn make_server(
        &self,
        api: &Api,
        id: &str,
        extras: Option<&[String]>,
        host: bool,
        to: &Path,
    ) -> Result<ServerPack> {
        let (pack, game, extras) = self.parts(id, extras)?;
        let missing = self.missing(id)?;
        server_pack::make(api, &pack, &missing, &game, &extras, host, to).await
    }

    pub fn missing(&self, id: &str) -> Result<Vec<Missing>> {
        match fs::read(self.folder(id)?.join(MISSING)) {
            Ok(text) => Ok(serde_json::from_slice(&text)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e.into()),
        }
    }

    /// Stops asking for something the pack misses.
    pub fn skip_missing(&self, id: &str, page: &str) -> Result<Vec<Missing>> {
        let mut missing = self.missing(id)?;
        missing.retain(|m| m.page != page);
        write_missing(&self.free(id)?, &missing)?;
        Ok(missing)
    }

    /// Adds a file the player downloaded for something the pack misses.
    pub async fn add_download(
        &self,
        api: &Api,
        id: &str,
        page: &str,
        file: &Path,
    ) -> Result<Collected> {
        self.ready(id)?;
        let missing = self.missing(id)?;
        let wanted = missing.iter().find(|m| m.page == page);
        let wanted = wanted.ok_or_else(|| Error::msg("The pack already has that file"))?;
        self.put_in(api, id, vec![(wanted.clone(), file.to_owned())])
            .await
    }

    /// Looks for files that were downloaded after `since`, and adds the ones the
    /// pack misses. `opened` is the page the player opened last.
    pub async fn collect_downloads(
        &self,
        api: &Api,
        id: &str,
        downloads: &Path,
        since: SystemTime,
        opened: &str,
    ) -> Result<Collected> {
        let pack = self.get(id)?;
        let missing = self.missing(id)?;
        let mut found: Vec<(Missing, PathBuf)> = Vec::new();
        for file in new_files(downloads, since) {
            let free = |m: &&Missing| !found.iter().any(|(other, _)| other.page == m.page);
            let mut open = missing.iter().filter(free);
            if let Some(m) = open.find(|m| is_it(m, &file, &pack, opened)) {
                found.push((m.clone(), file));
            }
        }
        if !found.is_empty() {
            self.ready(id)?;
        }
        self.put_in(api, id, found).await
    }

    async fn put_in(
        &self,
        api: &Api,
        id: &str,
        files: Vec<(Missing, PathBuf)>,
    ) -> Result<Collected> {
        let folder = self.folder(id)?;
        let game = folder.join("files");
        let mut pack = read_pack(&folder)?;
        let mut missing = self.missing(id)?;
        let mut added = Vec::new();
        let mut paths = Vec::new();
        for (wanted, from) in files {
            let name = from.file_name().unwrap_or_default().to_string_lossy();
            let name = safe_file_name(&name)?;
            if !is_whole(&from) {
                return Err(Error::msg(format!("{name} isn't a mod or a pack")));
            }
            let target = game.join(&wanted.folder).join(name);
            if target.exists() {
                return Err(Error::msg(format!(
                    "There is already a file called {name} in this pack"
                )));
            }
            fs::create_dir_all(target.parent().unwrap_or(&game))?;
            let part = target.with_added_extension("part");
            let copied = fs::copy(&from, &part).and_then(|_| fs::rename(&part, &target));
            if let Err(error) = copied {
                let _ = fs::remove_file(part);
                return Err(error.into());
            }
            paths.push(format!("{}/{name}", wanted.folder));
            missing.retain(|m| m.page != wanted.page);
            added.push(wanted.name.unwrap_or_else(|| name.to_owned()));
        }
        if !added.is_empty() {
            let loader = pack.loader;
            list_rest(api, &mut pack.files, &game, loader).await?;
            write_pack(&folder, &pack)?;
            write_missing(&folder, &missing)?;
            // The pack asked for these, so they aren't the player's own additions.
            let asked = pack.files.iter().filter(|f| paths.contains(&f.path));
            added::note_asked_for(&folder, asked)?;
        }
        Ok(Collected {
            pack,
            missing,
            added,
        })
    }
}

/// Makes a pack from a pack file in this empty folder.
pub(super) async fn unpack(
    api: &Api,
    file: &Path,
    folder: &Path,
    source: Source,
    progress: Progress<'_>,
) -> Result<Imported> {
    let game = folder.join("files");
    fs::create_dir(&game)?;
    let mut zip = Archive::open(file)?;
    zip.remember();
    let id = Uuid::new_v4().to_string();
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    let whole = |pack| Imported {
        pack,
        missing: Vec::new(),
        note: None,
    };

    let ours = zip.folder_with(zipping::ABOUT);
    let mut manifest = None;
    if let Some(root) = zip.folder_with(curseforge::MANIFEST) {
        manifest = curseforge::read_manifest(&mut zip, &root)?.map(|m| (root, m));
    }
    let mut imported = if let Some(root) = ours {
        zipping::unpack(api, &mut zip, &root, folder, id, progress).await?
    } else if let Some(root) = zip.folder_with(mrpack::INDEX) {
        let pack = mrpack::import(api, &mut zip, &root, &game, id, progress).await?;
        zipping::unpack_looks(&mut zip, &root, folder)?;
        whole(pack)
    } else if let Some((root, mut manifest)) = manifest {
        if manifest.name.trim().is_empty() {
            manifest.name = name.into_owned();
        }
        curseforge::import(api, &mut zip, &root, manifest, &game, id, progress).await?
    } else if let Some(root) = zip.folder_with(other_packs::PRISM) {
        whole(other_packs::import_prism(api, &mut zip, &root, &game, &name).await?)
    } else {
        whole(other_packs::import_plain(api, &mut zip, &game, &name).await?)
    };

    if imported.pack.origin.is_none() {
        let known = Known::new(&imported.pack.files, zip.unpacked());
        imported.pack.origin = Some(Origin::save(folder, source, known).await?);
    }
    write_missing(folder, &imported.missing)?;
    write_pack(folder, &imported.pack)?;
    Ok(imported)
}

fn write_missing(folder: &Path, missing: &[Missing]) -> Result<()> {
    let file = folder.join(MISSING);
    if !missing.is_empty() {
        fs::write(file, serde_json::to_vec_pretty(missing)?)?;
    } else if file.exists() {
        fs::remove_file(file)?;
    }
    Ok(())
}

/// Finished downloads that can be a mod or a pack, newest first.
fn new_files(folder: &Path, since: SystemTime) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut found: Vec<(SystemTime, PathBuf)> = entries
        .filter_map(|entry| {
            let info = entry.metadata().ok().filter(|i| i.is_file())?;
            // Some browsers give a download the date it has on the website.
            let times = [info.modified().ok(), info.created().ok()];
            let time = times.into_iter().flatten().max()?;
            Some((time, entry.path()))
        })
        .filter(|(time, path)| *time >= since && is_whole(path))
        .collect();
    found.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
    found.into_iter().map(|(_, path)| path).collect()
}

/// A download that is still going has another ending, or can't be opened yet.
fn is_whole(path: &Path) -> bool {
    let ending = path.extension().unwrap_or_default();
    (ending.eq_ignore_ascii_case("jar") || ending.eq_ignore_ascii_case("zip"))
        && Archive::open(path).is_ok()
}

fn is_it(wanted: &Missing, file: &Path, pack: &Pack, opened: &str) -> bool {
    let jar = file
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("jar"));
    if jar != (wanted.folder == "mods") {
        return false;
    }
    let own = own_mod(file, pack.loader);
    if jar && own.is_none() {
        return false;
    }
    let Some(name) = &wanted.name else {
        // All there is to go by is that it came after opening its page.
        return wanted.page == opened && jar;
    };
    let slug = wanted.page.rsplit('/').next().unwrap_or_default();
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    match own {
        Some(own) => {
            same_name(&own.name, name)
                || same_name(&own.id, name)
                || same_name(&own.id, slug)
                || same_name(&own.name, slug)
        }
        None => starts_with_name(&stem, name) || starts_with_name(&stem, slug),
    }
}

fn starts_with_name(file: &str, name: &str) -> bool {
    let letters = |text: &str| -> String {
        let text = text.chars().filter(|c| c.is_alphanumeric());
        text.flat_map(char::to_lowercase).collect()
    };
    let name = letters(name);
    name.len() > 2 && letters(file).starts_with(&name)
}
