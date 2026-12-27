//! A new world with a chosen seed. Only `level.dat` is written; Minecraft makes the
//! rest, and picks the spawn point, when the world is first opened.

use std::fs;

use super::{Store, backups::WORLDS, worlds::free_name};
use crate::{Error, Result, join::can_open, nbt, paths::file_name_for, versions};

/// The file is written as this version of the game would, and newer ones bring it up
/// to date themselves. Older ones would not understand it.
const WRITTEN_FOR: (&str, i32) = ("1.18.2", 2975);
/// The version of the world format, unchanged since Minecraft 1.3.
const FORMAT: i32 = 19133;

fn named(kind: u8, name: &str, value: Vec<u8>) -> Vec<u8> {
    let mut all = vec![kind];
    all.extend((name.len() as u16).to_be_bytes());
    all.extend(name.as_bytes());
    all.extend(value);
    all
}

fn byte(name: &str, value: bool) -> Vec<u8> {
    named(1, name, vec![u8::from(value)])
}

fn int(name: &str, value: i32) -> Vec<u8> {
    named(3, name, value.to_be_bytes().into())
}

fn long(name: &str, value: i64) -> Vec<u8> {
    named(4, name, value.to_be_bytes().into())
}

fn text(name: &str, value: &str) -> Vec<u8> {
    let mut all = (value.len() as u16).to_be_bytes().to_vec();
    all.extend(value.as_bytes());
    named(8, name, all)
}

fn group(name: &str, inside: &[Vec<u8>]) -> Vec<u8> {
    let mut all = inside.concat();
    all.push(0);
    named(10, name, all)
}

fn dimension(name: &str, settings: &str, biomes: &[Vec<u8>], seed: i64) -> Vec<u8> {
    let mut source = biomes.to_vec();
    source.push(long("seed", seed));
    group(
        name,
        &[
            text("type", name),
            group(
                "generator",
                &[
                    text("type", "minecraft:noise"),
                    text("settings", settings),
                    long("seed", seed),
                    group("biome_source", &source),
                ],
            ),
        ],
    )
}

fn level(name: &str, seed: i64, large: bool, creative: bool) -> Vec<u8> {
    let multi = |preset: &str| {
        [
            text("type", "minecraft:multi_noise"),
            text("preset", preset),
        ]
    };
    let overworld = if large {
        "minecraft:large_biomes"
    } else {
        "minecraft:overworld"
    };
    let dimensions = group(
        "dimensions",
        &[
            dimension(
                "minecraft:overworld",
                overworld,
                &multi("minecraft:overworld"),
                seed,
            ),
            dimension(
                "minecraft:the_nether",
                "minecraft:nether",
                &multi("minecraft:nether"),
                seed,
            ),
            dimension(
                "minecraft:the_end",
                "minecraft:end",
                &[text("type", "minecraft:the_end")],
                seed,
            ),
        ],
    );
    let data = group(
        "Data",
        &[
            int("DataVersion", WRITTEN_FOR.1),
            int("version", FORMAT),
            text("LevelName", name),
            int("GameType", i32::from(creative)),
            byte("allowCommands", creative),
            // The game then looks for a good place to start.
            byte("initialized", false),
            group(
                "WorldGenSettings",
                &[
                    long("seed", seed),
                    byte("generate_features", true),
                    byte("bonus_chest", false),
                    dimensions,
                ],
            ),
        ],
    );
    group("", &[data])
}

impl Store {
    /// Adds a world with this seed to a pack, and returns the name of its folder.
    pub fn create_world(
        &self,
        id: &str,
        name: &str,
        seed: &str,
        large: bool,
        creative: bool,
    ) -> Result<String> {
        let pack = self.list()?.packs.into_iter().find(|p| p.id == id);
        let pack = pack.ok_or_else(|| Error::msg("That pack no longer exists"))?;
        if versions::is_newer(WRITTEN_FOR.0, &pack.minecraft) {
            return Err(Error::msg(
                "Packyard can only make worlds for Minecraft 1.18.2 and newer",
            ));
        }
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::msg("Give the world a name"));
        }
        let name: String = name.chars().take(100).collect();
        let seed: i64 = seed.parse().map_err(|_| Error::msg("That isn't a seed"))?;

        let saves = self.folder(id)?.join("files").join(WORLDS);
        fs::create_dir_all(&saves)?;
        let folder = file_name_for(&name);
        let folder = if can_open(&folder) { &folder } else { "World" };
        let folder = free_name(&saves, folder);
        let world = saves.join(&folder);
        fs::create_dir(&world)?;
        let data = level(&name, seed, large, creative);
        if let Err(error) = nbt::write_zipped(&world.join("level.dat"), &data) {
            let _ = fs::remove_dir_all(&world);
            return Err(error);
        }
        Ok(folder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nbt::Nbt;

    #[test]
    fn writes_a_level_that_says_its_seed() {
        let read = Nbt::parse(&level("Cherry", -42, true, false)).unwrap();
        let data = read.get("Data").unwrap();
        assert_eq!(data.text("LevelName"), Some("Cherry"));
        let settings = data.get("WorldGenSettings").unwrap();
        assert_eq!(settings.number("seed"), Some(-42));
        let overworld = settings.get("dimensions").unwrap();
        let overworld = overworld.get("minecraft:overworld").unwrap();
        let generator = overworld.get("generator").unwrap();
        assert_eq!(generator.text("settings"), Some("minecraft:large_biomes"));
    }
}
