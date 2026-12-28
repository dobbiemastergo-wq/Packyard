//! Keeps a mod only once, however many backups it is in. The backups of all packs
//! on a drive then have the same file, each under its own name.
//!
//! Packs themselves never share a file, neither with each other nor with a backup.
//! When someone copies another file over a mod in Explorer, Windows changes the file
//! itself, so it would change in every pack that has it. Nobody works in the folders
//! of backups, and Packyard only adds and deletes files there.

use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

use uuid::Uuid;
use walkdir::WalkDir;

use super::{
    Store, TEMP_PREFIX,
    backups::{BACKUPS, folders_in},
    working::WORKING,
    worlds::WORLD_BACKUPS,
};
use crate::{Result, file_id::identify, halt, kind::OFF, mrpack::SHARED_FOLDERS};

/// Its name, without what says that it is switched off, and its size.
type Key = (String, u64);

/// The mods and other packed files in backups.
#[derive(Default)]
pub(super) struct Kept(HashMap<Key, Vec<PathBuf>>);

impl Kept {
    /// Those of every pack that is next to this one.
    pub fn beside(pack: &Path) -> Self {
        let mut kept = Self::default();
        let Some(all) = pack.parent() else {
            return kept;
        };
        // What can't be read is simply not used.
        for name in folders_in(all).unwrap_or_default() {
            for file in backed_up(&all.join(name)) {
                kept.add(file);
            }
        }
        kept
    }

    fn add(&mut self, file: PathBuf) {
        if let Some(key) = key(&file) {
            self.0.entry(key).or_default().push(file);
        }
    }

    fn same(&self, file: &Path) -> Option<&PathBuf> {
        let mut all = self.0.get(&key(file)?)?.iter();
        all.find(|other| is_same(file, other).unwrap_or(false))
    }

    /// Puts a file in a backup.
    pub fn put(&self, from: &Path, to: &Path) -> io::Result<()> {
        // A file can only have so many names, and some drives don't allow two.
        let linked = self.same(from).map(|same| fs::hard_link(same, to));
        match linked {
            Some(Ok(())) => Ok(()),
            _ => fs::copy(from, to).map(drop),
        }
    }
}

impl Store {
    /// Does it for the backups that there are already. Backups can be made and
    /// deleted in the meantime.
    pub fn store_once(&self) -> Result<()> {
        let mut kept = Kept::default();
        for pack in folders_in(&self.root)? {
            for file in backed_up(&self.root.join(pack)) {
                halt::check()?;
                match kept.same(&file) {
                    // Whatever goes wrong, the backup still has its own file.
                    Some(same) => drop(replace(&file, same)),
                    None => kept.add(file),
                }
            }
        }
        Ok(())
    }
}

/// Lets a file be the same one as another, which has the same in it.
fn replace(file: &Path, same: &Path) -> io::Result<()> {
    if identify(file)?.0 == identify(same)?.0 {
        return Ok(());
    }
    let temp = file.with_file_name(format!("{TEMP_PREFIX}{}", Uuid::new_v4()));
    fs::hard_link(same, &temp)?;
    let done = fs::rename(&temp, file);
    if done.is_err() {
        let _ = fs::remove_file(temp);
    }
    done
}

/// Whether this is a file that is kept only once.
pub(super) fn is_packed(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let name = name.to_lowercase();
    let name = name.strip_suffix(OFF).unwrap_or(&name);
    name.ends_with(".jar") || name.ends_with(".zip")
}

/// Whether another backup can have this same file. In backups of worlds that is
/// everything, see [`super::playing_backups`].
pub(crate) fn can_be_shared(path: &Path) -> bool {
    is_packed(path) || path.iter().any(|part| part == WORLD_BACKUPS)
}

fn backed_up(pack: &Path) -> Vec<PathBuf> {
    let backups = pack.join(BACKUPS);
    let names = folders_in(&backups).unwrap_or_default();
    let mut found = Vec::new();
    let all = names.iter().filter(|n| !n.starts_with(TEMP_PREFIX));
    // The copy of the last game that went fine counts too.
    for copy in all.map(|n| backups.join(n)).chain([pack.join(WORKING)]) {
        for folder in SHARED_FOLDERS {
            let files = WalkDir::new(copy.join("files").join(folder));
            let files = files.into_iter().filter_map(|e| e.ok());
            let files = files.filter(|e| e.file_type().is_file() && is_packed(e.path()));
            found.extend(files.map(|e| e.into_path()));
        }
    }
    found
}

fn key(file: &Path) -> Option<Key> {
    let name = file.file_name()?.to_string_lossy().to_lowercase();
    let name = name.strip_suffix(OFF).unwrap_or(&name).to_owned();
    Some((name, fs::metadata(file).ok()?.len()))
}

fn is_same(one: &Path, other: &Path) -> io::Result<bool> {
    if identify(one)?.0 == identify(other)?.0 {
        return Ok(true);
    }
    let mut one = File::open(one)?;
    let mut other = File::open(other)?;
    let (mut a, mut b) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    loop {
        let read = one.read(&mut a)?;
        if read == 0 {
            return Ok(other.read(&mut b)? == 0);
        }
        // Too short is an error, and then they aren't the same either.
        other.read_exact(&mut b[..read])?;
        if a[..read] != b[..read] {
            return Ok(false);
        }
    }
}
