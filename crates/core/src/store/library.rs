//! What the library shows about packs besides the packs themselves, and copying
//! a pack.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
    time::SystemTime,
};

use serde::Serialize;
use uuid::Uuid;

use super::{
    LEFT_BEHIND, Store,
    backups::folders_in,
    bring_over::copy_game,
    importing::MISSING,
    moving::BESIDE,
    origin, read_pack,
    screenshots::changed,
    settings::{read, write},
    write_pack,
};
use crate::{Error, Pack, Progress, Result, extras::WORLDS};

const GROUPS: &str = "groups.json";
const PINNED: &str = "pinned-packs.json";
const MAX_GROUP: usize = 40;

/// Times are in seconds since 1970.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PackInfo {
    pub group: Option<String>,
    pub last_played: Option<u64>,
    pub created: Option<u64>,
    pub worlds: usize,
    /// Shown before the other packs.
    pub pinned: bool,
}

impl Store {
    /// By the id of each pack.
    pub fn library(&self) -> Result<BTreeMap<String, PackInfo>> {
        let mut groups = self.groups();
        let pinned = self.pinned();
        let mut all = BTreeMap::new();
        for pack in self.list()?.packs {
            let folder = self.folder(&pack.id)?;
            let log = folder.join("files").join("logs").join("latest.log");
            let created = fs::metadata(&folder).and_then(|info| info.created()).ok();
            let since = |time: SystemTime| time.duration_since(SystemTime::UNIX_EPOCH).ok();
            let info = PackInfo {
                group: groups.remove(&pack.id),
                last_played: log.is_file().then(|| changed(&log)),
                created: created.and_then(since).map(|time| time.as_secs()),
                worlds: folders_in(&folder.join("files").join(WORLDS))?.len(),
                pinned: pinned.contains(&pack.id),
            };
            all.insert(pack.id, info);
        }
        Ok(all)
    }

    /// Puts a pack in a group, or in none. A group exists as long as it has packs.
    pub fn set_group(&self, id: &str, group: Option<&str>) -> Result<()> {
        self.folder(id)?;
        let group = group.map(str::trim).filter(|g| !g.is_empty());
        if group.is_some_and(|g| g.chars().count() > MAX_GROUP) {
            return Err(Error::msg("That name is too long"));
        }
        let mut groups = self.groups();
        groups.retain(|pack, _| pack != id && self.folder(pack).is_ok());
        if let Some(group) = group {
            // The same name in other capitals is the same group.
            let same = groups
                .values()
                .find(|g| g.to_lowercase() == group.to_lowercase());
            let group = same.cloned().unwrap_or_else(|| group.to_owned());
            groups.insert(id.to_owned(), group);
        }
        write(&self.groups_file(), &serde_json::to_vec_pretty(&groups)?)
    }

    /// Keeps a pack at the top of the library, or lets it go back among the others.
    pub fn pin_pack(&self, id: &str, pinned: bool) -> Result<()> {
        self.folder(id)?;
        let mut all = self.pinned();
        all.retain(|pack| pack != id && self.folder(pack).is_ok());
        if pinned {
            all.insert(id.to_owned());
        }
        write(&self.beside.join(PINNED), &serde_json::to_vec_pretty(&all)?)
    }

    /// Makes a second pack with the same mods and settings, and with copies of the
    /// worlds if asked.
    pub async fn copy_pack(
        &self,
        id: &str,
        name: &str,
        worlds: bool,
        progress: Progress<'_>,
    ) -> Result<Pack> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::msg("Give the copy a name"));
        }
        let folder = self.ready(id)?;
        let pack = Pack {
            id: Uuid::new_v4().to_string(),
            name: name.to_owned(),
            ..read_pack(&folder)?
        };
        let mut skip = LEFT_BEHIND.to_vec();
        if !worlds {
            skip.push(WORLDS);
        }
        let temp = self.temp()?;
        copy_game(
            &folder.join("files"),
            &temp.path.join("files"),
            &skip,
            progress,
        )
        .await?;
        for name in BESIDE.into_iter().chain([MISSING]) {
            if folder.join(name).is_file() {
                fs::copy(folder.join(name), temp.path.join(name))?;
            }
        }
        origin::copy_records(&folder, &temp.path)?;
        write_pack(&temp.path, &pack)?;
        self.keep_out_as(id, &pack.id)?;
        temp.keep_as(&self.root.join(&pack.id))?;
        // The copy is fine without it.
        let _ = self.set_group(&pack.id, self.groups().get(id).map(String::as_str));
        Ok(pack)
    }

    fn pinned(&self) -> BTreeSet<String> {
        let file = self.beside.join(PINNED);
        read(&file).ok().flatten().unwrap_or_default()
    }

    /// Next to the folder of all packs, because everything in there is a pack.
    fn groups_file(&self) -> PathBuf {
        self.beside.join(GROUPS)
    }

    /// Group names by pack. If they can't be read, the packs are still there.
    fn groups(&self) -> BTreeMap<String, String> {
        read(&self.groups_file()).ok().flatten().unwrap_or_default()
    }
}
