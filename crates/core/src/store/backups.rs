//! Backups of a pack and its worlds, and the all-or-nothing swap that updates and
//! restores use to change a pack.
//!
//! Backups live in `<pack>/backups/<id>`, each with a `backup.json`, the
//! `pack.json` of that moment and a copy of the folders that matter.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;
use walkdir::WalkDir;

use super::{
    Store, TEMP_PREFIX,
    culprit::is_searching,
    once::{Kept, is_packed},
    read_pack,
    settings::write,
    shared_settings::forget_config,
    world_ids::give_ids,
    worlds::{same, set_aside},
    write_pack,
};
use crate::{Error, Pack, Result, file_id::identify, game::playing, halt, mrpack::SHARED_FOLDERS};

pub(super) const BACKUPS: &str = "backups";
pub(super) const INFO: &str = "backup.json";
pub(super) const WORLDS: &str = "saves";
/// Worlds can be large, so only this many automatic backups are kept.
const MAX_NAME: usize = 60;

/// A change that is under way, and what is left to clean up after one.
const SWAP: &str = ".swap";
const DONE: &str = ".swap-done";

/// One thing an update changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// Where the new file is, or nothing for the mod loader.
    pub path: Option<String>,
    pub title: String,
    /// Nothing when it was added.
    pub from: Option<String>,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub id: String,
    /// Seconds since 1970.
    pub created: i64,
    pub reason: String,
    /// Made by the player, so it is never cleaned up automatically.
    pub by_hand: bool,
    /// What the player calls it. It isn't cleaned up automatically either then.
    #[serde(default)]
    pub name: Option<String>,
    pub worlds: Vec<String>,
    /// The Minecraft version the pack had. Older backups don't say.
    #[serde(default)]
    pub minecraft: Option<String>,
    /// What the update that came right after this backup changed.
    pub changes: Vec<Change>,
}

impl Snapshot {
    /// Whether only the player deletes it.
    pub(super) fn stays(&self) -> bool {
        self.by_hand || self.name.is_some()
    }
}

impl Store {
    /// Newest first.
    pub fn backups(&self, id: &str) -> Result<Vec<Snapshot>> {
        list(&self.folder(id)?)
    }

    pub fn back_up(&self, id: &str) -> Result<Snapshot> {
        let folder = self.ready(id)?;
        create(&folder, "You made this backup", true, Vec::new())
    }

    /// Gives a backup a name, or takes it away.
    pub fn name_backup(&self, id: &str, backup: &str, name: &str) -> Result<()> {
        let folder = self.folder(id)?;
        let name = name.trim();
        if name.chars().count() > MAX_NAME {
            return Err(Error::msg("That name is too long"));
        }
        let missing = || Error::msg("That backup no longer exists");
        let mut all = list(&folder)?.into_iter();
        let mut chosen = all.find(|b| b.id == backup).ok_or_else(missing)?;
        chosen.name = (!name.is_empty()).then(|| name.to_owned());
        let file = folder.join(BACKUPS).join(&chosen.id).join(INFO);
        write(&file, &serde_json::to_vec_pretty(&chosen)?)
    }

    /// Puts the mods and settings of a backup back, and its worlds if asked. The
    /// pack as it is now is backed up first, so this can be undone as well.
    pub fn restore(&self, id: &str, backup: &str, worlds: bool) -> Result<Pack> {
        let folder = self.ready(id)?;
        let missing = || Error::msg("That backup no longer exists");
        let all = list(&folder)?;
        let chosen = all.iter().find(|b| b.id == backup).ok_or_else(missing)?;
        let source = folder.join(BACKUPS).join(&chosen.id);

        let then = read_pack(&source)?;
        let now = read_pack(&folder)?;
        let pack = Pack {
            id: now.id,
            name: now.name,
            ..then
        };
        let more = extra_folders(&source.join("files"))?;
        let reason = "Before going back to a backup";
        let backup = create_with(&folder, reason, false, Vec::new(), &more)?;
        let put_back = put_back(&folder, chosen, &pack, &more, worlds);
        if put_back.is_err() {
            discard_snapshot(&folder, &backup);
        }
        put_back?;
        forget_config(&folder)?;
        // Its worlds may not have been put back, so it doesn't go now.
        clean_up_but(&folder, self.kept_backups(), &chosen.id);
        Ok(pack)
    }

