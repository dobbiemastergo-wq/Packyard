//! A pack's worlds, one at a time: back up, put back, copy and delete.
//!
//! Backups of single worlds live in `<pack>/world-backups/<id>`, each with a
//! `backup.json` and the world in `saves/<folder>`. The backups of the whole pack
//! have the same layout inside, so a world can be put back from those as well.
//!
//! A world is never overwritten. The one that is there is moved into a backup
//! first, so at every moment, even in a power cut, it is in one of the two places.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;
use walkdir::WalkDir;

use super::{
    Store, TEMP_PREFIX,
    backups::{BACKUPS, INFO, WORLDS, copy, folders_in},
    culprit::is_searching,
    discard, read_pack,
    world_ids::{forget_id, give_id, id_of},
};
use crate::{
    Destination, Error, Loader, Result,
    join::{can_open, locks_for_friends, opens_for_friends, opens_worlds},
    level::{self, Level},
};

pub(super) const WORLD_BACKUPS: &str = "world-backups";
const MAX_RECENT: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Info {
    created: i64,
    reason: String,
    by_hand: bool,
    /// Made because the player was going to play, or had played.
    #[serde(default)]
    played: bool,
    /// Only backups of a whole pack can have a name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorldBackup {
    pub id: String,
    /// Seconds since 1970.
    pub created: i64,
    pub reason: String,
    pub by_hand: bool,
    /// Made because the player was going to play, or had played.
    pub played: bool,
    /// Part of a backup of the whole pack.
    pub of_pack: bool,
}

#[derive(Debug, Serialize)]
pub struct WorldInfo {
    /// The name of its folder, which no other world in the pack has.
    pub folder: String,
    pub name: String,
    /// False when only backups of it are left.
    pub here: bool,
    /// Seconds since 1970.
    pub last_played: Option<i64>,
    pub mode: Option<&'static str>,
    pub minecraft: Option<String>,
    pub size: u64,
    /// Whether the game can go straight to it when it starts.
    pub can_play: bool,
    /// Whether there is a mod that opens it for friends.
    pub for_friends: bool,
    /// Whether that mod can keep everyone else out.
    pub can_lock: bool,
    /// Newest first.
    pub backups: Vec<WorldBackup>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct RecentWorld {
    pub pack_id: String,
    pub folder: String,
    pub name: String,
    /// Seconds since 1970.
    pub last_played: i64,
}

impl Store {
    /// The worlds in a pack, the last played first, and then those that are gone
    /// but still have a backup.
    pub fn worlds(&self, id: &str) -> Result<Vec<WorldInfo>> {
        let pack = self.folder(id)?;
        let about = read_pack(&pack)?;
        let plays = opens_worlds(&about.minecraft);
        let for_friends = about.loader != Loader::Vanilla && opens_for_friends(&about.minecraft);
        let can_lock = for_friends && locks_for_friends(&about.minecraft);
        let backups = all_backups(&pack)?;
        let mut worlds = Vec::new();
        for folder in worlds_in(&pack.join("files").join(WORLDS))? {
            let path = pack.join("files").join(WORLDS).join(&folder);
            let can_play = plays && can_open(&folder);
            worlds.push(WorldInfo {
                can_play,
                for_friends,
                can_lock,
                ..describe(&path, folder, true, &backups)
            });
        }
        for (_, folder, path) in &backups {
            if !worlds.iter().any(|w| same(&w.folder, folder)) {
                worlds.push(describe(path, folder.clone(), false, &backups));
            }
        }
        worlds.sort_by_key(|w| (!w.here, std::cmp::Reverse(w.last_played)));
        Ok(worlds)
    }

