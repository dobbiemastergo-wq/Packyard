//! The worlds that the seed map can show.

use std::path::Path;

use serde::Serialize;
use uuid::Uuid;

use super::{
    Store,
    backups::WORLDS,
    culprit::is_searching,
    world_details::{part, seed},
    worlds::{name_of, worlds_in},
};
use crate::{Result, level, nbt::Nbt};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Position {
    pub x: i32,
    pub z: i32,
    /// `overworld`, `nether` or `end`.
    pub dimension: &'static str,
}

/// Where the player last died.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Death {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// `overworld`, `nether` or `end`.
    pub dimension: &'static str,
}

/// A world of the player's, with what the map needs to know about it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SeedWorld {
    pub pack_id: String,
    pub pack_name: String,
    pub folder: String,
    pub name: String,
    pub minecraft: String,
    pub seed: String,
    /// The world type with large biomes.
    pub large: bool,
    /// Where the player was when the world was last saved.
    pub player: Option<Position>,
    /// Kept by Minecraft since 1.19.
    pub death: Option<Death>,
}

impl Store {
    /// Every world whose seed can be read, the last played first.
    pub fn seed_worlds(&self) -> Result<Vec<SeedWorld>> {
        let mut all = Vec::new();
        for pack in self.list()?.packs {
            let folder = self.folder(&pack.id)?;
            // While looking for a broken mod, the only worlds there are for testing.
            if is_searching(&folder) {
                continue;
            }
            let saves = folder.join("files").join(WORLDS);
            // One pack that can't be read shouldn't hide the others.
            for world in worlds_in(&saves).unwrap_or_default() {
                let path = saves.join(&world);
                let file = Nbt::read(&path.join("level.dat"))
                    .or_else(|| Nbt::read(&path.join("level.dat_old")));
                let data = file.as_ref().and_then(|l| l.get("Data"));
                let Some(seed) = seed(data, &path) else {
                    continue;
                };
                let level = level::read(&path.join("level.dat")).unwrap_or_default();
                let played = data
                    .and_then(|d| d.number("LastPlayed"))
                    .unwrap_or_default();
                let about = data.and_then(|d| about_player(d, &path));
                let about = about.as_ref();
                // Since Minecraft 26.1, how the world is made has a file of its own.
                let settings = data
                    .and_then(|d| d.get("WorldGenSettings").cloned())
                    .or_else(|| part(&path, "world_gen_settings"));
                let found = SeedWorld {
                    pack_id: pack.id.clone(),
                    pack_name: pack.name.clone(),
                    name: name_of(&level, &world),
                    folder: world,
                    minecraft: pack.minecraft.clone(),
                    seed: seed.to_string(),
                    large: large(data, settings.as_ref()),
                    player: about.and_then(player),
                    death: about.and_then(death),
                };
                all.push((played, found));
            }
        }
        all.sort_by_key(|(played, _)| std::cmp::Reverse(*played));
        Ok(all.into_iter().map(|(_, world)| world).collect())
    }
}

fn large(data: Option<&Nbt>, settings: Option<&Nbt>) -> bool {
    let overworld = settings.and_then(|s| {
        s.get("dimensions")?
            .get("minecraft:overworld")?
            .get("generator")
    });
    // Before Minecraft 1.16 it had another name.
    overworld.is_some_and(|g| g.text("settings") == Some("minecraft:large_biomes"))
        || data.and_then(|d| d.text("generatorName")) == Some("largeBiomes")
}

/// What the world keeps about whoever plays it on their own.
fn about_player(data: &Nbt, world: &Path) -> Option<Nbt> {
    if let Some(player) = data.get("Player") {
        return Some(player.clone());
    }
    // Since Minecraft 26.1, every player has a file, and the world says whose.
    let Some(Nbt::Ints(parts)) = data.get("singleplayer_uuid") else {
        return None;
    };
    let bytes: Vec<u8> = parts.iter().flat_map(|n| n.to_be_bytes()).collect();
    let uuid = Uuid::from_slice(&bytes).ok()?;
    Nbt::read(&world.join(format!("players/data/{uuid}.dat")))
}

/// A death in a mod's own dimension isn't on any of the map's three.
fn death(player: &Nbt) -> Option<Death> {
    let last = player.get("LastDeathLocation")?;
    let Nbt::Ints(at) = last.get("pos")? else {
        return None;
    };
    let [x, y, z] = at[..] else {
        return None;
    };
    let dimension = match last.text("dimension")? {
        "minecraft:overworld" => "overworld",
        "minecraft:the_nether" => "nether",
        "minecraft:the_end" => "end",
        _ => return None,
    };
    Some(Death { x, y, z, dimension })
}

fn player(player: &Nbt) -> Option<Position> {
    let Nbt::List(at) = player.get("Pos")? else {
        return None;
    };
    let [Nbt::Fraction(x), _, Nbt::Fraction(z)] = at[..] else {
        return None;
    };
    let dimension = match player.get("Dimension") {
        Some(Nbt::Text(name)) if name.ends_with("the_nether") => "nether",
        Some(Nbt::Text(name)) if name.ends_with("the_end") => "end",
        // Before Minecraft 1.16 it was a number.
        Some(Nbt::Number(-1)) => "nether",
        Some(Nbt::Number(1)) => "end",
        _ => "overworld",
    };
    Some(Position {
        x: x.floor() as i32,
        z: z.floor() as i32,
        dimension,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_player_and_the_world_type() {
        let text = |t: &str| Nbt::Text(t.into());
        let compound = |all: &[(&str, Nbt)]| {
            Nbt::Compound(all.iter().map(|(n, v)| ((*n).into(), v.clone())).collect())
        };
        let at = Nbt::List(vec![
            Nbt::Fraction(-0.5),
            Nbt::Fraction(70.0),
            Nbt::Fraction(12.9),
        ]);
        let generator = compound(&[("settings", text("minecraft:large_biomes"))]);
        let overworld = compound(&[("generator", generator)]);
        let dimensions = compound(&[("minecraft:overworld", overworld)]);
        let data = compound(&[
            (
                "Player",
                compound(&[("Pos", at), ("Dimension", text("minecraft:the_nether"))]),
            ),
            ("WorldGenSettings", compound(&[("dimensions", dimensions)])),
        ]);
        let expected = Position {
            x: -1,
            z: 12,
            dimension: "nether",
        };
        assert_eq!(player(data.get("Player").unwrap()), Some(expected));
        let settings = data.get("WorldGenSettings");
        assert!(large(None, settings));
        assert!(!large(Some(&compound(&[])), None));
    }

    #[test]
    fn finds_where_the_player_died() {
        let died = |dimension: &str| {
            let last = Nbt::Compound(vec![
                ("pos".into(), Nbt::Ints(vec![-12, -59, 340])),
                ("dimension".into(), Nbt::Text(dimension.into())),
            ]);
            death(&Nbt::Compound(vec![("LastDeathLocation".into(), last)]))
        };
        let expected = Death {
            x: -12,
            y: -59,
            z: 340,
            dimension: "end",
        };
        assert_eq!(died("minecraft:the_end"), Some(expected));
        assert_eq!(died("twilightforest:twilight_forest"), None);
        assert_eq!(death(&Nbt::Compound(Vec::new())), None);
    }
}
