//! Where the game puts its ores, for the best height to mine at. The numbers come
//! out of the game's own world generation files: a table of the versions that were
//! out when this was made, and for newer ones the game that the player has.

use std::{collections::BTreeMap, fs::File, io::Read, path::Path};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use zip::ZipArchive;

use crate::{Error, Result};

/// Far more than any of these files.
const MAX_BYTES: u64 = 1024 * 1024;

/// The places that differ in their ores, and the biome that stands for each.
const PLACES: [(&str, &str, bool); 6] = [
    ("normal", "plains", false),
    ("mountains", "windswept_hills", false),
    ("badlands", "badlands", false),
    ("dripstone", "dripstone_caves", false),
    ("nether", "nether_wastes", true),
    ("deltas", "basalt_deltas", true),
];

/// How much of an ore the game tries to place, spread over some heights: the
/// chance of a height rises evenly, stays level over `plateau`, and falls again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spread {
    pub min: i32,
    pub max: i32,
    pub plateau: i32,
    /// Veins in a chunk, times their size.
    pub amount: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub key: String,
    /// The lowest block of the world.
    pub bottom: i32,
    /// The highest block that lava fills, in caves and seas.
    pub lava: i32,
    /// By names such as `diamond`.
    pub ores: BTreeMap<String, Vec<Spread>>,
}

/// Versions that place their ores alike.
#[derive(Debug, Serialize, Deserialize)]
struct Known {
    versions: Vec<String>,
    places: Vec<Place>,
}

fn table() -> Vec<Known> {
    serde_json::from_str(include_str!("ore_heights.json")).unwrap_or_default()
}

/// The releases that there are numbers for, newest first. `folder` is `.minecraft`.
pub fn ore_versions(folder: Option<&Path>) -> Vec<String> {
    let mut all: Vec<String> = table().into_iter().flat_map(|k| k.versions).collect();
    let newest = all.iter().filter_map(|v| numbers(v)).max();
    let installed = folder.and_then(|f| std::fs::read_dir(f.join("versions")).ok());
    for entry in installed.into_iter().flatten().flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let newer = numbers(&name).is_some_and(|n| Some(n) > newest);
        if newer && entry.path().join(format!("{name}.jar")).is_file() {
            all.push(name);
        }
    }
    all.sort_by_key(|v| std::cmp::Reverse(numbers(v)));
    all
}

fn numbers(version: &str) -> Option<Vec<u32>> {
    version.split('.').map(|n| n.parse().ok()).collect()
}

/// Where the ores are in this release.
pub fn ore_places(folder: Option<&Path>, version: &str) -> Result<Vec<Place>> {
    if let Some(known) = table()
        .into_iter()
        .find(|k| k.versions.iter().any(|v| v == version))
    {
        return Ok(known.places);
    }
    let unknown = || {
        Error::msg(format!(
            "Packyard doesn't know the ores of Minecraft {version}. Play it once, then try again."
        ))
    };
    // Only a plain version number, so that it can't point elsewhere.
    numbers(version).ok_or_else(unknown)?;
    let jar = folder
        .ok_or_else(unknown)?
        .join("versions")
        .join(version)
        .join(format!("{version}.jar"));
    let mut zip = ZipArchive::new(File::open(jar).map_err(|_| unknown())?)?;
    places(|path| {
        let entry = zip
            .by_name(&format!("data/minecraft/worldgen/{path}"))
            .ok()?;
        let mut data = Vec::new();
        entry.take(MAX_BYTES).read_to_end(&mut data).ok()?;
        Some(data)
    })
    .ok_or_else(unknown)
}

