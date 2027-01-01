use std::{
    fs,
    path::{Path, PathBuf},
};

use futures_util::{StreamExt, TryStreamExt, stream};
use serde::Serialize;
use uuid::Uuid;

use crate::{
    Api, Error, Loader, Pack, PackFile, Progress, Result, halt::WorkFolder,
    packs_folder::free_space, paths::safe_relative,
};

mod added;
mod adding;
mod area;
mod backups;
mod bring_over;
mod by_hand;
mod choosing;
mod claims;
mod contents;
mod crashed;
mod culprit;
mod data_packs;
mod explored;
mod exporting;
mod favourites;
mod fitting;
mod following;
mod game_settings;
mod help_file;
mod importing;
mod inventory;
mod key_clashes;
mod land;
mod last_run;
mod launcher_worlds;
mod library;
mod logs;
mod maps;
mod merge;
mod mod_groups;
mod mod_settings;
mod modpacks;
mod moving;
mod new_world;
mod older;
pub use waypoints::Waypoint;
pub use working::Working;
mod once;
mod origin;
mod own_picture;
mod play_time;
mod playing_backups;
mod ports;
mod removing;
mod repairing;
mod resource_packs;
mod schematics;
mod screenshots;
mod seed_map;
mod servers;
mod settings;
mod share;
mod shared_settings;
mod since;
mod speed;
mod starting;
mod storage;
mod switching;
mod test_start;
mod trying;
mod updates;
mod waypoints;
mod whole;
mod with_friends;
mod working;
mod world_details;
mod world_ids;
mod world_settings;
mod world_zip;
mod worlds;
mod zipping;

pub(crate) use adding::SHADER_MODS;
pub use adding::{AddOutcome, Adding, ShaderMod};
pub use area::{Area, AreaChoices, AreaDimension, Standing};
pub use backups::{Change, Snapshot};
pub(crate) use bring_over::LEFT_BEHIND;
pub use by_hand::{AddedFiles, ByHand, Listed};
pub use claims::Claimed;
pub use contents::Contents;
pub use crashed::{Cause, Crash, CrashMod};
pub use culprit::{Search, SearchStep, SearchedMod};
pub use data_packs::{AddedDataPack, AddingDataPack, DataPack};
pub use explored::WorldTile;
pub use following::{CollectionNews, Following};
pub use game_settings::{NewPackSettings, SettingsCopy, StartFrom};
pub use importing::{Collected, Imported, Missing};
pub use inventory::Carried;
pub use key_clashes::{KeyClash, KeyUse, Keys};
pub use land::{Land, LandChoice};
pub use last_run::{LastRun, RunState, Suspect};
pub use launcher_worlds::LauncherWorld;
pub use library::PackInfo;
pub use logs::{LogFile, LogKind, LogText};
pub use maps::{Map, Sorted};
pub use merge::{ChangeKind, PackChange};
pub use mod_groups::ModGroup;
pub use mod_settings::{ConfigChanged, ConfigFile, ConfigPage, ConfigUndo};
pub use moving::{Fate, MoveReport, MovedMod};
pub(crate) use once::can_be_shared;
pub use origin::{Origin, Source};
pub use own_picture::OwnPicture;
pub use play_time::PlayTime;
pub use playing_backups::{Missed, PlayBackups, PlayMoment};
pub use ports::{MissingMod, Port, StandIns};
pub use removing::{PlayedWorld, Removal};
pub use repairing::{Broken, Problem, Repaired};
pub use schematics::{CopyTarget, Schematic};
pub use screenshots::{PackScreenshot, Screenshot};
pub use seed_map::{Death, Position, SeedWorld};
pub(crate) use servers::plain;
pub use servers::{RecentServer, Server};
pub use settings::{Cover, PackSettingsPage};
pub use share::{ShareCode, SharedPack};
pub use shared_settings::{PackSharing, SharingChoices, SharingReport};
pub use speed::{SlowMod, SpeedRun};
pub use starting::Started;
pub(crate) use storage::folder_size;
pub use storage::{StoredBackup, StoredPack};
pub use switching::Switched;
pub use test_start::{TestOutcome, TestReport};
pub use trying::Trial;
pub(crate) use updates::CACHE;
pub use updates::{
    Applied, Faster, HeldBack, LeftOut, NewerVersion, Risk, Suggestion, Unchecked, Update,
    UpdateReport, Waiting,
};
pub use whole::{
    Basics, NewPack, NewerVersions, PackVersion, WholeApplied, WholeChoices, WholeReport,
};
pub use with_friends::FriendsMod;
pub use world_details::{WorldDetails, WorldRule};
pub use world_settings::{RuleChange, WorldChanges};
pub use worlds::{RecentWorld, WorldBackup, WorldInfo};
pub(crate) use worlds::{played_after, save_elsewhere};
pub(crate) use zipping::{ABOUT, preview as preview_own};

