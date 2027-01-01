//! Worlds from normal Minecraft, which the official launcher keeps in `.minecraft`.
//! They are only read there: what Packyard gets is always a copy.

use std::{fs, path::Path};

use serde::Serialize;
use uuid::Uuid;

use super::{
    Store, WorldInfo,
    backups::WORLDS,
    bring_over::copy_game,
    read_pack,
    world_ids::forget_id,
    worlds::{Staged, describe, free_name, worlds_in},
    write_pack,
};
use crate::{Api, Error, Loader, Pack, Progress, Result, game, packs_folder::free_space, versions};

/// What copying worlds leaves free on the drive, in bytes.
const LEAVE_FREE: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Serialize)]
pub struct LauncherWorld {
    #[serde(flatten)]
    pub world: WorldInfo,
    /// Last played in a newer Minecraft than the pack has, which can damage a world.
    pub newer: bool,
}

impl Store {
    /// The worlds in this `.minecraft` folder, the last played first. With a pack, it
    /// also says which are too new for it.
    pub fn launcher_worlds(
        &self,
        minecraft: &Path,
        for_pack: Option<&str>,
    ) -> Result<Vec<LauncherWorld>> {
        let version = match for_pack {
            Some(id) => Some(read_pack(&self.folder(id)?)?.minecraft),
            None => None,
        };
        let saves = minecraft.join(WORLDS);
        let mut worlds: Vec<LauncherWorld> = worlds_in(&saves)?
            .into_iter()
            .map(|folder| {
                let world = describe(&saves.join(&folder), folder, true, &[]);
                let newer = match (&world.minecraft, &version) {
                    (Some(theirs), Some(ours)) => is_newer_release(theirs, ours),
                    _ => false,
                };
                LauncherWorld { world, newer }
            })
            .collect();
        worlds.sort_by_key(|w| std::cmp::Reverse(w.world.last_played));
        Ok(worlds)
    }

    /// Copies one of those worlds to a pack, under another name if the pack already
    /// has one with this name. Returns the name of its folder there.
    pub async fn bring_world(
        &self,
        minecraft: &Path,
        world: &str,
        id: &str,
        progress: Progress<'_>,
    ) -> Result<String> {
        let pack = self.ready_for_worlds(id)?;
        check(minecraft, &[world.to_owned()], &pack)?;
        let temp = Staged::new(&pack)?;
        let fresh = temp.0.join(world);
        copy_one(minecraft, world, &fresh, progress).await?;
        forget_id(&fresh)?;
        still_closed()?;

        let saves = pack.join("files").join(WORLDS);
        fs::create_dir_all(&saves)?;
        let name = free_name(&saves, world);
        fs::rename(fresh, saves.join(&name))?;
        Ok(name)
    }

    /// Makes a pack without mods for these worlds, with the newest Minecraft that one
    /// of them was played in.
    pub async fn pack_of_worlds(
        &self,
        api: &Api,
        minecraft: &Path,
        worlds: &[String],
        progress: Progress<'_>,
    ) -> Result<Pack> {
        check(minecraft, worlds, &self.root)?;
        let known = self.launcher_worlds(minecraft, None)?;
        let played: Vec<&str> = known
            .iter()
            .filter(|w| worlds.contains(&w.world.folder))
            .filter_map(|w| w.world.minecraft.as_deref())
            .collect();
        let all = api.minecraft_snapshots_too().await?;
        let newest = match all.iter().find(|v| played.contains(&v.as_str())) {
            Some(version) => version.clone(),
            // Before Minecraft 1.9, worlds didn't say it.
            None => {
                let newest = api.minecraft_versions().await?.into_iter().next();
                newest.ok_or_else(|| Error::msg("There is no Minecraft version to choose"))?
            }
        };
        let pack = Pack {
            stand_ins: Default::default(),
            id: Uuid::new_v4().to_string(),
            name: "My worlds".into(),
            version: "1.0.0".into(),
            minecraft: newest,
            loader: Loader::Vanilla,
            loader_version: String::new(),
            files: Vec::new(),
            origin: None,
        };
        let temp = self.temp()?;
        let saves = temp.path.join("files").join(WORLDS);
        fs::create_dir_all(&saves)?;
        for world in worlds {
            copy_one(minecraft, world, &saves.join(world), progress).await?;
        }
        still_closed()?;
        write_pack(&temp.path, &pack)?;
        temp.keep_as(&self.root.join(&pack.id))?;
        Ok(pack)
    }
}

/// Without letters, because snapshots can't be compared with releases.
fn is_newer_release(a: &str, b: &str) -> bool {
    let release = |v: &str| v.chars().all(|c| c.is_ascii_digit() || c == '.');
    release(a) && release(b) && versions::is_newer(a, b)
}

/// Whether these worlds can be copied now. Only names that were found there are
/// accepted, which keeps paths out of here.
fn check(minecraft: &Path, worlds: &[String], to: &Path) -> Result<()> {
    let saves = minecraft.join(WORLDS);
    let found = worlds_in(&saves)?;
    if worlds.is_empty() || !worlds.iter().all(|world| found.contains(world)) {
        return Err(Error::msg("That world is no longer in normal Minecraft"));
    }
    still_closed()?;
    let needed: u64 = worlds
        .iter()
        .map(|world| describe(&saves.join(world), world.clone(), true, &[]).size)
        .sum();
    match free_space(to) {
        Some(free) if free < needed + LEAVE_FREE => Err(Error::msg(
            "The drive with your packs is too full to copy this.",
        )),
        _ => Ok(()),
    }
}

/// A world that is being played changes while it is copied.
fn still_closed() -> Result<()> {
    if game::any_running() {
        return Err(Error::msg(
            "Close Minecraft first, so that the world is copied as a whole.",
        ));
    }
    Ok(())
}

async fn copy_one(minecraft: &Path, world: &str, to: &Path, progress: Progress<'_>) -> Result<()> {
    let from = minecraft.join(WORLDS).join(world);
    // Minecraft makes a new session.lock whenever it opens a world.
    copy_game(&from, to, &["session.lock"], progress).await
}
