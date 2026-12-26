//! What takes up space, and deleting backups to get some back.

use std::{collections::HashSet, fs, path::Path};

use serde::Serialize;
use walkdir::WalkDir;

use super::{
    Pack, Snapshot, Store,
    backups::{BACKUPS, WORLDS, folders_in, list},
    culprit::worlds_aside,
    discard,
    once::can_be_shared,
    worlds::{WORLD_BACKUPS, all_backups},
};
use crate::{
    Error, Result,
    file_id::{FileId, identify},
};

/// When the newest automatic backup was made that the player deleted.
const FORGOTTEN: &str = "newest-deleted.txt";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StoredBackup {
    pub id: String,
    /// The world this is a backup of, or nothing for the whole pack.
    pub world: Option<String>,
    /// Seconds since 1970.
    pub created: i64,
    pub reason: String,
    pub by_hand: bool,
    /// What deleting it gives back.
    pub size: u64,
    /// Worlds in it that the pack doesn't have any more.
    pub gone_worlds: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct StoredPack {
    pub id: String,
    pub name: String,
    /// Everything together.
    pub size: u64,
    /// Mods, resource packs and shaders.
    pub mods: u64,
    pub worlds: u64,
    pub backups_size: u64,
    /// Newest first.
    pub backups: Vec<StoredBackup>,
}

impl Store {
    /// The size of every pack, the largest first.
    pub fn storage(&self) -> Result<Vec<StoredPack>> {
        let mut sizes = Sizes::default();
        let packs = self.list()?.packs.into_iter();
        let all: Result<Vec<_>> = packs.map(|pack| self.measure(pack, &mut sizes)).collect();
        let mut all = all?;
        all.sort_by_key(|p| std::cmp::Reverse(p.size));
        Ok(all)
    }

    /// The size of one pack.
    pub fn pack_storage(&self, id: &str) -> Result<StoredPack> {
        self.measure(self.get(id)?, &mut Sizes::default())
    }

    fn measure(&self, pack: Pack, sizes: &mut Sizes) -> Result<StoredPack> {
        let folder = self.folder(&pack.id)?;
        let game = folder.join("files");
        let content = ["mods", "resourcepacks", "shaderpacks"];
        let backups = [BACKUPS, WORLD_BACKUPS];
        let backups_size = backups.iter().map(|f| sizes.add(&folder.join(f))).sum();
        let rest = WalkDir::new(&folder).max_depth(1).into_iter().flatten();
        let rest = rest.filter(|e| e.depth() == 1 && !backups.iter().any(|b| e.file_name() == *b));
        let rest: u64 = rest.map(|e| folder_size(e.path())).sum();
        Ok(StoredPack {
            size: rest + backups_size,
            mods: content.iter().map(|f| folder_size(&game.join(f))).sum(),
            worlds: folder_size(&game.join(WORLDS)) + folder_size(&worlds_aside(&folder)),
            backups_size,
            backups: stored_backups(&folder)?,
            id: pack.id,
            name: pack.name,
        })
    }

    /// Moves backups of a pack or of its worlds to the Recycle Bin.
    pub fn delete_backups(&self, id: &str, backups: &[String]) -> Result<()> {
        let folder = self.free(id)?;
        let whole = list(&folder)?;
        let all = stored_backups(&folder)?;
        let mut chosen = Vec::new();
        for backup in backups {
            // Only names that were found there, which keeps paths out of here.
            let kinds = [BACKUPS, WORLD_BACKUPS].map(|kind| folder.join(kind));
            let found = all.iter().any(|b| b.id == *backup);
            let path = kinds.iter().map(|k| k.join(backup)).find(|p| p.is_dir());
            let path = path.filter(|_| found);
            chosen.push(path.ok_or_else(|| Error::msg("That backup no longer exists"))?);
        }
        for path in chosen {
            discard(&path)?;
            let same = |b: &&Snapshot| !b.by_hand && path.ends_with(&b.id);
            if let Some(backup) = whole.iter().find(same) {
                let newest = backup.created.max(newest_deleted(&folder));
                fs::write(folder.join(FORGOTTEN), newest.to_string())?;
            }
        }
        Ok(())
    }
}

/// An older backup than this doesn't belong to the last update any more, even if
/// it is the newest one that is left.
pub(super) fn newest_deleted(pack: &Path) -> i64 {
    let text = fs::read_to_string(pack.join(FORGOTTEN)).ok();
    text.and_then(|t| t.trim().parse().ok()).unwrap_or(0)
}

fn stored_backups(pack: &Path) -> Result<Vec<StoredBackup>> {
    let mut here = folders_in(&pack.join("files").join(WORLDS))?;
    here.extend(folders_in(&worlds_aside(pack))?);
    let here: HashSet<String> = here.iter().map(|w| w.to_lowercase()).collect();
    let gone = |world: &String| !here.contains(&world.to_lowercase());

    let mut all = Vec::new();
    for backup in list(pack)? {
        all.push(StoredBackup {
            size: own_size(&pack.join(BACKUPS).join(&backup.id)),
            world: None,
            created: backup.created,
            by_hand: backup.stays(),
            reason: backup.name.unwrap_or(backup.reason),
            gone_worlds: backup.worlds.into_iter().filter(gone).collect(),
            id: backup.id,
        });
    }
    for (backup, world, _) in all_backups(pack)? {
        if !backup.of_pack {
            all.push(StoredBackup {
                size: own_size(&pack.join(WORLD_BACKUPS).join(&backup.id)),
                created: backup.created,
                reason: backup.reason,
                by_hand: backup.by_hand,
                gone_worlds: Some(world.clone()).into_iter().filter(gone).collect(),
                world: Some(world),
                id: backup.id,
            });
        }
    }
    all.sort_by_key(|b| std::cmp::Reverse(b.created));
    Ok(all)
}

/// Adds up sizes, with a file that is in more than one backup only once.
#[derive(Default)]
struct Sizes(HashSet<FileId>);

impl Sizes {
    fn add(&mut self, folder: &Path) -> u64 {
        let is_new = |path: &Path| match identify(path) {
            Ok((id, links)) if links > 1 => self.0.insert(id),
            _ => true,
        };
        size_of(folder, is_new)
    }
}

/// What deleting a backup gives back. Not a file that another backup has too.
fn own_size(backup: &Path) -> u64 {
    size_of(backup, |path| {
        !identify(path).is_ok_and(|(_, links)| links > 1)
    })
}

fn size_of(folder: &Path, mut counts: impl FnMut(&Path) -> bool) -> u64 {
    WalkDir::new(folder)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_file())
        .filter(|entry| !can_be_shared(entry.path()) || counts(entry.path()))
        .filter_map(|entry| Some(entry.metadata().ok()?.len()))
        .sum()
}

/// The size of all files in a folder, which doesn't have to exist.
pub(crate) fn folder_size(folder: &Path) -> u64 {
    WalkDir::new(folder)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| Some(entry.metadata().ok()?.len()))
        .sum()
}