    /// The worlds that were played last, in any pack whose game can go straight to
    /// them.
    pub fn recent_worlds(&self) -> Result<Vec<RecentWorld>> {
        let mut all = Vec::new();
        for pack in self.list()?.packs {
            let folder = self.folder(&pack.id)?;
            // While looking for a broken mod, the only worlds there are for testing.
            if !opens_worlds(&pack.minecraft) || is_searching(&folder) {
                continue;
            }
            let saves = folder.join("files").join(WORLDS);
            // One pack that can't be read shouldn't hide the others.
            let mut worlds = worlds_in(&saves).unwrap_or_default();
            worlds.retain(|world| can_open(world));
            for world in worlds {
                let path = saves.join(&world);
                let level = read_level(&path);
                if let Some(last_played) = last_played(&level, &path) {
                    all.push(RecentWorld {
                        pack_id: pack.id.clone(),
                        name: name_of(&level, &world),
                        folder: world,
                        last_played,
                    });
                }
            }
        }
        all.sort_by_key(|w| std::cmp::Reverse(w.last_played));
        all.truncate(MAX_RECENT);
        Ok(all)
    }

    /// What the game needs to go straight to a world, and the world's own name.
    pub fn world_to_play(&self, id: &str, world: &str) -> Result<(String, Destination)> {
        let pack = self.folder(id)?;
        let path = existing(&pack, world)?;
        if !opens_worlds(&read_pack(&pack)?.minecraft) {
            return Err(Error::msg(
                "Only Minecraft 1.20 and newer can go straight to a world. Play the pack and open it there.",
            ));
        }
        if !can_open(world) {
            return Err(Error::msg(
                "The game can't go straight to a world with this folder name. Play the pack and open it there.",
            ));
        }
        let name = name_of(&read_level(&path), world);
        Ok((name, Destination::World(world.to_owned())))
    }

    /// Makes a backup of one world.
    pub fn back_up_world(&self, id: &str, world: &str) -> Result<()> {
        self.save_world(id, world, "You made this backup")
    }

    /// The player asked for this backup, so it is never cleaned up automatically.
    pub(super) fn save_world(&self, id: &str, world: &str, reason: &str) -> Result<()> {
        let pack = self.ready_for_worlds(id)?;
        let source = existing(&pack, world)?;
        give_id(&pack, world);
        let temp = Staged::new(&pack)?;
        let info = Info::new(&pack, reason, true)?;
        let result = (|| {
            copy(&source, &temp.0.join(WORLDS).join(world))?;
            // Started in the meantime, so this could be half of a change.
            self.ready(id)?;
            info.write(&temp.0)?;
            fs::rename(&temp.0, new_backup(&pack))?;
            Ok(())
        })();
        result.map_err(|e: Error| Error::msg(format!("The backup couldn't be made. {e}")))
    }

    /// Puts a world back as it was in a backup. The world as it is now becomes a
    /// backup itself, so this can be undone.
    pub fn restore_world(&self, id: &str, world: &str, backup: &str) -> Result<()> {
        let pack = self.ready_for_worlds(id)?;
        // Before the copy, because the backup can get its id from this.
        give_id(&pack, world);
        let all = all_backups(&pack)?;
        let chosen = all.iter().find(|(b, w, _)| b.id == backup && w == world);
        let (_, _, source) = chosen.ok_or_else(|| Error::msg("That backup no longer exists"))?;

        // Copied first, because that is what can take long or fail.
        let temp = Staged::new(&pack)?;
        let fresh = temp.0.join(world);
        copy(source, &fresh)?;

        replace(
            &pack,
            world,
            &fresh,
            "Before going back to a backup",
            false,
            (self.kept_backups(), backup),
        )
    }

    /// Makes a changed copy of a world, and puts that in its place. The world as it
    /// was becomes a backup, which is only cleaned up automatically when it isn't
    /// `for_good`. `make` gets the world and where its copy goes.
    pub(super) fn change_world(
        &self,
        id: &str,
        world: &str,
        (reason, for_good): (&str, bool),
        make: impl FnOnce(&Path, &Path) -> Result<()>,
    ) -> Result<()> {
        let pack = self.ready_for_worlds(id)?;
        let source = existing(&pack, world)?;
        give_id(&pack, world);
        let temp = Staged::new(&pack)?;
        let fresh = temp.0.join(world);
        make(&source, &fresh)?;
        // The game may have been started in the meantime.
        self.ready(id)?;
        replace(
            &pack,
            world,
            &fresh,
            reason,
            for_good,
            (self.kept_backups(), ""),
        )
    }