const PARALLEL_DOWNLOADS: usize = 24;
/// Unfinished work lives in folders with this prefix, so that a crash never
/// leaves a half-made pack in the list.
const TEMP_PREFIX: &str = ".tmp-";

/// The folder that holds every pack, see [`crate::PacksFolder`]:
/// `<root>/<pack id>/pack.json` plus the game folder `<root>/<pack id>/files`.
///
/// Calls that change a pack must not overlap. The app runs them one at a time, and
/// uses [`Store::claim`] for the ones that take long.
#[derive(Clone)]
pub struct Store {
    root: PathBuf,
    /// Where Packyard keeps what isn't in a pack, such as the settings for all of
    /// them. The packs themselves can be somewhere else.
    beside: PathBuf,
    claims: claims::Claims,
    /// The pack this copy has claimed, if any.
    held: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct PackList {
    pub packs: Vec<Pack>,
    /// Folders whose `pack.json` can't be read.
    pub unreadable: Vec<String>,
}

impl Store {
    /// Packs in Packyard's own folder.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        let beside = root.parent().unwrap_or(&root).to_owned();
        Self::open_in(beside, root)
    }

    /// Packs that the player keeps somewhere else. That can be on a drive that isn't
    /// there now, and then they are still on it.
    pub(crate) fn open_in(beside: PathBuf, root: PathBuf) -> Result<Self> {
        let store = Self {
            root,
            beside,
            claims: claims::Claims::default(),
            held: None,
        };
        if store.is_away() {
            return Ok(store);
        }
        let root = &store.root;
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            let name = entry.file_name();
            if name.to_string_lossy().starts_with(TEMP_PREFIX) || name == updates::CACHE {
                fs::remove_dir_all(entry.path())?;
            } else if entry.file_type()?.is_dir() {
                // If this fails, it is tried again before the pack is next changed.
                let _ = backups::recover(&entry.path());
            }
        }
        Ok(store)
    }

    /// Whether the folder with the packs is gone, such as with the drive it is on.
    pub fn is_away(&self) -> bool {
        !self.root.is_dir()
    }

    fn check_there(&self) -> Result<()> {
        if self.is_away() {
            return Err(Error::msg(format!(
                "Your packs are in {}, and that folder isn't there now. If it's on another drive, connect that first.",
                self.root.display()
            )));
        }
        Ok(())
    }

    /// Whether a new pack is being made.
    fn has_unfinished(&self) -> bool {
        let all = fs::read_dir(&self.root).into_iter().flatten().flatten();
        let mut names = all.map(|e| e.file_name());
        names.any(|name| name.to_string_lossy().starts_with(TEMP_PREFIX))
    }

    pub fn list(&self) -> Result<PackList> {
        self.check_there()?;
        let mut list = PackList {
            packs: Vec::new(),
            unreadable: Vec::new(),
        };
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || !entry.file_type()?.is_dir() {
                continue;
            }
            match read_pack(&entry.path()) {
                Ok(pack) if pack.id == name => list.packs.push(pack),
                _ => list.unreadable.push(name),
            }
        }
        list.packs.sort_by_key(|p| p.name.to_lowercase());
        Ok(list)
    }

    pub fn get(&self, id: &str) -> Result<Pack> {
        read_pack(&self.folder(id)?)
    }

    pub async fn create(
        &self,
        api: &Api,
        name: &str,
        minecraft: &str,
        loader: Loader,
        loader_version: Option<&str>,
    ) -> Result<Pack> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::msg("Give the pack a name"));
        }
        let pack = Pack {
            stand_ins: Default::default(),
            id: Uuid::new_v4().to_string(),
            name: name.to_owned(),
            version: "1.0.0".into(),
            minecraft: minecraft.to_owned(),
            loader,
            loader_version: api
                .chosen_loader_version(loader, minecraft, loader_version)
                .await?,
            files: Vec::new(),
            origin: None,
        };
        let temp = self.temp()?;
        fs::create_dir(temp.path.join("files"))?;
        write_pack(&temp.path, &pack)?;
        temp.keep_as(&self.root.join(&pack.id))?;
        Ok(pack)
    }

    /// The folder Minecraft uses for this pack: its mods, settings and worlds.
    pub fn game_folder(&self, id: &str) -> Result<PathBuf> {
        Ok(self.folder(id)?.join("files"))
    }

    /// Moves a pack to the Recycle Bin.
    pub fn delete(&self, id: &str) -> Result<()> {
        discard(&self.ready(id)?)
    }

    /// Takes a file out of the pack and moves it to the Recycle Bin.
    pub fn remove_file(&self, id: &str, path: &str) -> Result<Pack> {
        let folder = self.ready_for(id, backups::only_looks([path].into_iter()))?;
        let mut pack = read_pack(&folder)?;
        let index = pack
            .files
            .iter()
            .position(|f| f.path == path)
            .ok_or_else(|| Error::msg("That file isn't in this pack"))?;
        let on_disk = folder.join("files").join(safe_relative(path)?);
        if on_disk.exists() {
            discard(&on_disk)?;
        }
        pack.files.remove(index);
        // A stand-in that was removed isn't a choice any more.
        pack.stand_ins.retain(|_, port| {
            pack.files
                .iter()
                .any(|f| f.project_id.as_ref() == Some(port))
        });
        write_pack(&folder, &pack)?;
        Ok(pack)
    }

    /// Makes a pack file with the extras that belong in every pack.
    pub fn export(&self, api: &Api, id: &str, to: &Path) -> Result<()> {
        self.export_with(api, id, None, to)
    }

    fn folder(&self, id: &str) -> Result<PathBuf> {
        let missing = || Error::msg("That pack no longer exists");
        // Ids are always UUIDs, which also keeps paths out of here.
        Uuid::try_parse(id).map_err(|_| missing())?;
        self.check_there()?;
        let folder = self.root.join(id);
        folder.is_dir().then_some(folder).ok_or_else(missing)
    }

    /// A work folder that is deleted unless it is turned into a pack.
    fn temp(&self) -> Result<WorkFolder> {
        self.check_there()?;
        self.work_folder(self.root.join(format!("{TEMP_PREFIX}{}", Uuid::new_v4())))
    }
}

