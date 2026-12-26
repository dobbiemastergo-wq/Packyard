//! Removing files from a pack, with what the player should know first: which mods
//! were only there for them, and which worlds were played with them.

use std::{
    collections::HashSet,
    fs::{self, File},
    path::Path,
};

use serde::Serialize;
use zip::ZipArchive;

use super::{
    Store, WorldInfo,
    adding::is_shader_mod,
    backups::{WORLDS, only_looks},
    read_pack,
    since::{self, key},
};
use crate::{
    Error, Kind, Pack, PackFile, Result,
    jar::{self, Mod, Rule, RuleKind, Side},
    loaders::quilt::same_mod,
    nbt::Nbt,
    paths::safe_relative,
    resolve::required,
};

/// What to know before a file is removed.
#[derive(Debug, Serialize)]
pub struct Removal {
    /// Paths of what doesn't work without the file, also through each other.
    pub dependents: Vec<String>,
    /// Paths of what was added for what is removed and that nothing else needs.
    pub extras: Vec<String>,
    pub worlds: Vec<PlayedWorld>,
    /// Paths of what is removed that puts its own things in worlds.
    pub adds_things: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct PlayedWorld {
    #[serde(flatten)]
    pub world: WorldInfo,
    /// Paths of what is removed that it was played with.
    pub with: Vec<String>,
}

impl Store {
    /// What to know before these files are removed together. `along` also removes
    /// what doesn't work without them.
    pub fn check_removal(&self, id: &str, paths: &[String], along: bool) -> Result<Removal> {
        let folder = self.folder(id)?;
        let pack = read_pack(&folder)?;
        let game = folder.join("files");
        let mut gone = Vec::new();
        for path in paths {
            gone.push(position(&pack, path)?);
        }
        let mut mods = Vec::new();
        for file in &pack.files {
            let path = game.join(safe_relative(&file.path)?);
            mods.push(match Kind::of(file) {
                Some(Kind::Mod) => jar::read(&path, pack.loader).unwrap_or_default(),
                _ => Vec::new(),
            });
        }
        let dependents = dependents(&pack, &game, &mods, &gone)?;
        let mut removed = gone;
        if along {
            removed.extend(&dependents);
        }
        let mut candidates = Vec::new();
        for at in &removed {
            let more = match self.brought(id, &pack.files[*at])? {
                Some(keys) => (0..pack.files.len())
                    .filter(|i| i != at && keys.contains(&key(&pack.files[*i])))
                    .collect(),
                None => added_for(&pack, *at),
            };
            for i in more {
                if !removed.contains(&i) && !candidates.contains(&i) {
                    candidates.push(i);
                }
            }
        }
        candidates.sort_unstable();
        let staying = |i: &usize| !removed.contains(i) && !candidates.contains(i);
        let staying = (0..pack.files.len()).filter(staying).collect();
        let extras = unneeded(&pack, &game, staying, candidates)?;

        let mut removal = Removal {
            dependents: dependents
                .iter()
                .map(|i| pack.files[*i].path.clone())
                .collect(),
            extras: extras.iter().map(|i| pack.files[*i].path.clone()).collect(),
            worlds: Vec::new(),
            adds_things: Vec::new(),
        };
        let mut played = Vec::new();
        for i in removed.iter().copied().chain(extras) {
            let file = &pack.files[i];
            if Kind::of(file) != Some(Kind::Mod) {
                continue;
            }
            let adds = adds_things(&game.join(safe_relative(&file.path)?));
            if adds {
                removal.adds_things.push(file.path.clone());
            }
            // Extras are often libraries, which worlds don't notice.
            if (adds || removed.contains(&i))
                && let Some(played_with) = Played::new(&folder, &pack, file)?
            {
                played.push((file, played_with));
            }
        }
        if played.is_empty() {
            return Ok(removal);
        }
        for world in self.worlds(id)?.into_iter().filter(|w| w.here) {
            let mods = mods_of(&game.join(WORLDS).join(&world.folder));
            let with = played.iter().filter(|(_, p)| p.is_in(&world, &mods));
            let with: Vec<String> = with.map(|(file, _)| file.path.clone()).collect();
            if !with.is_empty() {
                removal.worlds.push(PlayedWorld { world, with });
            }
        }
        Ok(removal)
    }

