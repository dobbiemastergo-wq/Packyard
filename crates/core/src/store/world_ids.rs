//! Which backups are of which world. A new world can get the folder name of one that
//! was deleted, so the name doesn't say it. That is why a world gets a small file with
//! an id of its own, which goes along into its backups and comes back with them.

use std::{fs, path::Path};

use uuid::Uuid;

use super::{
    backups::WORLDS,
    settings::write,
    world_details::seed,
    worlds::{all_backups, worlds_in},
};
use crate::{Result, nbt::Nbt};

/// In the folder of the world. Minecraft leaves files alone that it doesn't know.
pub(super) const ID: &str = "packyard-world.id";

pub(super) fn id_of(world: &Path) -> Option<String> {
    let text = fs::read_to_string(world.join(ID)).ok()?;
    let id = text.trim();
    (!id.is_empty()).then(|| id.to_owned())
}

/// Gives a world in the pack an id if it has none yet. Not being able to is no reason
/// to stop, because without one none of its backups are cleaned up.
pub(super) fn give_id(pack: &Path, world: &str) {
    let path = pack.join("files").join(WORLDS).join(world);
    if id_of(&path).is_none() {
        let _ = name_it(pack, world, &path);
    }
}

pub(super) fn give_ids(pack: &Path) {
    let saves = pack.join("files").join(WORLDS);
    for world in worlds_in(&saves).unwrap_or_default() {
        give_id(pack, &world);
    }
}

/// For a copy, which is a world of its own from then on.
pub(super) fn forget_id(world: &Path) -> Result<()> {
    if world.join(ID).exists() {
        fs::remove_file(world.join(ID))?;
    }
    Ok(())
}

fn name_it(pack: &Path, world: &str, path: &Path) -> Result<()> {
    let id = Uuid::new_v4().to_string();
    // Backups from before worlds had an id.
    let start = Start::of(path);
    for (_, name, backup) in all_backups(pack)? {
        if name == world && id_of(&backup).is_none() && start.could_come_from(&Start::of(&backup)) {
            write(&backup.join(ID), id.as_bytes())?;
        }
    }
    write(&path.join(ID), id.as_bytes())
}

/// What tells worlds without an id apart.
struct Start {
    seed: Option<i64>,
    /// For how many ticks the world was played.
    age: Option<i64>,
}

impl Start {
    fn of(world: &Path) -> Self {
        let level = ["level.dat", "level.dat_old"];
        let level = level.iter().find_map(|file| Nbt::read(&world.join(file)));
        let data = level.as_ref().and_then(|top| top.get("Data"));
        Self {
            seed: seed(data, world),
            age: data.and_then(|d| d.number("Time")),
        }
    }

    /// When in doubt it isn't, because then the backup stays.
    fn could_come_from(&self, backup: &Self) -> bool {
        let is_older = matches!((self.age, backup.age), (Some(now), Some(then)) if then > now);
        self.seed.is_some() && self.seed == backup.seed && !is_older
    }
}
