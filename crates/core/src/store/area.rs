//! Getting one area of a world back from a backup, such as after a creeper, while
//! the rest of the world stays as it is.
//!
//! An area is whole chunks, with everything that the game keeps about them: the
//! blocks, what is in chests, the animals and the places that villagers know.

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::{
    Store,
    backups::copy,
    inventory::{Player, backup_of},
    land::{Part, SIDE, Spot, entries, own_file, region_files, region_of},
    settings::read_bytes,
    world_details::words,
    worlds::existing,
};
use crate::{Error, Result, nbt::Nbt};

const OVERWORLD: &str = "minecraft:overworld";
const NETHER: &str = "minecraft:the_nether";
const END: &str = "minecraft:the_end";
/// How many chunks an area can go on beside the one in the middle.
const REACHES: [i32; 4] = [1, 3, 7, 15];
/// In blocks. No world goes on further than this.
const FARTHEST: i32 = 30_000_000;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Area {
    /// Such as `minecraft:overworld`.
    pub dimension: String,
    /// The middle, in blocks.
    pub x: i32,
    pub z: i32,
    /// How many chunks it goes on to every side of the one in the middle.
    pub reach: i32,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct AreaDimension {
    pub id: String,
    pub name: String,
}

/// Where the player is now, in blocks.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Standing {
    pub dimension: String,
    pub x: i32,
    pub z: i32,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct AreaChoices {
    /// Those that are in the backup.
    pub dimensions: Vec<AreaDimension>,
    pub standing: Option<Standing>,
}

impl Area {
    fn check(&self) -> Result<()> {
        let far = |at: i32| !(-FARTHEST..=FARTHEST).contains(&at);
        if !REACHES.contains(&self.reach) || far(self.x) || far(self.z) {
            return Err(Error::msg("That place is outside the world"));
        }
        Ok(())
    }

    fn has(&self, (x, z): Spot) -> bool {
        let near = |a: i32, middle: i32| (a - (middle >> 4)).abs() <= self.reach;
        near(x, self.x) && near(z, self.z)
    }

    /// Which region files it is in.
    fn regions(&self) -> BTreeSet<Spot> {
        let along = |middle: i32| {
            let chunk = middle >> 4;
            (chunk - self.reach).div_euclid(SIDE)..=(chunk + self.reach).div_euclid(SIDE)
        };
        let rows = along(self.x).map(|x| along(self.z).map(move |z| (x, z)));
        rows.flatten().collect()
    }
}

impl Store {
    /// What the player can choose from to get an area back.
    pub fn area_choices(&self, id: &str, world: &str, backup: &str) -> Result<AreaChoices> {
        let pack = self.folder(id)?;
        let now = existing(&pack, world)?;
        let mut ids: Vec<_> = dimensions(&backup_of(&pack, world, backup)?)
            .into_keys()
            .collect();
        let usual = [OVERWORLD, NETHER, END];
        ids.sort_by_key(|id| usual.iter().position(|u| u == id).unwrap_or(usual.len()));
        let dimensions = ids.into_iter().map(|id| AreaDimension {
            name: words(&id),
            id,
        });
        Ok(AreaChoices {
            dimensions: dimensions.collect(),
            // Only saves typing, so it doesn't matter why it isn't known.
            standing: Player::of(&now).ok().and_then(|p| standing(&p.about)),
        })
    }

    /// Makes an area what it was in a backup. The world as it was becomes a backup.
    /// Returns whether all of the area was in there. What wasn't stays as it is.
    pub fn restore_area(&self, id: &str, world: &str, backup: &str, area: &Area) -> Result<bool> {
        area.check()?;
        let source = backup_of(&self.folder(id)?, world, backup)?;
        let mut found = 0;
        let why = ("Before getting an area back", false);
        self.change_world(id, world, why, |from, to| {
            copy(from, to)?;
            found = bring_back(&source, to, area)?;
            Ok(())
        })?;
        let side = 2 * area.reach + 1;
        Ok(i32::try_from(found) == Ok(side * side))
    }
}

fn standing(player: &Nbt) -> Option<Standing> {
    let Some(Nbt::List(pos)) = player.get("Pos") else {
        return None;
    };
    let [Nbt::Fraction(x), _, Nbt::Fraction(z)] = pos[..] else {
        return None;
    };
    let dimension = match player.text("Dimension") {
        Some(id) => id.to_owned(),
        // Before Minecraft 1.16 these were numbers.
        None => match player.number("Dimension")? {
            -1 => NETHER.into(),
            1 => END.into(),
            _ => OVERWORLD.into(),
        },
    };
    Some(Standing {
        dimension,
        x: x.floor() as i32,
        z: z.floor() as i32,
    })
}

/// Every dimension that has land, with its folder inside the world.
pub(super) fn dimensions(world: &Path) -> BTreeMap<String, PathBuf> {
    let files = region_files(world).into_iter();
    files
        .filter(|file| file.part == Part::Land)
        .filter_map(|file| {
            let inside = file.dimension.strip_prefix(world).ok()?.to_owned();
            Some((name_of(&inside)?, inside))
        })
        .collect()
}

/// The game's own name for the dimension in this folder. Newer versions of Minecraft
/// keep the usual three in other folders, and a backup can be from before that.
fn name_of(inside: &Path) -> Option<String> {
    let parts: Option<Vec<_>> = inside.iter().map(|part| part.to_str()).collect();
    match parts?[..] {
        [] => Some(OVERWORLD.into()),
        ["DIM-1"] => Some(NETHER.into()),
        ["DIM1"] => Some(END.into()),
        ["dimensions", from, ref rest @ ..] if !rest.is_empty() => {
            Some(format!("{from}:{}", rest.join("/")))
        }
        // From a mod for an old Minecraft, or something else that isn't a dimension.
        [folder] if folder.starts_with("DIM") => Some(folder.into()),
        _ => None,
    }
}

/// Returns how many chunks it brought back.
fn bring_back(source: &Path, world: &Path, area: &Area) -> Result<usize> {
    let nothing = || {
        Error::msg(
            "This backup has nothing of that area. Nobody had been there yet, or that part of the backup is damaged.",
        )
    };
    let inside = dimensions(source).remove(&area.dimension);
    let inside = inside.ok_or_else(nothing)?;
    let old = source.join(&inside);
    let now = dimensions(world).remove(&area.dimension);
    let now = world.join(now.unwrap_or(inside));

    let mut all = 0;
    for region in area.regions() {
        // The land decides. What else is known about a chunk belongs to it.
        let land = old.join("region").join(file_name(region));
        let data = region_at(&land)?;
        let found: HashSet<Spot> = entries(&data)
            .iter()
            .filter(|e| area.has(e.spot(region)) && e.is_sound(&data, &land, region))
            .map(|e| e.spot(region))
            .collect();
        if found.is_empty() {
            continue;
        }
        for part in ["region", "entities", "poi"] {
            swap_chunks(&old.join(part), &now.join(part), region, &found)?;
        }
        all += found.len();
    }
    if all == 0 { Err(nothing()) } else { Ok(all) }
}

/// A region file. Empty if it isn't there.
fn region_at(file: &Path) -> Result<Vec<u8>> {
    Ok(read_bytes(file)?.unwrap_or_default())
}

fn file_name((x, z): Spot) -> String {
    format!("r.{x}.{z}.mca")
}

/// Takes these chunks out of a region file, and puts those from the backup there.
fn swap_chunks(old: &Path, now: &Path, region: Spot, chunks: &HashSet<Spot>) -> Result<()> {
    let name = file_name(region);
    let (from, target) = (old.join(&name), now.join(&name));
    let (theirs, ours) = (region_at(&from)?, region_at(&target)?);
    for spot in chunks {
        // Chunks that are too large for the region file have one of their own.
        let own = now.join(own_file(*spot));
        if own.exists() {
            fs::remove_file(own)?;
        }
    }
    let stay = entries(&ours).into_iter();
    let stay = stay.filter(|e| !chunks.contains(&e.spot(region)));
    let mut all: Vec<_> = stay.filter_map(|e| e.whole(&ours)).collect();
    fs::create_dir_all(now)?;
    for entry in entries(&theirs) {
        let spot = entry.spot(region);
        if !chunks.contains(&spot) || !entry.is_sound(&theirs, &from, region) {
            continue;
        }
        all.extend(entry.whole(&theirs));
        if entry.has_own_file(&theirs) {
            fs::copy(old.join(own_file(spot)), now.join(own_file(spot)))?;
        }
    }
    if !all.is_empty() {
        fs::write(target, region_of(all))?;
    } else if target.exists() {
        fs::remove_file(target)?;
    }
    Ok(())
}