/// The places, from the files of the game's `worldgen` folder. Nothing if they
/// aren't as expected.
fn places(mut read: impl FnMut(&str) -> Option<Vec<u8>>) -> Option<Vec<Place>> {
    let mut json = |path: String| serde_json::from_slice::<Value>(&read(&path)?).ok();
    let mut found = Vec::new();
    for (key, biome, nether) in PLACES {
        let noise = if nether { "nether" } else { "overworld" };
        let noise = json(format!("noise_settings/{noise}.json"))?;
        let bottom = i32::try_from(noise["noise"]["min_y"].as_i64()?).ok()?;
        let height = i32::try_from(noise["noise"]["height"].as_i64()?).ok()?;
        // The Nether has a sea of lava. In the overworld the game itself fills caves
        // with it below ten blocks above the bottom, which no file says.
        let lava = if nether {
            i32::try_from(noise["sea_level"].as_i64()?).ok()? - 1
        } else {
            bottom + 9
        };
        let biome = json(format!("biome/{biome}.json"))?;
        let mut ores: BTreeMap<String, Vec<Spread>> = BTreeMap::new();
        for placed in biome["features"].as_array()?.iter().flat_map(listed) {
            let placed = match placed.as_str() {
                Some(name) => json(format!("placed_feature/{}.json", plain(name)))?,
                None => placed.clone(),
            };
            let feature = match placed["feature"].as_str() {
                Some(name) => {
                    let name = plain(name);
                    // Newer games call the folder `feature`.
                    json(format!("configured_feature/{name}.json"))
                        .or_else(|| json(format!("feature/{name}.json")))?
                }
                None => placed["feature"].clone(),
            };
            let kind = plain(feature["type"].as_str().unwrap_or_default());
            if kind != "ore" && kind != "scattered_ore" {
                continue;
            }
            // Older games keep the settings one level down.
            let config = feature.get("config").unwrap_or(&feature);
            let Some(ore) = config["targets"].as_array()?.iter().find_map(ore_name) else {
                continue;
            };
            let size = config["size"].as_f64()?;
            let spread = spread(&placed["placement"], bottom, height, size)?;
            ores.entry(ore).or_default().push(spread);
        }
        found.push(Place {
            key: key.to_owned(),
            bottom,
            lava,
            ores,
        });
    }
    Some(found)
}

/// One step of a biome's features: a list, or a single one.
fn listed(step: &Value) -> Vec<&Value> {
    step.as_array()
        .map_or_else(|| vec![step], |all| all.iter().collect())
}