    /// The mods that were added because another one needs them, and that nothing
    /// needs any more.
    pub fn unneeded_mods(&self, id: &str) -> Result<Vec<String>> {
        let folder = self.folder(id)?;
        let pack = read_pack(&folder)?;
        let (candidates, staying) = (0..pack.files.len()).partition(|i| {
            let file = &pack.files[*i];
            file.automatic && Kind::of(file) == Some(Kind::Mod)
        });
        let gone = unneeded(&pack, &folder.join("files"), staying, candidates)?;
        Ok(gone.iter().map(|i| pack.files[*i].path.clone()).collect())
    }

    /// Removes files, after making backups of these worlds. If a backup fails,
    /// nothing is removed. If one of the files was on trial, that is over, and what
    /// was switched on for it is switched off again.
    pub fn remove_files(&self, id: &str, paths: &[String], worlds: &[String]) -> Result<Pack> {
        let looks = only_looks(paths.iter().map(String::as_str));
        let folder = self.ready_for(id, looks && worlds.is_empty())?;
        let pack = read_pack(&folder)?;
        let mut files = Vec::new();
        for path in paths {
            files.push(&pack.files[position(&pack, path)?]);
        }
        let Some(first) = files.first() else {
            return Ok(pack);
        };
        let reason = format!("Before removing {}", first.title);
        for world in worlds {
            self.save_world(id, world, &reason)?;
        }
        for path in paths {
            self.remove_file(id, path)?;
        }
        let switched_on = self.end_trials(id, &files)?;
        let pack = read_pack(&folder)?;
        let is_on = |i: &usize| pack.files[*i].is_on();
        let (candidates, staying) = (0..pack.files.len())
            .filter(is_on)
            .partition(|i| switched_on.contains(&key(&pack.files[*i])));
        let off = unneeded(&pack, &folder.join("files"), staying, candidates)?;
        let off: Vec<String> = off.iter().map(|i| pack.files[*i].path.clone()).collect();
        Ok(self.switch(id, &off, false)?.pack)
    }
}

fn position(pack: &Pack, path: &str) -> Result<usize> {
    let at = pack.files.iter().position(|f| f.path == path);
    at.ok_or_else(|| Error::msg("That file isn't in this pack"))
}

/// Whether Modrinth says that one file needs the other.
fn needs(pack: &Pack, file: &PackFile, other: &PackFile) -> bool {
    let by_project = required(&file.dependencies).any(|d| {
        let same = |(a, b): (&String, &String)| same_mod(pack.loader, a, b);
        d.project_id
            .as_ref()
            .zip(other.project_id.as_ref())
            .is_some_and(same)
            || (d.version_id.is_some() && d.version_id == other.version_id)
    });
    // Shaders don't say that they need a shader mod.
    by_project || (Kind::of(file) == Some(Kind::Shader) && is_shader_mod(other))
}

/// Everything this file needs, also through each other, that the player didn't
/// choose themselves.
fn added_for(pack: &Pack, start: usize) -> Vec<usize> {
    let mut queue = vec![start];
    let mut found = Vec::new();
    while let Some(at) = queue.pop() {
        for (i, other) in pack.files.iter().enumerate() {
            let fits = other.automatic && i != start && !found.contains(&i);
            if fits && needs(pack, &pack.files[at], other) {
                found.push(i);
                queue.push(i);
            }
        }
    }
    found.sort_unstable();
    found
}

/// What doesn't work any more without these files, by what Modrinth says and by
/// what the files say themselves.
fn dependents(pack: &Pack, game: &Path, mods: &[Vec<Mod>], gone: &[usize]) -> Result<Vec<usize>> {
    let read = |path: &Path| jar::read(path, pack.loader).unwrap_or_default();
    let by_hand = by_hand(pack, game, &read)?;
    let without = |out: &[usize]| {
        let left = mods.iter().enumerate().filter(|(i, _)| !out.contains(i));
        let mut left: Vec<Mod> = left.flat_map(|(_, own)| own.clone()).collect();
        left.extend(by_hand.iter().cloned());
        left
    };
    let all = without(&[]);
    let mut out = gone.to_vec();
    loop {
        let left = without(&out);
        // What was missing before has nothing to do with this file.
        let breaks = |i: usize| {
            let new = missing_for(&mods[i], &left).count();
            new > 0 && new > missing_for(&mods[i], &all).count()
        };
        let next = (0..mods.len()).filter(|i| !out.contains(i)).find(|i| {
            let file = &pack.files[*i];
            out.iter().any(|o| needs(pack, file, &pack.files[*o])) || breaks(*i)
        });
        match next {
            Some(i) => out.push(i),
            None => break,
        }
    }
    out.drain(..gone.len());
    out.sort_unstable();
    Ok(out)
}

/// Which of the candidates can go without anything in the pack missing them. Mods
/// that the player put in the folder count too, and so does what the files
/// themselves say they need, because Modrinth doesn't always know.
fn unneeded(
    pack: &Pack,
    game: &Path,
    mut staying: Vec<usize>,
    candidates: Vec<usize>,
) -> Result<Vec<usize>> {
    if candidates.is_empty() {
        return Ok(candidates);
    }
    let read = |path: &Path| jar::read(path, pack.loader).unwrap_or_default();
    let read_file = |i: usize| -> Result<Vec<Mod>> {
        Ok(read(&game.join(safe_relative(&pack.files[i].path)?)))
    };
    let mut present = by_hand(pack, game, &read)?;
    for i in &staying {
        present.extend(read_file(*i)?);
    }
    let mut left = Vec::new();
    for i in candidates {
        left.push((i, read_file(i)?));
    }
    // A mod that has to stay can need others, so look again after each one.
    loop {
        let missing = missing(&present);
        let must_stay = left.iter().position(|(i, own)| {
            let other = &pack.files[*i];
            staying.iter().any(|s| needs(pack, &pack.files[*s], other))
                || missing.iter().any(|rule| is_met(rule, own))
        });
        let Some(at) = must_stay else {
            return Ok(left.into_iter().map(|(i, _)| i).collect());
        };
        let (i, own) = left.remove(at);
        staying.push(i);
        present.extend(own);
    }
}

fn is_met(rule: &Rule, mods: &[Mod]) -> bool {
    // Unknown versions get the benefit of the doubt.
    let fits =
        |version: Option<&String>| version.and_then(|v| rule.range.contains(v)).unwrap_or(true);
    mods.iter().any(|m| {
        (m.id == rule.target && fits(m.version.as_ref()))
            || m.provides
                .iter()
                .any(|(id, version)| *id == rule.target && fits(version.as_ref()))
    })
}

/// What these mods need and don't have among themselves.
fn missing(mods: &[Mod]) -> Vec<Rule> {
    missing_for(mods, mods).cloned().collect()
}

/// What some mods need and isn't among all of them.
fn missing_for<'a>(some: &'a [Mod], all: &'a [Mod]) -> impl Iterator<Item = &'a Rule> {
    let ids: HashSet<&str> = all
        .iter()
        .flat_map(|m| std::iter::once(&m.id).chain(m.provides.iter().map(|(id, _)| id)))
        .map(String::as_str)
        .collect();
    let rules = some.iter().flat_map(|m| &m.rules);
    rules.filter(move |r| {
        r.kind == RuleKind::Needs
            && !r.unless.iter().any(|(id, _)| ids.contains(id.as_str()))
            && (!ids.contains(r.target.as_str()) || !is_met(r, all))
    })
}

/// The mods in the folder that aren't in the pack's list.
fn by_hand(pack: &Pack, game: &Path, read: &impl Fn(&Path) -> Vec<Mod>) -> Result<Vec<Mod>> {
    let folder = Kind::Mod.folder();
    let mut mods = Vec::new();
    if !game.join(folder).is_dir() {
        return Ok(mods);
    }
    for entry in fs::read_dir(game.join(folder))? {
        let entry = entry?;
        let path = format!("{folder}/{}", entry.file_name().to_string_lossy());
        if path.to_lowercase().ends_with(".jar") && !pack.files.iter().any(|f| f.path == path) {
            mods.extend(read(&entry.path()));
        }
    }
    Ok(mods)
}

/// Whether a mod has blocks, items or places of its own, which disappear from
/// worlds without it.
fn adds_things(path: &Path) -> bool {
    let zip = File::open(path).ok().and_then(|f| ZipArchive::new(f).ok());
    let Some(zip) = zip else {
        // Better one warning too many.
        return true;
    };
    zip.file_names().filter_map(|n| n.ok()).any(|name| {
        let mut parts = name.split('/');
        let (top, space) = (parts.next(), parts.next());
        let (kind, inside) = (parts.next(), parts.next());
        match (top, kind) {
            // Mods also change how Minecraft's own things look.
            (Some("assets"), Some("blockstates" | "items")) => space != Some("minecraft"),
            (Some("assets"), Some("models")) => {
                space != Some("minecraft") && inside == Some("item")
            }
            (Some("data"), Some("worldgen" | "dimension" | "dimension_type")) => true,
            _ => false,
        }
    })
}

/// How to recognise the worlds that were played with a mod.
struct Played {
    ids: Vec<String>,
    since: i64,
}

impl Played {
    /// Nothing for mods that only change the player's own game, such as its looks.
    fn new(folder: &Path, pack: &Pack, file: &PackFile) -> Result<Option<Self>> {
        let path = folder.join("files").join(safe_relative(&file.path)?);
        let read = |side| -> Vec<String> {
            let mods = jar::read_for(side, &path, pack.loader).unwrap_or_default();
            mods.into_iter()
                .filter(|m| !m.nested)
                .map(|m| m.id)
                .collect()
        };
        let ids = read(Side::Player);
        if !ids.is_empty() && read(Side::Server).is_empty() {
            return Ok(None);
        }
        let since = since::read(folder).get(&key(file)).copied();
        Ok(Some(Self {
            ids,
            since: since.unwrap_or(0),
        }))
    }

