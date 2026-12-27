//! JourneyMap 6 keeps them in the world, by player. Version 5 has a file for each
//! one in the game folder.

use std::{fs, path::Path};

use serde_json::{Value, json};
use uuid::Uuid;

use super::{Waypoint, write};
use crate::{
    Error, MapDimension, Result,
    nbt::{self, Nbt, Raw},
};

/// Yellow, as the game writes it.
const RGB: (u8, u8, u8) = (255, 255, 85);
const COLOUR: i32 = -171;
/// The mod needs a height. Sea level is near enough for a marker.
const HEIGHT: i32 = 64;

/// The name of the mod's file, in lower case, if the pack has it.
pub(super) fn file_in(game: &Path) -> Option<String> {
    fs::read_dir(game.join("mods"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|file| file.file_name().to_string_lossy().to_lowercase())
        .find(|name| name.starts_with("journeymap") && name.ends_with(".jar"))
}

/// Whether it's version 5, going by a name like `journeymap-1.20.1-5.10.3-fabric.jar`.
fn is_old(mod_file: &str) -> bool {
    mod_file
        .split(['-', '+'])
        .any(|part| part.starts_with("5."))
}

pub(super) fn send(
    game: &Path,
    mod_file: &str,
    world: &Path,
    name: &str,
    dimension: MapDimension,
    places: &[Waypoint],
) -> Result<usize> {
    let dimension = match dimension {
        MapDimension::Overworld => "minecraft:overworld",
        MapDimension::Nether => "minecraft:the_nether",
        MapDimension::End => "minecraft:the_end",
    };
    if is_old(mod_file) {
        let folder = game.join("journeymap/data/sp").join(name).join("waypoints");
        send_files(&folder, dimension, places)
    } else {
        send_to_world(world, dimension, places)
    }
}

/// The mod writes the Nether's places as where they'd be in the Overworld.
fn scale(dimension: &str) -> i32 {
    if dimension == "minecraft:the_nether" {
        8
    } else {
        1
    }
}

fn send_files(folder: &Path, dimension: &str, places: &[Waypoint]) -> Result<usize> {
    let known: Vec<Value> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|file| serde_json::from_slice(&fs::read(file.path()).ok()?).ok())
        .collect();
    let mut added = 0;
    for place in places {
        let (x, z) = (place.x * scale(dimension), place.z * scale(dimension));
        let there = known.iter().any(|w| {
            w["name"] == place.name.as_str()
                && w["x"] == x
                && w["z"] == z
                && w["dimensions"][0] == dimension
        });
        if there {
            continue;
        }
        let words: Vec<&str> = place
            .name
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect();
        let id = format!("{}_{x}-{HEIGHT}-{z}", words.join("-"));
        let file = folder.join(format!("{id}.json"));
        if file.exists() {
            continue;
        }
        let waypoint = json!({
            "id": id,
            "name": place.name,
            "icon": "journeymap:ui/img/waypoint-icon.png",
            "colorizedIcon": format!("fake:color-{COLOUR}-waypoint-icon.png"),
            "x": x,
            "y": HEIGHT,
            "z": z,
            "r": RGB.0,
            "g": RGB.1,
            "b": RGB.2,
            "enable": true,
            "type": "Normal",
            "origin": "journeymap",
            "dimensions": [dimension],
            "persistent": true,
            "showDeviation": false,
            "iconColor": -1,
            "customIconColor": false,
        });
        write(
            &file,
            serde_json::to_string_pretty(&waypoint).unwrap_or_default(),
        )?;
        added += 1;
    }
    Ok(added)
}

/// Whoever plays the world on their own.
fn player_of(level: &Nbt) -> Option<Uuid> {
    let data = level.get("Data")?;
    // Since Minecraft 26.1 the world only says who it is.
    let id = data
        .get("singleplayer_uuid")
        .or_else(|| data.get("Player")?.get("UUID"))?;
    let Nbt::Ints(parts) = id else {
        return None;
    };
    let bytes: Vec<u8> = parts.iter().flat_map(|n| n.to_be_bytes()).collect();
    Uuid::from_slice(&bytes).ok()
}

fn marker(guid: &str, dimension: &str, place: &Waypoint) -> Raw {
    Raw::compound(&[
        (
            "settings",
            Raw::compound(&[
                ("showDeviation", Raw::yes_or_no(false)),
                ("enable", Raw::yes_or_no(true)),
                ("persistent", Raw::yes_or_no(true)),
            ]),
        ),
        ("color", Raw::int(COLOUR)),
        (
            "pos",
            Raw::compound(&[
                ("x", Raw::int(place.x)),
                ("y", Raw::int(HEIGHT)),
                ("z", Raw::int(place.z)),
                ("dimension", Raw::text(dimension)),
            ]),
        ),
        ("origin", Raw::text("journeymap")),
        ("groupId", Raw::text("journeymap_default")),
        (
            "icon",
            Raw::compound(&[
                ("color", Raw::int(COLOUR)),
                ("textureWidth", Raw::int(16)),
                ("textureHeight", Raw::int(16)),
                ("rotation", Raw::int(0)),
                ("opacity", Raw::float(1.0)),
                (
                    "resourceLocation",
                    Raw::text("journeymap:textures/waypoint/icon/waypoint-icon.png"),
                ),
            ]),
        ),
        ("name", Raw::text(&place.name)),
        ("guid", Raw::text(guid)),
        ("modId", Raw::text("journeymap")),
        ("dimensions", Raw::text_list(&[dimension])),
    ])
}

