//! Backing up worlds by itself, before and after they are played.
//!
//! Most of a world doesn't change while someone plays, so a file that is the same in
//! the automatic backup before it isn't copied again. Both backups then have that
//! file, each under its own name. Backups that the player made never share a file.

use std::{
    collections::BTreeMap,
    fs::{self, File},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use super::{
    Store,
    backups::WORLDS,
    culprit::is_searching,
    settings::{read, write},
    world_ids::{ID, give_id},
    worlds::{Info, Staged, all_backups, clean_up, new_backup, worlds_in},
};
use crate::{Error, Progress, Result, game::playing, halt, packs_folder::free_space};

/// In Packyard's own folder, because it is about every pack.
const CHOICES: &str = "backups.json";
/// Since when worlds can have changed without Packyard being open to see it.
const CAUGHT_UP: &str = "worlds-seen.json";
/// An automatic backup never fills a drive further than this, in bytes.
const LEAVE_FREE: u64 = 2 * 1024 * 1024 * 1024;

/// When worlds are backed up without anyone asking for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlayBackups {
    pub before: bool,
    pub after: bool,
    /// How many automatic backups stay. The player's own are never deleted.
    pub keep: u32,
}

impl Default for PlayBackups {
    fn default() -> Self {
        Self {
            before: true,
            after: true,
            keep: 5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayMoment {
    Before,
    After,
}

/// Packs whose worlds were played without a backup afterwards, because Packyard was
/// closed before the game was.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Missed {
    pub packs: Vec<String>,
    /// For `caught_up`, once these are backed up. In seconds since 1970.
    pub at: u64,
}

/// What a file has to have in common with another to be the same. The game never
/// changes one without its time.
type Mark = (u64, SystemTime);

struct Changed {
    world: String,
    /// Relative paths of everything in it.
    files: BTreeMap<PathBuf, Mark>,
    /// The automatic backup that it can share files with.
    before: Option<(PathBuf, BTreeMap<PathBuf, Mark>)>,
}

impl Changed {
    fn shared(&self, path: &Path) -> Option<PathBuf> {
        let (folder, files) = self.before.as_ref()?;
        (files.get(path)? == &self.files[path]).then(|| folder.join(path))
    }
}

impl Store {
    pub fn play_backups(&self) -> Result<PlayBackups> {
        Ok(read(&self.beside.join(CHOICES))?.unwrap_or_default())
    }

    /// The number to clean up with. Never so few that going back to one backup
    /// could delete it.
    pub(super) fn kept_backups(&self) -> usize {
        self.play_backups().unwrap_or_default().keep.clamp(3, 50) as usize
    }

    pub fn save_play_backups(&self, choices: PlayBackups) -> Result<()> {
        write(&self.beside.join(CHOICES), &serde_json::to_vec(&choices)?)
    }

    /// Looks for worlds that were played since the last time that `caught_up` was told
    /// about, and still are different from their newest backup.
    pub fn missed_backups(&self) -> Result<Missed> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let at = now.map(|time| time.as_secs()).unwrap_or(0);
        let mut packs = Vec::new();
        // Without a last time, every old world would be copied at once.
        if let Some(since) = read::<u64>(&self.beside.join(CAUGHT_UP))?
            && self.play_backups()?.after
        {
            let since = UNIX_EPOCH + Duration::from_secs(since);
            for pack in self.list()?.packs {
                // One pack that can't be read shouldn't keep the others from a backup.
                if self.played_since(&pack.id, since).unwrap_or(false) {
                    packs.push(pack.id);
                }
            }
        }
        Ok(Missed { packs, at })
    }

    pub fn caught_up(&self, at: u64) -> Result<()> {
        write(&self.beside.join(CAUGHT_UP), &serde_json::to_vec(&at)?)
    }

    fn played_since(&self, id: &str, since: SystemTime) -> Result<bool> {
        let pack = self.folder(id)?;
        if is_searching(&pack) {
            return Ok(false);
        }
        let saves = pack.join("files").join(WORLDS);
        // The game writes this file whenever it saves a world.
        let saved = |world: &String| fs::metadata(saves.join(world).join("level.dat"))?.modified();
        let worlds = worlds_in(&saves)?;
        let played = worlds
            .iter()
            .any(|w| saved(w).is_ok_and(|time| time >= since));
        Ok(played && !changed_worlds(&pack)?.is_empty())
    }

    /// Backs up the worlds that are different from their newest backup, if the player
    /// wants that at this moment. `progress` is only called when there are any.
    pub fn back_up_played(
        &self,
        id: &str,
        moment: PlayMoment,
        progress: Progress<'_>,
    ) -> Result<()> {
        // Before and after playing are good moments to keep what works. Not being
        // able to is no reason to stop.
        let _ = self.note_working(id);
        let choices = self.play_backups()?;
        let (wanted, reason) = match moment {
            PlayMoment::Before => (choices.before, "Before you played"),
            PlayMoment::After => (choices.after, "After you played"),
        };
        // While looking for a broken mod, the only worlds there are for testing.
        // Those of a game that is running are backed up once it has stopped.
        if !wanted || is_searching(&self.folder(id)?) || is_playing(id) {
            return Ok(());
        }
        let pack = self.ready_for_worlds(id)?;
        let changed = changed_worlds(&pack)?;
        if changed.is_empty() {
            return Ok(());
        }
        check_room(&pack, &changed)?;

        let total = changed.iter().map(|c| c.files.len()).sum();
        let mut done = 0;
        progress(done, total);
        for one in &changed {
            let temp = Staged::new(&pack)?;
            let from = pack.join("files").join(WORLDS).join(&one.world);
            let to = temp.0.join(WORLDS).join(&one.world);
            give_id(&pack, &one.world);
            for (path, (_, time)) in &one.files {
                halt::check()?;
                put(
                    &from.join(path),
                    one.shared(path).as_deref(),
                    &to.join(path),
                    *time,
                )
                .map_err(|e| failed(&e.into()))?;
                done += 1;
                progress(done, total);
            }
            if from.join(ID).is_file() {
                fs::copy(from.join(ID), to.join(ID)).map_err(|e| failed(&e.into()))?;
            }
            // Started in the meantime, so this could be half of a change.
            if is_playing(id) {
                return Ok(());
            }
            Info::of_play(&pack, reason)?.write(&temp.0)?;
            fs::rename(&temp.0, new_backup(&pack))?;
            clean_up(&pack, &one.world, self.kept_backups());
        }
        Ok(())
    }
}

fn is_playing(id: &str) -> bool {
    playing().iter().any(|p| p == id)
}

fn failed(error: &Error) -> Error {
    Error::msg(format!("Your worlds couldn't be backed up. {error}"))
}

fn changed_worlds(pack: &Path) -> Result<Vec<Changed>> {
    let backups = all_backups(pack)?;
    let saves = pack.join("files").join(WORLDS);
    let mut changed = Vec::new();
    for world in worlds_in(&saves)? {
        halt::check()?;
        let files = files_in(&saves.join(&world))?;
        let mut theirs = backups.iter().filter(|(_, w, _)| *w == world).peekable();
        if let Some((.., newest)) = theirs.peek()
            && files_in(newest)? == files
        {
            continue;
        }
        let before = match theirs.find(|(b, ..)| !b.by_hand && !b.of_pack) {
            Some((.., path)) => Some((path.clone(), files_in(path)?)),
            None => None,
        };
        changed.push(Changed {
            world,
            files,
            before,
        });
    }
    Ok(changed)
}

fn files_in(world: &Path) -> Result<BTreeMap<PathBuf, Mark>> {
    let mut files = BTreeMap::new();
    for entry in WalkDir::new(world) {
        let entry = entry.map_err(std::io::Error::from)?;
        // Minecraft makes a new session.lock whenever it opens a world, and Packyard
        // adds the id. Neither says that the world changed.
        let name = entry.file_name();
        if !entry.file_type().is_file() || name == "session.lock" || name == ID {
            continue;
        }
        let about = entry.metadata().map_err(std::io::Error::from)?;
        if let Ok(path) = entry.path().strip_prefix(world) {
            files.insert(path.to_owned(), (about.len(), about.modified()?));
        }
    }
    Ok(files)
}

/// Puts a file in a backup. The time goes along, because the next backup looks at it.
fn put(from: &Path, shared: Option<&Path>, to: &Path, time: SystemTime) -> std::io::Result<()> {
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder)?;
    }
    // A file can only have so many names, and some drives don't allow two.
    if shared.is_some_and(|same| fs::hard_link(same, to).is_ok()) {
        return Ok(());
    }
    fs::copy(from, to)?;
    // Windows does this by itself. If it can't be done, the file is copied again
    // next time.
    if fs::metadata(to)?.modified()? != time
        && let Ok(file) = File::options().write(true).open(to)
    {
        let _ = file.set_modified(time);
    }
    Ok(())
}

fn check_room(pack: &Path, changed: &[Changed]) -> Result<()> {
    let sizes = changed.iter().flat_map(|one| {
        let new = one.files.iter().filter(|(p, _)| one.shared(p).is_none());
        new.map(|(_, (size, _))| size)
    });
    let needed: u64 = sizes.sum();
    match free_space(pack) {
        Some(free) if free < needed + LEAVE_FREE => Err(Error::msg(
            "Your worlds weren't backed up, because the drive with your packs is almost full. You can delete old backups in Storage.",
        )),
        _ => Ok(()),
    }
}
