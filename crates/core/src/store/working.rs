//! Keeps the mods and settings of the last game that didn't crash, so that a pack can
//! go back to them. Worlds are never part of it.
//!
//! The official launcher starts the game, so this looks at its log afterwards. It
//! looks before Packyard changes anything, while the pack is still what was played.
//! The copy is in `<pack>/working`.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    Store, TEMP_PREFIX,
    backups::{BACKUPS, Swap, clean_up, copy, create_with, discard_snapshot, each_file},
    culprit::{SAME_CRASH_SECONDS, is_searching},
    last_run::{newest, read_text},
    once::{Kept, is_packed},
    read_pack,
    settings::{read, write},
};
use crate::{
    Error, Pack, Result,
    crash::{Ending, ending},
    game::playing,
    mrpack::SHARED_FOLDERS,
    packs_folder::free_space,
};

/// In a pack's folder.
pub(super) const WORKING: &str = "working";
const INFO: &str = "working.json";
/// A copy is never made when it would leave less room than this, in bytes.
const LEAVE_FREE: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct Info {
    /// When that game ended, in milliseconds since 1970.
    at: u64,
}

/// What the pack can go back to.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Working {
    /// When it was last played like that, in seconds since 1970.
    pub at: u64,
    pub minecraft: String,
}

impl Store {
    /// Keeps a copy of the pack if the last game went fine and nothing changed since.
    pub fn note_working(&self, id: &str) -> Result<()> {
        let folder = self.free(id)?;
        let game = folder.join("files");
        let log = game.join("logs").join("latest.log");
        let Some(ended) = modified(&log) else {
            return Ok(());
        };
        let at = millis(ended);
        if info(&folder).is_some_and(|kept| kept.at >= at) {
            return Ok(());
        }
        let changed_since = |path: PathBuf| modified(&path).is_some_and(|time| time > ended);
        if changed_since(folder.join("pack.json"))
            || changed_since(game.join("mods"))
            || is_searching(&folder)
            || playing().iter().any(|p| p == id)
        {
            return Ok(());
        }
        // Java can stop so suddenly that the log doesn't say anything about it.
        let start = ended.checked_sub(Duration::from_secs(SAME_CRASH_SECONDS));
        let start = start.unwrap_or(UNIX_EPOCH);
        if ending(&read_text(&log)?) != Ending::Started
            || newest(&game, "hs_err_pid", ".log", start).is_some()
            || newest(&game.join("crash-reports"), "crash-", ".txt", start).is_some()
        {
            return Ok(());
        }
        keep(&folder, at)
    }

    /// Nothing if no game went fine yet, or the pack is still the same as then.
    pub fn last_working(&self, id: &str) -> Result<Option<Working>> {
        let folder = self.folder(id)?;
        let source = folder.join(WORKING);
        let Some(Info { at }) = info(&folder) else {
            return Ok(None);
        };
        let (then, now) = (read_pack(&source)?, read_pack(&folder)?);
        let same = then.minecraft == now.minecraft
            && then.loader == now.loader
            && then.loader_version == now.loader_version
            && contents(&source.join("files"))? == contents(&folder.join("files"))?;
        Ok((!same).then_some(Working {
            at: at / 1000,
            minecraft: then.minecraft,
        }))
    }

    /// Puts the mods and settings of the last game that went fine back. The pack as
    /// it is now is backed up first, and worlds stay as they are.
    pub fn restore_working(&self, id: &str) -> Result<Pack> {
        let folder = self.ready(id)?;
        let source = folder.join(WORKING);
        if info(&folder).is_none() {
            return Err(Error::msg("That copy of the pack no longer exists"));
        }
        let then = read_pack(&source)?;
        let now = read_pack(&folder)?;
        let pack = Pack {
            id: now.id,
            name: now.name,
            ..then
        };
        let reason = "Before going back to when it worked";
        let backup = create_with(&folder, reason, false, Vec::new(), &[])?;
        let put_back = (|| {
            let mut swap = Swap::begin(&folder)?;
            for name in SHARED_FOLDERS {
                let target = swap.stage(name)?;
                copy(&source.join("files").join(name), &target)?;
            }
            swap.finish(&pack)
        })();
        if put_back.is_err() {
            discard_snapshot(&folder, &backup);
        }
        put_back?;
        clean_up(&folder, self.kept_backups());
        Ok(pack)
    }
}

fn info(folder: &Path) -> Option<Info> {
    read(&folder.join(WORKING).join(INFO)).ok().flatten()
}

/// Replaces the copy with one of the pack as it is now.
fn keep(folder: &Path, at: u64) -> Result<()> {
    let game = folder.join("files");
    let size: u64 = contents(&game)?.values().map(Content::size).sum();
    if free_space(folder).is_some_and(|free| free < size + LEAVE_FREE) {
        return Ok(());
    }
    // Among the backups, what was left over by a power cut gets cleaned up.
    let temp = folder
        .join(BACKUPS)
        .join(format!("{TEMP_PREFIX}{}", Uuid::new_v4()));
    let kept = Kept::beside(folder);
    let target = folder.join(WORKING);
    let result = (|| {
        for name in SHARED_FOLDERS {
            each_file(&game.join(name), &temp.join("files").join(name), |a, b| {
                if is_packed(a) {
                    kept.put(a, b)
                } else {
                    fs::copy(a, b).map(drop)
                }
            })?;
        }
        fs::copy(folder.join("pack.json"), temp.join("pack.json"))?;
        write(&temp.join(INFO), &serde_json::to_vec(&Info { at })?)?;
        if target.exists() {
            fs::remove_dir_all(&target)?;
        }
        fs::rename(&temp, &target)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&temp);
    }
    result
}

/// Mods and other archives are told apart by their size, the rest by what's in it.
#[derive(PartialEq, Eq)]
enum Content {
    Packed(u64),
    Text(Vec<u8>),
}

impl Content {
    fn size(&self) -> u64 {
        match self {
            Self::Packed(size) => *size,
            Self::Text(data) => data.len() as u64,
        }
    }
}

fn contents(game: &Path) -> Result<BTreeMap<PathBuf, Content>> {
    let mut found = BTreeMap::new();
    for name in SHARED_FOLDERS {
        let root = game.join(name);
        if !root.is_dir() {
            continue;
        }
        for entry in walkdir::WalkDir::new(&root) {
            let entry = entry.map_err(std::io::Error::from)?;
            if !entry.file_type().is_file() {
                continue;
            }
            let content = if is_packed(entry.path()) {
                Content::Packed(entry.metadata().map_err(std::io::Error::from)?.len())
            } else {
                Content::Text(fs::read(entry.path())?)
            };
            let path = entry.path().strip_prefix(game).unwrap_or(entry.path());
            found.insert(path.to_owned(), content);
        }
    }
    Ok(found)
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn millis(time: SystemTime) -> u64 {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    since.as_millis().try_into().unwrap_or(u64::MAX)
}