    /// The pack's folder, once it is certain that it can be changed.
    pub(super) fn ready(&self, id: &str) -> Result<PathBuf> {
        let folder = self.unused(id)?;
        if is_searching(&folder) {
            return Err(Error::msg(
                "First finish or stop finding the broken mod. Part of this pack is set aside for that.",
            ));
        }
        Ok(folder)
    }

    /// Like `ready`, but shaders and resource packs can also be changed while the
    /// game runs. It doesn't need them to start, unlike mods.
    pub(super) fn ready_for(&self, id: &str, only_looks: bool) -> Result<PathBuf> {
        if !only_looks {
            return self.ready(id);
        }
        let folder = self.free(id)?;
        if is_searching(&folder) {
            return self.ready(id);
        }
        recover(&folder)?;
        // No reason to refuse the change if this fails.
        let _ = self.note_working(id);
        Ok(folder)
    }

    /// The same, also while part of the pack is set aside to find a broken mod.
    pub(super) fn unused(&self, id: &str) -> Result<PathBuf> {
        let folder = self.free(id)?;
        if playing().iter().any(|p| p == id) {
            return Err(Error::msg("Close Minecraft first. It is using this pack."));
        }
        recover(&folder)?;
        let _ = self.note_working(id);
        Ok(folder)
    }
}

/// Whether all of these paths are shaders or resource packs.
pub(super) fn only_looks<'a>(mut paths: impl Iterator<Item = &'a str>) -> bool {
    paths.all(|p| p.starts_with("resourcepacks/") || p.starts_with("shaderpacks/"))
}

/// Swaps the folders of a pack for those in a backup.
fn put_back(
    folder: &Path,
    backup: &Snapshot,
    pack: &Pack,
    more: &[String],
    worlds: bool,
) -> Result<()> {
    let source = folder.join(BACKUPS).join(&backup.id);
    let mut swap = Swap::begin(folder)?;
    let more = more.iter().map(String::as_str);
    for name in SHARED_FOLDERS.into_iter().chain(more) {
        let target = swap.stage(name)?;
        copy(&source.join("files").join(name), &target)?;
    }
    if worlds {
        // Worlds that are newer than the backup stay.
        let target = swap.stage(WORLDS)?;
        let current = folder.join("files").join(WORLDS);
        let then = source.join("files").join(WORLDS);
        fs::create_dir_all(&current)?;
        for entry in fs::read_dir(&current)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if kind.is_symlink() {
                return Err(Error::msg(format!(
                    "{name} is a link to another folder, so the worlds can't go back together. \
                     Put them back one at a time, on the page of the world."
                )));
            }
            if kind.is_dir() {
                // Windows would put both in one folder if only the capitals differ.
                if !backup.worlds.iter().any(|w| same(w, &name)) {
                    link(&entry.path(), &target.join(&name))?;
                }
            } else if !then.join(&name).exists() {
                // Such as a copy of a world that the player zipped.
                fs::copy(entry.path(), target.join(&name))?;
            }
        }
        copy(&then, &target)?;
    }
    swap.finish(pack)
}

pub(super) fn list(folder: &Path) -> Result<Vec<Snapshot>> {
    let mut all = Vec::new();
    for name in folders_in(&folder.join(BACKUPS))? {
        let info = fs::read(folder.join(BACKUPS).join(&name).join(INFO));
        let info = info.ok().and_then(|t| serde_json::from_slice(&t).ok());
        all.extend(info.filter(|s: &Snapshot| s.id == name));
    }
    all.sort_by_key(|s| std::cmp::Reverse(s.created));
    Ok(all)
}

pub(super) fn create(
    folder: &Path,
    reason: &str,
    by_hand: bool,
    changes: Vec<Change>,
) -> Result<Snapshot> {
    create_with(folder, reason, by_hand, changes, &[])
}