pub(crate) async fn download_all(
    api: &Api,
    files: &[PackFile],
    folder: &Path,
    progress: Progress<'_>,
) -> Result<()> {
    check_space(files, folder)?;
    let mut jobs = Vec::new();
    for file in files {
        let to = folder.join(safe_relative(&file.path)?);
        jobs.push(async move { api.download(file, &to).await });
    }
    progress(0, files.len());
    stream::iter(jobs)
        .buffer_unordered(PARALLEL_DOWNLOADS)
        .try_fold(0, |done, ()| async move {
            progress(done + 1, files.len());
            Ok(done + 1)
        })
        .await?;
    Ok(())
}

/// Left free next to what is downloaded, as a full drive breaks other things too.
const SPARE: u64 = 100_000_000;

/// Says before downloading that it won't fit, instead of failing halfway.
fn check_space(files: &[PackFile], folder: &Path) -> Result<()> {
    let needed = files.iter().map(|f| f.size).fold(0, u64::saturating_add);
    match free_space(folder) {
        Some(free) if needed > 0 => room_for(needed, free),
        _ => Ok(()),
    }
}

fn room_for(needed: u64, free: u64) -> Result<()> {
    let missing = needed.saturating_add(SPARE).saturating_sub(free);
    if missing == 0 {
        return Ok(());
    }
    let amount = if missing < 1_000_000_000 {
        format!("{} MB", missing.div_ceil(1_000_000))
    } else {
        format!("{:.1} GB", missing.div_ceil(100_000_000) as f64 / 10.0)
    };
    Err(Error::msg(format!(
        "There isn't enough room on your drive. Free up {amount} more, then try again."
    )))
}

fn read_pack(folder: &Path) -> Result<Pack> {
    Ok(serde_json::from_slice(&fs::read(
        folder.join("pack.json"),
    )?)?)
}

/// Writes to a second file first, so a crash can't leave half a `pack.json`.
fn write_pack(folder: &Path, pack: &Pack) -> Result<()> {
    let before = read_pack(folder).ok();
    let temp = folder.join("pack.json.tmp");
    fs::write(&temp, serde_json::to_vec_pretty(pack)?)?;
    fs::rename(temp, folder.join("pack.json"))?;
    // Without this the pack still works. There may be a warning too many later.
    let _ = since::note(folder, before.as_ref(), pack);
    // The same goes for a resource pack that has to be switched on again.
    if let Some(before) = &before {
        let _ = resource_packs::follow(&folder.join("files"), before, pack);
    }
    Ok(())
}

#[cfg(not(test))]
pub(crate) fn discard(path: &Path) -> Result<()> {
    // Windows refuses while something still reads one of the files, such as a virus
    // scanner or Packyard itself, and that is usually over within a moment.
    let mut tries = 0;
    loop {
        let Err(error) = trash::delete(path) else {
            return Ok(());
        };
        tries += 1;
        if tries == 10 || !path.exists() {
            return Err(Error::msg(format!(
                "Couldn't move it to the Recycle Bin. Minecraft or another program may be \
                 using it. Turn it off in the game or close the game, then try again. ({error})"
            )));
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

/// Tests shouldn't fill the Recycle Bin of whoever runs them.
#[cfg(test)]
pub(crate) fn discard(path: &Path) -> Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)?;
    } else {
        fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
