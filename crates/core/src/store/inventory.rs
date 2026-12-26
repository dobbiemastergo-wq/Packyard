//! Getting only what a player carried back from a backup of a world, while the
//! rest of the world stays as it is.

use std::path::{Path, PathBuf};

use serde::Serialize;
use uuid::Uuid;

use super::{
    Store,
    backups::copy,
    world_details::words,
    worlds::{all_backups, existing},
};
use crate::{
    Error, Result,
    nbt::{self, Nbt},
};

/// What the player carries and wears. Armour has a part of its own since
/// Minecraft 1.21.5.
const CARRIED: [&str; 2] = ["Inventory", "equipment"];

/// Something that was carried, all stacks of it together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Carried {
    pub name: String,
    pub count: i64,
}

/// The player that the game uses in a world you play on your own.
pub(super) struct Player {
    /// Inside the world's folder.
    file: PathBuf,
    path: &'static [&'static str],
    data: Vec<u8>,
    pub about: Nbt,
    /// Goes up with nearly every version of Minecraft.
    version: Option<i64>,
}

impl Store {
    /// What the player carried in a backup, if that can be put in the world as it
    /// is now.
    pub fn carried_in_backup(&self, id: &str, world: &str, backup: &str) -> Result<Vec<Carried>> {
        let pack = self.folder(id)?;
        let now = Player::of(&existing(&pack, world)?)?;
        let old = Player::of(&backup_of(&pack, world, backup)?)?;
        now.takes_from(&old)?;
        Ok(old.carried())
    }

    /// The world as it was becomes a backup.
    pub fn restore_inventory(&self, id: &str, world: &str, backup: &str) -> Result<()> {
        let source = backup_of(&self.folder(id)?, world, backup)?;
        let old = Player::of(&source)?;
        let why = ("Before getting an inventory back", false);
        self.change_world(id, world, why, |from, to| {
            copy(from, to)?;
            let now = Player::of(to)?;
            now.takes_from(&old)?;
            let mut data = now.data;
            for part in CARRIED {
                let taken = nbt::raw(&old.data, &[old.path, &[part]].concat());
                let path = [now.path, &[part]].concat();
                data = nbt::put(&data, &path, taken.as_ref()).ok_or_else(unreadable)?;
            }
            nbt::write_zipped(&to.join(now.file), &data)
        })
    }
}

fn unreadable() -> Error {
    Error::msg("What the player carries couldn't be read. The world or the backup may be damaged.")
}

pub(super) fn backup_of(pack: &Path, world: &str, backup: &str) -> Result<PathBuf> {
    let mut all = all_backups(pack)?.into_iter();
    let found = all.find(|(b, w, _)| b.id == backup && w == world);
    let (.., path) = found.ok_or_else(|| Error::msg("That backup no longer exists"))?;
    Ok(path)
}

impl Player {
    pub fn of(world: &Path) -> Result<Self> {
        let file = PathBuf::from("level.dat");
        let data = nbt::unzipped(&world.join(&file)).ok_or_else(unreadable)?;
        let read = Nbt::parse(&data).ok_or_else(unreadable)?;
        let level = read.get("Data").ok_or_else(unreadable)?;
        let version = level.number("DataVersion");
        if let Some(about) = level.get("Player") {
            return Ok(Self {
                version: about.number("DataVersion").or(version),
                about: about.clone(),
                file,
                path: &["Data", "Player"],
                data,
            });
        }
        // Since Minecraft 26.1, every player has a file, and the world says whose.
        let Some(Nbt::Ints(parts)) = level.get("singleplayer_uuid") else {
            return Err(Error::msg(
                "Nobody has played this world on their own yet, so it has no inventory to change",
            ));
        };
        let bytes: Vec<u8> = parts.iter().flat_map(|n| n.to_be_bytes()).collect();
        let uuid = Uuid::from_slice(&bytes).map_err(|_| unreadable())?;
        let file = PathBuf::from(format!("players/data/{uuid}.dat"));
        let data = nbt::unzipped(&world.join(&file)).ok_or_else(unreadable)?;
        let about = Nbt::parse(&data).ok_or_else(unreadable)?;
        Ok(Self {
            version: about.number("DataVersion").or(version),
            about,
            file,
            path: &[],
            data,
        })
    }

    /// The game only converts a player as a whole, so items that another version
    /// wrote would be lost.
    fn takes_from(&self, old: &Self) -> Result<()> {
        if self.version == old.version {
            return Ok(());
        }
        Err(Error::msg(
            "This backup is from another version of Minecraft than the world is now, so only the whole world can go back to it.",
        ))
    }

    fn carried(&self) -> Vec<Carried> {
        let mut all: Vec<Carried> = Vec::new();
        let mut add = |item: &Nbt| {
            let Some(id) = item.text("id").filter(|id| *id != "minecraft:air") else {
                return;
            };
            let name = words(id);
            // The second one is from before Minecraft 1.20.5.
            let count = item.number("count").or_else(|| item.number("Count"));
            let count = count.unwrap_or(1);
            match all.iter_mut().find(|c| c.name == name) {
                Some(same) => same.count += count,
                None => all.push(Carried { name, count }),
            }
        };
        if let Some(Nbt::List(items)) = self.about.get("Inventory") {
            items.iter().for_each(&mut add);
        }
        if let Some(Nbt::Compound(worn)) = self.about.get("equipment") {
            worn.iter().for_each(|(_, item)| add(item));
        }
        all
    }
}