/// Also backs up these folders, besides the ones that are always in a backup.
pub(super) fn create_with(
    folder: &Path,
    reason: &str,
    by_hand: bool,
    changes: Vec<Change>,
    more: &[String],
) -> Result<Snapshot> {
    let game = folder.join("files");
    give_ids(folder);
    // Two backups in the same second would otherwise have no order.
    let newest = list(folder)?.first().map_or(0, |s| s.created);
    let snapshot = Snapshot {
        id: Uuid::new_v4().to_string(),
        created: OffsetDateTime::now_utc().unix_timestamp().max(newest + 1),
        reason: reason.to_owned(),
        by_hand,
        name: None,
        worlds: folders_in(&game.join(WORLDS))?,
        minecraft: read_pack(folder).ok().map(|p| p.minecraft),
        changes,
    };
    let temp = folder
        .join(BACKUPS)
        .join(format!("{TEMP_PREFIX}{}", snapshot.id));
    let kept = Kept::beside(folder);
    let result = (|| {
        let more = more.iter().map(String::as_str);
        for name in SHARED_FOLDERS.into_iter().chain([WORLDS]).chain(more) {
            each_file(&game.join(name), &temp.join("files").join(name), |a, b| {
                if name != WORLDS && is_packed(a) {
                    kept.put(a, b)
                } else {
                    fs::copy(a, b).map(drop)
                }
            })?;
        }
        // Started in the meantime, so a world could be half of a change.
        let id = folder.file_name().unwrap_or_default().to_string_lossy();
        if playing().iter().any(|p| *p == id) {
            return Err(Error::msg("Close Minecraft first. It is using this pack."));
        }
        fs::copy(folder.join("pack.json"), temp.join("pack.json"))?;
        fs::write(temp.join(INFO), serde_json::to_vec_pretty(&snapshot)?)?;
        fs::rename(&temp, folder.join(BACKUPS).join(&snapshot.id))?;
        Ok(snapshot)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&temp);
    }
    result.map_err(|error: Error| match error {
        Error::Stopped => error,
        error => Error::msg(format!("The backup couldn't be made. {error}")),
    })
}

pub(super) fn discard_snapshot(folder: &Path, snapshot: &Snapshot) {
    let _ = fs::remove_dir_all(folder.join(BACKUPS).join(&snapshot.id));
}

/// Deletes the oldest automatic backups. One that can't be deleted now is tried
/// again next time.
pub(super) fn clean_up(folder: &Path, keep: usize) {
    clean_up_but(folder, keep, "");
}

/// The same, but the backup with this id stays.
fn clean_up_but(folder: &Path, keep: usize, spared: &str) {
    let all = list(folder).unwrap_or_default();
    let old = all.iter().filter(|s| !s.stays()).skip(keep);
    for old in old.filter(|s| s.id != spared) {
        discard_snapshot(folder, old);
    }
}

/// Changes whole folders of a pack together with its `pack.json`. The new folders
/// are prepared in `.swap/new`. Finishing moves the current ones to `.swap/old`,
/// so that whatever goes wrong, even a power cut, can be put right by `recover`.
pub(super) struct Swap {
    folder: PathBuf,
    names: Vec<String>,
}

impl Swap {
    pub fn begin(folder: &Path) -> Result<Self> {
        recover(folder)?;
        let swap = folder.join(SWAP);
        fs::create_dir_all(swap.join("new"))?;
        fs::create_dir(swap.join("old"))?;
        Ok(Self {
            folder: folder.to_owned(),
            names: Vec::new(),
        })
    }

    /// Returns an empty folder that will replace the one with this name.
    pub fn stage(&mut self, name: &str) -> Result<PathBuf> {
        let path = self.folder.join(SWAP).join("new").join(name);
        fs::create_dir(&path)?;
        self.names.push(name.to_owned());
        Ok(path)
    }

    pub fn finish(self, pack: &Pack) -> Result<()> {
        let (swap, game) = (self.folder.join(SWAP), self.folder.join("files"));
        let busy = |_| {
            Error::msg(
                "Some of the pack's files are in use, so nothing was changed. Close Minecraft \
                 and any window that shows the pack's folder, then try again.",
            )
        };
        fs::copy(self.folder.join("pack.json"), swap.join("pack.json"))?;
        for name in &self.names {
            fs::create_dir_all(game.join(name))?;
        }
        for name in &self.names {
            fs::rename(game.join(name), swap.join("old").join(name)).map_err(busy)?;
            fs::rename(swap.join("new").join(name), game.join(name)).map_err(busy)?;
        }
        write_pack(&self.folder, pack)?;
        // From here on the change counts as made.
        fs::rename(&swap, self.folder.join(DONE))?;
        let _ = fs::remove_dir_all(self.folder.join(DONE));
        Ok(())
    }
}

impl Drop for Swap {
    fn drop(&mut self) {
        // Does nothing after a finished swap.
        let _ = recover(&self.folder);
    }
}