    fn is_in(&self, world: &WorldInfo, mods: &WorldMods) -> bool {
        let named = |list: &[String]| self.ids.iter().any(|id| list.contains(id));
        match &mods.all {
            Some(all) if !self.ids.is_empty() => named(all),
            _ => named(&mods.some) || world.last_played.is_none_or(|t| t >= self.since),
        }
    }
}

/// What a world says about the mods it was last played with.
#[derive(Default)]
struct WorldMods {
    /// The whole list, which Forge and NeoForge save.
    all: Option<Vec<String>>,
    /// Fabric only names the mods that have data in them.
    some: Vec<String>,
}

fn mods_of(world: &Path) -> WorldMods {
    let read = |name| Nbt::read(&world.join(name));
    let Some(level) = read("level.dat").or_else(|| read("level.dat_old")) else {
        return WorldMods::default();
    };
    let list = |value: Option<&Nbt>| match value {
        Some(Nbt::List(all)) => Some(all.clone()),
        _ => None,
    };
    let all = level.get("fml").and_then(|f| list(f.get("LoadingModList")));
    let packs = level.get("Data").and_then(|d| d.get("DataPacks"));
    let packs = list(packs.and_then(|p| p.get("Enabled"))).unwrap_or_default();
    WorldMods {
        all: all.map(|mods| {
            let ids = mods.iter().filter_map(|m| m.text("ModId"));
            ids.map(str::to_owned).collect()
        }),
        some: packs
            .into_iter()
            .filter_map(|p| match p {
                Nbt::Text(id) => Some(id),
                _ => None,
            })
            .collect(),
    }
}