    /// Copies a world to another pack, under another name if that pack already has
    /// one with this name. Returns the name of its folder there.
    pub fn copy_world(&self, id: &str, world: &str, to: &str) -> Result<String> {
        let source = existing(&self.ready_for_worlds(id)?, world)?;
        let pack = self.ready_for_worlds(to)?;
        let temp = Staged::new(&pack)?;
        let fresh = temp.0.join(world);
        copy(&source, &fresh)?;
        forget_id(&fresh)?;
        // The game may have been started in the meantime.
        self.ready(id)?;

        let saves = pack.join("files").join(WORLDS);
        fs::create_dir_all(&saves)?;
        let name = free_name(&saves, world);
        fs::rename(fresh, saves.join(&name))?;
        Ok(name)
    }

    /// Moves a world to the Recycle Bin. Its backups stay.
    pub fn delete_world(&self, id: &str, world: &str) -> Result<()> {
        discard(&existing(&self.ready_for_worlds(id)?, world)?)
    }

    /// Moves a backup of a single world to the Recycle Bin.
    pub fn delete_world_backup(&self, id: &str, backup: &str) -> Result<()> {
        let folder = self.free(id)?.join(WORLD_BACKUPS);
        let missing = || Error::msg("That backup no longer exists");
        let mut all = folders_in(&folder)?.into_iter();
        let found = all.find(|name| name == backup).ok_or_else(missing)?;
        discard(&folder.join(found))
    }

    /// The picture Minecraft made of a world, if it has one.
    pub fn world_icon(&self, id: &str, world: &str) -> Result<Option<PathBuf>> {
        let icon = existing(&self.folder(id)?, world)?.join("icon.png");
        Ok(icon.is_file().then_some(icon))
    }

    pub(super) fn ready_for_worlds(&self, id: &str) -> Result<PathBuf> {
        let pack = self.ready(id)?;
        // Left over from a copy that was cut short. The world itself is elsewhere.
        for name in folders_in(&pack.join(WORLD_BACKUPS))? {
            if name.starts_with(TEMP_PREFIX) {
                let _ = fs::remove_dir_all(pack.join(WORLD_BACKUPS).join(name));
            }
        }
        Ok(pack)
    }
}

impl Info {
    fn new(pack: &Path, reason: &str, by_hand: bool) -> Result<Self> {
        // Two backups in the same second would otherwise have no order.
        let newest = all_backups(pack)?.iter().map(|(b, ..)| b.created).max();
        let now = OffsetDateTime::now_utc().unix_timestamp();
        Ok(Self {
            created: now.max(newest.unwrap_or(0) + 1),
            reason: reason.to_owned(),
            by_hand,
            played: false,
            name: None,
        })
    }

    pub fn of_play(pack: &Path, reason: &str) -> Result<Self> {
        let info = Self::new(pack, reason, false)?;
        Ok(Self {
            played: true,
            ..info
        })
    }

