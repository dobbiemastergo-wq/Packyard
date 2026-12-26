//! The worlds that the seed map can show.

use serde::Serialize;

use super::{
    Store,
    backups::WORLDS,
    culprit::is_searching,
    world_details::seed,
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
                let found = SeedWorld {
                    pack_id: pack.id.clone(),
                    pack_name: pack.name.clone(),
                    name: name_of(&level, &world),
                    folder: world,
                    minecraft: pack.minecraft.clone(),
                    seed: seed.to_string(),
                    large: data.is_some_and(large),
                    player: data.and_then(player),
                };
                all.push((played, found));
            }
        }
        all.sort_by_key(|(played, _)| std::cmp::Reverse(*played));
        Ok(all.into_iter().map(|(_, world)| world).collect())
    }
}

fn large(data: &Nbt) -> bool {
    let overworld = data.get("WorldGenSettings").and_then(|s| {
        s.get("dimensions")?
            .get("minecraft:overworld")?
            .get("generator")
    });
    // Before Minecraft 1.16 it had another name.
    overworld.is_some_and(|g| g.text("settings") == Some("minecraft:large_biomes"))
        || data.text("generatorName") == Some("largeBiomes")
}

fn player(data: &Nbt) -> Option<Position> {
    let player = data.get("Player")?;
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
        assert_eq!(player(&data), Some(expected));
        assert!(large(&data));
        assert!(!large(&compound(&[])));
    }
}
