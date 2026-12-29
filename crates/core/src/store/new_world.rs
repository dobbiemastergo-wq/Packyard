//! A new world with a chosen seed. Only what says so is written; Minecraft makes the
//! rest, and picks the spawn point, when the world is first opened.

use std::{fs, path::Path};

use super::{Store, backups::WORLDS, culprit::is_searching, worlds::free_name};
use crate::{Error, Result, join::can_open, nbt, paths::file_name_for, versions};

/// The world is written as this version of the game would, and newer ones bring it up
/// to date themselves. Older ones would not understand it.
const WRITTEN_FOR: (&str, i32) = ("1.18.2", 2975);
/// Minecraft 26.1 and newer keep worlds another way, and ask two questions before
/// opening one written for an older version. So their worlds are written for the last
/// of these that is not newer than the pack. 26.2 changed the files once more.
const SPLIT_FOR: [(&str, i32); 2] = [("26.2", 4903), ("26.1", 4786)];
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

fn dimensions(seed: i64, large: bool) -> Vec<u8> {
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
    group(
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
    )
}

/// The files of a new world, by where they go in its folder. `split` is for Minecraft
/// 26.1 and newer, and says which version to write them for.
fn files(
    name: &str,
    seed: i64,
    large: bool,
    creative: bool,
    split: Option<(&str, i32)>,
) -> Vec<(&'static str, Vec<u8>)> {
    let version = split.unwrap_or(WRITTEN_FOR).1;
    let mut data = vec![
        int("DataVersion", version),
        int("version", FORMAT),
        text("LevelName", name),
        int("GameType", i32::from(creative)),
        byte("allowCommands", creative),
        // The game then looks for a good place to start.
        byte("initialized", false),
    ];
    if let Some((release, _)) = split {
        // Without this, 26.1 and newer take the world for one from before them.
        data.push(group(
            "Version",
            &[
                int("Id", version),
                text("Name", release),
                text("Series", "main"),
                byte("Snapshot", false),
            ],
        ));
        // What Packyard looks for when it changes the difficulty of a world kept this way.
        data.push(group(
            "difficulty_settings",
            &[
                text("difficulty", "normal"),
                byte("hardcore", false),
                byte("locked", false),
            ],
        ));
    }
    let generation = |structures: &str| {
        [
            long("seed", seed),
            byte(structures, true),
            byte("bonus_chest", false),
            dimensions(seed, large),
        ]
    };
    if split.is_none() {
        data.push(group("WorldGenSettings", &generation("generate_features")));
        return vec![("level.dat", group("", &[group("Data", &data)]))];
    }
    let settings = group("data", &generation("generate_structures"));
    vec![
        (
            "data/minecraft/world_gen_settings.dat",
            group("", &[settings, int("DataVersion", version)]),
        ),
        ("level.dat", group("", &[group("Data", &data)])),
    ]
}

fn split_for(minecraft: &str) -> Option<(&'static str, i32)> {
    SPLIT_FOR
        .into_iter()
        .find(|(release, _)| !versions::is_newer(release, minecraft))
}

fn write(world: &Path, files: Vec<(&str, Vec<u8>)>) -> Result<()> {
    for (path, data) in files {
        let file = world.join(path);
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        nbt::write_zipped(&file, &data)?;
    }
    Ok(())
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

        let folder = self.free(id)?;
        if is_searching(&folder) {
            // The worlds that are there now go away after the search.
            return Err(Error::msg(
                "First finish or stop finding the broken mod. Your worlds are set aside for that.",
            ));
        }
        let saves = folder.join("files").join(WORLDS);
        fs::create_dir_all(&saves)?;
        let folder = file_name_for(&name);
        let folder = if can_open(&folder) { &folder } else { "World" };
        let folder = free_name(&saves, folder);
        let world = saves.join(&folder);
        fs::create_dir(&world)?;
        // The world says the pack's own version, which is what the world list shows.
        let split = split_for(&pack.minecraft).map(|(_, id)| (pack.minecraft.as_str(), id));
        if let Err(error) = write(&world, files(&name, seed, large, creative, split)) {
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
    fn writes_each_version_as_it_keeps_worlds() {
        assert_eq!(split_for("1.21.11"), None);
        assert_eq!(split_for("26.1.2"), Some(("26.1", 4786)));
        assert_eq!(split_for("26.4.1"), Some(("26.2", 4903)));
    }

    #[test]
    fn writes_a_world_that_says_its_seed() {
        for split in [None, split_for("26.1")] {
            let mut files = files("Cherry", -42, true, false, split);
            let level = Nbt::parse(&files.pop().unwrap().1).unwrap();
            let data = level.get("Data").unwrap();
            assert_eq!(data.text("LevelName"), Some("Cherry"));
            let id = data.get("Version").and_then(|v| v.number("Id"));
            assert_eq!(id, split.map(|(_, id)| i64::from(id)));
            let settings = match files.pop() {
                Some((_, file)) => Nbt::parse(&file).unwrap().get("data").cloned(),
                None => data.get("WorldGenSettings").cloned(),
            };
            let settings = settings.unwrap();
            assert_eq!(settings.number("seed"), Some(-42));
            let overworld = settings.get("dimensions").unwrap();
            let overworld = overworld.get("minecraft:overworld").unwrap();
            let generator = overworld.get("generator").unwrap();
            assert_eq!(generator.text("settings"), Some("minecraft:large_biomes"));
        }
    }
}