    pub fn write(&self, backup: &Path) -> Result<()> {
        Ok(fs::write(
            backup.join(INFO),
            serde_json::to_vec_pretty(self)?,
        )?)
    }
}

/// A work folder that only ever holds copies, so it can always be deleted.
pub(super) struct Staged(pub PathBuf);

impl Staged {
    pub fn new(pack: &Path) -> Result<Self> {
        let name = format!("{TEMP_PREFIX}{}", Uuid::new_v4());
        let path = pack.join(WORLD_BACKUPS).join(name);
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(super) fn new_backup(pack: &Path) -> PathBuf {
    pack.join(WORLD_BACKUPS).join(Uuid::new_v4().to_string())
}

/// This name, or one with a number if the pack already has a world in that folder.
pub(super) fn free_name(saves: &Path, name: &str) -> String {
    let numbered = (2..).map(|n| format!("{name} ({n})"));
    let mut names = std::iter::once(name.to_owned()).chain(numbered);
    let free = |name: &String| fs::symlink_metadata(saves.join(name)).is_err();
    names.find(free).unwrap_or_else(|| name.to_owned())
}

/// Puts a finished world in the pack. The one that is there becomes a backup. After
/// that, `keep` automatic ones stay, and the one with the id that comes with it.
fn replace(
    pack: &Path,
    world: &str,
    fresh: &Path,
    reason: &str,
    for_good: bool,
    keep: (usize, &str),
) -> Result<()> {
    let saves = pack.join("files").join(WORLDS);
    fs::create_dir_all(&saves)?;
    let target = saves.join(world);
    let aside = if fs::symlink_metadata(&target).is_ok() {
        Some(set_aside(pack, world, reason, for_good)?)
    } else {
        None
    };
    if let Err(error) = fs::rename(fresh, &target) {
        if let Some(aside) = aside {
            fs::rename(aside.join(WORLDS).join(world), &target)?;
            let _ = fs::remove_dir_all(aside);
        }
        return Err(error.into());
    }
    clean_up_but(pack, world, keep);
    Ok(())
}

/// Moves a world out of the pack and into a new backup, whose folder is returned.
pub(super) fn set_aside(pack: &Path, world: &str, reason: &str, for_good: bool) -> Result<PathBuf> {
    let backup = new_backup(pack);
    let info = Info::new(pack, reason, for_good)?;
    fs::create_dir_all(backup.join(WORLDS))?;
    let result = info.write(&backup).and_then(|()| {
        let from = pack.join("files").join(WORLDS).join(world);
        fs::rename(from, backup.join(WORLDS).join(world)).map_err(|_| {
            Error::msg(
                "This world is in use, so nothing was changed. Close Minecraft and any window \
                 that shows the world's folder, then try again.",
            )
        })
    });
    if let Err(error) = result {
        // The world was not moved, so this holds nothing but the description.
        let _ = fs::remove_file(backup.join(INFO));
        let _ = fs::remove_dir(backup.join(WORLDS));
        let _ = fs::remove_dir(&backup);
        return Err(error);
    }
    Ok(backup)
}

/// Deletes the oldest automatic backups of a world that is still in the pack. Those
/// from playing are counted apart, because they would soon push out the others. Those
/// of an earlier world with the same name stay until the player deletes them.
pub(super) fn clean_up(pack: &Path, world: &str, keep: usize) {
    clean_up_but(pack, world, (keep, ""));
}

fn clean_up_but(pack: &Path, world: &str, (keep, spared): (usize, &str)) {
    let Some(id) = id_of(&pack.join("files").join(WORLDS).join(world)) else {
        return;
    };
    let mut all = all_backups(pack).unwrap_or_default();
    all.retain(|(_, w, path)| w == world && id_of(path).as_ref() == Some(&id));
    for played in [false, true] {
        let automatic = all
            .iter()
            .filter(|(b, ..)| !b.by_hand && !b.of_pack && b.played == played);
        for (old, ..) in automatic.skip(keep).filter(|(b, ..)| b.id != spared) {
            let _ = fs::remove_dir_all(pack.join(WORLD_BACKUPS).join(&old.id));
        }
    }
}

/// The worlds in this folder of packs that were played after a moment, each with the
/// id of its pack.
pub(crate) fn played_after(packs: &Path, moment: SystemTime) -> Result<Vec<(String, String)>> {
    let mut played = Vec::new();
    for id in folders_in(packs)? {
        let saves = packs.join(&id).join("files").join(WORLDS);
        for world in worlds_in(&saves)? {
            // The game writes this file whenever it saves a world.
            let saved = fs::metadata(saves.join(&world).join("level.dat"));
            if saved
                .and_then(|about| about.modified())
                .is_ok_and(|t| t > moment)
            {
                played.push((id.clone(), world));
            }
        }
    }
    Ok(played)
}

/// Copies worlds to backups of the same packs in another folder.
pub(crate) fn save_elsewhere(from: &Path, to: &Path, worlds: &[(String, String)]) -> Result<()> {
    for (id, world) in worlds {
        let pack = to.join(id);
        if !pack.is_dir() {
            return Err(Error::msg("That pack no longer exists"));
        }
        let temp = Staged::new(&pack)?;
        let source = from.join(id).join("files").join(WORLDS).join(world);
        copy(&source, &temp.0.join(WORLDS).join(world))?;
        Info::new(
            &pack,
            "Played in the folder your packs were in before",
            true,
        )?
        .write(&temp.0)?;
        fs::rename(&temp.0, new_backup(&pack))?;
    }
    Ok(())
}

/// Every world in every backup, with where it is. Newest first.
pub(super) fn all_backups(pack: &Path) -> Result<Vec<(WorldBackup, String, PathBuf)>> {
    let mut all = Vec::new();
    for (kind, of_pack) in [(BACKUPS, true), (WORLD_BACKUPS, false)] {
        for id in folders_in(&pack.join(kind))? {
            let folder = pack.join(kind).join(&id);
            let info = fs::read(folder.join(INFO)).ok();
            let info: Option<Info> = info.and_then(|t| serde_json::from_slice(&t).ok());
            let (false, Some(info)) = (id.starts_with(TEMP_PREFIX), info) else {
                continue;
            };
            let inside = if of_pack {
                folder.join("files").join(WORLDS)
            } else {
                folder.join(WORLDS)
            };
            for world in worlds_in(&inside)? {
                let backup = WorldBackup {
                    id: id.clone(),
                    created: info.created,
                    reason: info.name.as_ref().unwrap_or(&info.reason).clone(),
                    by_hand: info.by_hand,
                    played: info.played,
                    of_pack,
                };
                let path = inside.join(&world);
                all.push((backup, world, path));
            }
        }
    }
    all.sort_by_key(|(b, ..)| std::cmp::Reverse(b.created));
    Ok(all)
}

/// Names of the folders that Minecraft would show as a world.
pub(super) fn worlds_in(saves: &Path) -> Result<Vec<String>> {
    let mut names = folders_in(saves)?;
    names.retain(|name| {
        let file = |file: &str| saves.join(name).join(file).is_file();
        file("level.dat") || file("level.dat_old")
    });
    Ok(names)
}

/// The folder of a world in the pack. Only names that were found there are
/// accepted, which keeps paths out of here.
pub(super) fn existing(pack: &Path, world: &str) -> Result<PathBuf> {
    let saves = pack.join("files").join(WORLDS);
    let found = worlds_in(&saves)?.into_iter().find(|name| name == world);
    let name = found.ok_or_else(|| Error::msg("That world is no longer in this pack"))?;
    Ok(saves.join(name))
}

/// Windows doesn't tell capitals apart in names.
pub(super) fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn read_level(world: &Path) -> Level {
    level::read(&world.join("level.dat"))
        .or_else(|| level::read(&world.join("level.dat_old")))
        .unwrap_or_default()
}

pub(super) fn name_of(level: &Level, folder: &str) -> String {
    let name = level.name.as_ref().filter(|name| !name.trim().is_empty());
    name.map_or(folder, |name| name).to_owned()
}

fn last_played(level: &Level, world: &Path) -> Option<i64> {
    let changed = || {
        let time = fs::metadata(world.join("level.dat"))
            .ok()?
            .modified()
            .ok()?;
        i64::try_from(time.duration_since(UNIX_EPOCH).ok()?.as_secs()).ok()
    };
    level.last_played.or_else(changed)
}

pub(super) fn describe(
    path: &Path,
    folder: String,
    here: bool,
    backups: &[(WorldBackup, String, PathBuf)],
) -> WorldInfo {
    let level = read_level(path);
    let files = WalkDir::new(path).into_iter().filter_map(|e| e.ok());
    WorldInfo {
        name: name_of(&level, &folder),
        here,
        last_played: last_played(&level, path),
        mode: match level.mode {
            _ if level.hardcore => Some("Hardcore"),
            Some(0) => Some("Survival"),
            Some(1) => Some("Creative"),
            Some(2) => Some("Adventure"),
            Some(3) => Some("Spectator"),
            _ => None,
        },
        minecraft: level.minecraft,
        can_play: false,
        for_friends: false,
        can_lock: false,
        size: files
            .filter(|e| e.file_type().is_file())
            .filter_map(|e| Some(e.metadata().ok()?.len()))
            .sum(),
        backups: backups
            .iter()
            .filter(|(_, world, _)| *world == folder)
            .map(|(backup, ..)| backup.clone())
            .collect(),
        folder,
    }
}