/// The mod's file with these places added for a player, and how many were new.
fn add(
    mut data: Vec<u8>,
    player: &str,
    dimension: &str,
    places: &[Waypoint],
) -> Option<(Vec<u8>, usize)> {
    let tree = Nbt::parse(&data)?;
    let by_player = tree.get("data")?.get("waypoints_by_player");
    let theirs = by_player.and_then(|all| all.get(player));
    if by_player.is_none() {
        data = nbt::put(
            &data,
            &["data", "waypoints_by_player"],
            Some(&Raw::compound(&[])),
        )?;
    }
    if theirs.is_none() {
        let path = ["data", "waypoints_by_player", player];
        data = nbt::put(&data, &path, Some(&Raw::compound(&[])))?;
    }
    let known: Vec<&Nbt> = match theirs {
        Some(Nbt::Compound(all)) => all.iter().map(|(_, w)| w).collect(),
        _ => Vec::new(),
    };
    let mut added = 0;
    for place in places {
        let there = known.iter().any(|w| {
            let at = w.get("pos");
            w.text("name") == Some(&place.name)
                && at.and_then(|p| p.number("x")) == Some(place.x.into())
                && at.and_then(|p| p.number("z")) == Some(place.z.into())
                && at.and_then(|p| p.text("dimension")) == Some(dimension)
        });
        if there {
            continue;
        }
        let guid = Uuid::new_v4().to_string();
        let path = ["data", "waypoints_by_player", player, &guid];
        data = nbt::put(&data, &path, Some(&marker(&guid, dimension, place)))?;
        added += 1;
    }
    Some((data, added))
}

fn send_to_world(world: &Path, dimension: &str, places: &[Waypoint]) -> Result<usize> {
    let unreadable = || Error::msg("Couldn't read the waypoints");
    let level = Nbt::read(&world.join("level.dat")).ok_or_else(unreadable)?;
    let player = player_of(&level).ok_or_else(|| {
        Error::msg(
            "Open this world in the game once, so JourneyMap knows who plays it. Then send again.",
        )
    })?;
    let file = world.join("data/journeymap/player_waypoints.dat");
    let before = if file.is_file() {
        // Never written over if it can't be read.
        nbt::unzipped(&file).ok_or_else(unreadable)?
    } else {
        let version = level.get("Data").and_then(|d| d.number("DataVersion"));
        Raw::file(&[
            (
                "data",
                Raw::compound(&[
                    ("waypoints_by_player", Raw::compound(&[])),
                    ("groups_by_player", Raw::compound(&[])),
                    ("pending_by_player", Raw::compound(&[])),
                ]),
            ),
            (
                "DataVersion",
                Raw::int(version.and_then(|v| v.try_into().ok()).unwrap_or(0)),
            ),
        ])
    };
    let (after, added) =
        add(before, &player.to_string(), dimension, places).ok_or_else(unreadable)?;
    if added > 0 {
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        nbt::write_zipped(&file, &after)?;
    }
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn village() -> Waypoint {
        Waypoint {
            name: "1. Village".into(),
            x: 16,
            z: -24,
        }
    }

    #[test]
    fn tells_the_old_version_by_its_name() {
        assert!(is_old("journeymap-1.20.1-5.10.3-fabric.jar"));
        assert!(!is_old("journeymap-fabric-1.21.1-6.0.11.jar"));
        assert!(!is_old("journeymap-1.20.1-6.0.9+fabric.jar"));
    }

    #[test]
    fn old_version_gets_a_file_for_each_place_once() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let nether = "minecraft:the_nether";
        assert_eq!(send_files(folder, nether, &[village()]).unwrap(), 1);
        assert_eq!(send_files(folder, nether, &[village()]).unwrap(), 0);
        let file = fs::read_to_string(folder.join("1-Village_128-64--192.json")).unwrap();
        assert!(file.contains("\"x\": 128"));
    }

    #[test]
    fn new_version_adds_to_the_worlds_file_once() {
        let empty = Raw::file(&[("data", Raw::compound(&[]))]);
        let (first, added) = add(empty, "me", "minecraft:overworld", &[village()]).unwrap();
        assert_eq!(added, 1);
        let (again, added) = add(first.clone(), "me", "minecraft:overworld", &[village()]).unwrap();
        assert_eq!((again, added), (first.clone(), 0));
        let tree = Nbt::parse(&first).unwrap();
        let mine = tree
            .get("data")
            .and_then(|d| d.get("waypoints_by_player")?.get("me"));
        let Some(Nbt::Compound(mine)) = mine else {
            panic!("no places");
        };
        assert_eq!(mine[0].1.text("name"), Some("1. Village"));
    }
}