fn plain(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

/// Which ore a vein is made of, if it is one that people mine for.
fn ore_name(target: &Value) -> Option<String> {
    let state = &target["state"];
    let block = plain(state.as_str().or(state["Name"].as_str())?);
    let name = match block {
        "ancient_debris" | "nether_gold_ore" | "nether_quartz_ore" => {
            block.trim_end_matches("_ore")
        }
        _ => block.strip_suffix("_ore")?.trim_start_matches("deepslate_"),
    };
    Some(name.to_owned())
}

/// A number, or the middle of a range of them.
fn mean(count: &Value) -> Option<f64> {
    if let Some(n) = count.as_f64() {
        return Some(n);
    }
    let range = count.get("value").unwrap_or(count);
    Some((range["min_inclusive"].as_f64()? + range["max_inclusive"].as_f64()?) / 2.0)
}

fn spread(placement: &Value, bottom: i32, height: i32, size: f64) -> Option<Spread> {
    let mut amount = size;
    let mut heights = None;
    for step in placement.as_array()? {
        match plain(step["type"].as_str()?) {
            "count" => amount *= mean(&step["count"])?,
            "rarity_filter" => amount /= step["chance"].as_f64()?,
            "height_range" => heights = Some(&step["height"]),
            _ => {}
        }
    }
    let heights = heights?;
    let heights = heights.get("value").unwrap_or(heights);
    let anchor = |at: &Value| {
        let number = |key: &str| at[key].as_i64().and_then(|n| i32::try_from(n).ok());
        number("absolute")
            .or_else(|| number("above_bottom").map(|n| bottom + n))
            .or_else(|| number("below_top").map(|n| bottom + height - 1 - n))
    };
    let min = anchor(&heights["min_inclusive"])?;
    let max = anchor(&heights["max_inclusive"])?;
    let plateau = match plain(heights["type"].as_str()?) {
        "uniform" => max - min,
        "trapezoid" => i32::try_from(heights["plateau"].as_i64().unwrap_or(0)).ok()?,
        _ => return None,
    };
    Some(Spread {
        min,
        max,
        plateau,
        amount,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(configured: &str, config: &str) -> Vec<Place> {
        let noise = r#"{"sea_level":32,"noise":{"min_y":-64,"height":384}}"#;
        let biome = r#"{"features":[[],["minecraft:some_ore","minecraft:trees"]]}"#;
        let placed = r#"{"feature":"minecraft:some_ore","placement":[
            {"type":"minecraft:rarity_filter","chance":2},
            {"type":"minecraft:count","count":{"type":"minecraft:uniform","min_inclusive":2,"max_inclusive":6}},
            {"type":"minecraft:height_range","height":{"type":"minecraft:trapezoid",
             "min_inclusive":{"above_bottom":-80},"max_inclusive":{"above_bottom":80}}}]}"#;
        let tree = r#"{"feature":{"type":"minecraft:tree","config":{}},"placement":[]}"#;
        places(|path| {
            let text = match path {
                p if p.starts_with("noise_settings/") => noise,
                p if p.starts_with("biome/") => biome,
                "placed_feature/some_ore.json" => placed,
                "placed_feature/trees.json" => tree,
                p if p == format!("{configured}/some_ore.json") => config,
                _ => return None,
            };
            Some(text.as_bytes().to_vec())
        })
        .unwrap()
    }

    #[test]
    fn reads_ores_as_older_and_newer_games_write_them() {
        let older = game(
            "configured_feature",
            r#"{"type":"minecraft:ore","config":{"size":8,"targets":[{"state":{"Name":"minecraft:deepslate_diamond_ore"}}]}}"#,
        );
        let newer = game(
            "feature",
            r#"{"type":"minecraft:ore","size":8,"targets":[{"state":"minecraft:diamond_ore"}]}"#,
        );
        assert_eq!(older, newer);
        let diamond = Spread {
            min: -144,
            max: 16,
            plateau: 0,
            amount: 16.0,
        };
        assert_eq!(older[0].ores["diamond"], [diamond]);
        assert_eq!(older[0].lava, -55);
        assert_eq!(older[4].lava, 31);
    }

    #[test]
    fn says_so_for_a_version_it_does_not_know() {
        let folder = tempfile::tempdir().unwrap();
        assert!(ore_places(Some(folder.path()), "99.1").is_err());
        assert!(ore_places(Some(folder.path()), "../x").is_err());
        assert!(ore_places(None, "99.1").is_err());
    }

    #[test]
    fn has_numbers_for_the_versions_in_the_table() {
        for version in ore_versions(None) {
            let places = ore_places(None, &version).unwrap();
            assert_eq!(places.len(), PLACES.len(), "{version}");
            assert!(places[0].ores.contains_key("diamond"), "{version}");
            assert!(places[1].ores.contains_key("emerald"), "{version}");
            assert!(places[4].ores.contains_key("ancient_debris"), "{version}");
        }
    }

    /// Makes the table: set `ORE_GAMES` to a folder with, for each version, its
    /// `worldgen` folder under the version's name.
    #[test]
    #[ignore = "needs the game's files"]
    fn make_the_table() {
        let games = std::env::var("ORE_GAMES").unwrap();
        let mut versions: Vec<String> = std::fs::read_dir(&games)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        versions.sort_by_key(|v| std::cmp::Reverse(numbers(v)));
        let mut known: Vec<Known> = Vec::new();
        for version in versions {
            let folder = Path::new(&games).join(&version);
            let Some(places) = places(|path| std::fs::read(folder.join(path)).ok()) else {
                panic!("can't read {version}");
            };
            match known.iter_mut().find(|k| k.places == places) {
                Some(same) => same.versions.push(version),
                None => known.push(Known {
                    versions: vec![version],
                    places,
                }),
            }
        }
        println!("TABLE {}", serde_json::to_string(&known).unwrap());
    }
}