/// Undoes a swap that didn't get to the end.
pub(super) fn recover(folder: &Path) -> Result<()> {
    let (swap, done) = (folder.join(SWAP), folder.join(DONE));
    if swap.is_dir() {
        let game = folder.join("files");
        if swap.join("old").join(WORLDS).is_dir() {
            keep_played(folder, &swap.join("old").join(WORLDS))?;
        }
        for name in folders_in(&swap.join("old"))? {
            if game.join(&name).exists() {
                fs::remove_dir_all(game.join(&name))?;
            }
            fs::rename(swap.join("old").join(&name), game.join(&name))?;
        }
        if swap.join("pack.json").is_file() {
            fs::rename(swap.join("pack.json"), folder.join("pack.json"))?;
        }
        fs::remove_dir_all(&swap)?;
    }
    if done.is_dir() {
        fs::remove_dir_all(done)?;
    }
    let backups = folder.join(BACKUPS);
    for name in folders_in(&backups)? {
        if name.starts_with(TEMP_PREFIX) {
            fs::remove_dir_all(backups.join(name))?;
        }
    }
    Ok(())
}

/// The game can have been started before a swap was undone. The worlds in the pack
/// then have something that the ones that come back don't, so they become backups.
fn keep_played(folder: &Path, old: &Path) -> Result<()> {
    let saves = folder.join("files").join(WORLDS);
    for world in folders_in(&saves)? {
        // Copies are made without this file, so the game made it.
        if !saves.join(&world).join("session.lock").exists() {
            continue;
        }
        let before = old.join(&world);
        let is_same = shares_files(&saves.join(&world), &before);
        let reason = "Played before a change was undone";
        let backup = set_aside(folder, &world, reason, true)?;
        if is_same {
            // The game also changed files of the old one, so that isn't whole any
            // more. This one is what came after it.
            fs::remove_dir_all(&before)?;
            copy(&backup.join(WORLDS).join(&world), &before)?;
        }
    }
    Ok(())
}

/// Whether some files in these folders are the same one under two names, see [`link`].
fn shares_files(one: &Path, other: &Path) -> bool {
    let files = WalkDir::new(one).into_iter().filter_map(|e| e.ok());
    let mut files = files.filter(|e| e.file_type().is_file());
    files.any(|file| {
        let inside = file.path().strip_prefix(one).ok();
        let ids = inside.map(|path| (identify(file.path()), identify(&other.join(path))));
        matches!(ids, Some((Ok((a, _)), Ok((b, _)))) if a == b)
    })
}

/// Folders in a backup that are only there because an update changed them.
fn extra_folders(files: &Path) -> Result<Vec<String>> {
    let mut names = folders_in(files)?;
    names.retain(|n| n != WORLDS && !SHARED_FOLDERS.contains(&n.as_str()));
    Ok(names)
}

/// Names of the folders in a folder, which doesn't have to exist.
pub(super) fn folders_in(folder: &Path) -> Result<Vec<String>> {
    let mut names = Vec::new();
    if folder.is_dir() {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                names.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
    }
    names.sort();
    Ok(names)
}

pub(super) fn copy(from: &Path, to: &Path) -> Result<()> {
    each_file(from, to, |a, b| fs::copy(a, b).map(drop))
}

/// Like a copy but instant. Only for files whose original is about to go away,
/// because both names lead to the same file.
pub(super) fn link(from: &Path, to: &Path) -> Result<()> {
    each_file(from, to, |a, b| {
        fs::hard_link(a, b).or_else(|_| fs::copy(a, b).map(drop))
    })
}

/// Copies a folder, with `each` for every file in it.
pub(super) fn each_file(
    from: &Path,
    to: &Path,
    each: impl Fn(&Path, &Path) -> io::Result<()>,
) -> Result<()> {
    fs::create_dir_all(to)?;
    if !from.is_dir() {
        return Ok(());
    }
    for entry in WalkDir::new(from) {
        halt::check()?;
        let entry = entry.map_err(io::Error::from)?;
        let Ok(relative) = entry.path().strip_prefix(from) else {
            continue;
        };
        let target = to.join(relative);
        if entry.file_type().is_dir() {
            fs::create_dir_all(target)?;
        } else if entry.file_type().is_file() && entry.file_name() != "session.lock" {
            // Minecraft makes a new session.lock whenever it opens a world.
            each(entry.path(), &target)?;
        }
    }
    Ok(())
}
