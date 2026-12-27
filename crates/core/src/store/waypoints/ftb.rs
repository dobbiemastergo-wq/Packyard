//! FTB Chunks keeps them by world, under an id that FTB Teams puts in the world
//! when it is first opened.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};
use uuid::Uuid;

use super::{Waypoint, has_mod, read, write};
use crate::{Error, MapDimension, Result};

pub(super) fn is_in(game: &Path) -> bool {
    has_mod(game, |name| {
        name.starts_with("ftb-chunks") || name.starts_with("ftbchunks")
    })
}

/// The id in the world's FTB Teams file. Each version of the mod writes it its own way:
/// text, or four numbers.
fn id_in(text: &str) -> Option<Uuid> {
    let value = text.lines().find_map(|line| {
        let line = line.trim_start();
        line.strip_prefix("id:")
            .or_else(|| line.strip_prefix("\"id\":"))
    })?;
    let value = value.trim().trim_end_matches(',');
    if let Some(numbers) = value.strip_prefix("[I;") {
        let parts: Vec<i32> = numbers
            .trim_end_matches(']')
            .split(',')
            .filter_map(|part| part.trim().parse().ok())
            .collect();
        let parts: [i32; 4] = parts.try_into().ok()?;
        let whole = parts
            .iter()
            .fold(0u128, |all, &part| (all << 32) | u128::from(part as u32));
        return Some(Uuid::from_u128(whole));
    }
    Uuid::parse_str(value.trim_matches('"')).ok()
}

fn world_id(world: &Path) -> Option<Uuid> {
    ["ftbteams.snbt", "ftbteams.json5"]
        .iter()
        .find_map(|name| id_in(&fs::read_to_string(world.join("ftbteams").join(name)).ok()?))
}

fn file_of(game: &Path, id: Uuid, dimension: MapDimension) -> PathBuf {
    let dimension = match dimension {
        MapDimension::Overworld => "minecraft_overworld",
        MapDimension::Nether => "minecraft_the_nether",
        MapDimension::End => "minecraft_the_end",
    };
    game.join("local/ftbchunks/data")
        .join(id.to_string())
        .join(dimension)
        .join("waypoints.json")
}

/// The file with these places added, and how many were new.
fn add(text: &str, places: &[Waypoint]) -> Option<(String, usize)> {
    let mut file: Value = if text.trim().is_empty() {
        json!({ "waypoints": [] })
    } else {
        serde_json::from_str(text).ok()?
    };
    let list = file
        .as_object_mut()?
        .entry("waypoints")
        .or_insert_with(|| json!([]))
        .as_array_mut()?;
    let mut added = 0;
    for place in places {
        let there = list.iter().any(|known| {
            known["name"] == place.name.as_str() && known["x"] == place.x && known["z"] == place.z
        });
        if there {
            continue;
        }
        // The mod needs a height. Sea level is near enough for a marker.
        list.push(json!({
            "hidden": false,
            "name": place.name,
            "x": place.x,
            "y": 64,
            "z": place.z,
            "color": "#FFFF55",
            "type": "default",
        }));
        added += 1;
    }
    Some((serde_json::to_string_pretty(&file).ok()?, added))
}

pub(super) fn send(
    game: &Path,
    world: &Path,
    dimension: MapDimension,
    places: &[Waypoint],
) -> Result<usize> {
    let id = world_id(world).ok_or_else(|| {
        Error::msg(
            "Open this world in the game once, so FTB Chunks can set it up. Then send again.",
        )
    })?;
    let file = file_of(game, id, dimension);
    let (after, added) =
        add(&read(&file)?, places).ok_or_else(|| Error::msg("Couldn't read the waypoints"))?;
    if added > 0 {
        write(&file, after)?;
    }
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_id_however_it_is_written() {
        let id = "01234567-89ab-cdef-fedc-ba9876543210";
        let want = Uuid::parse_str(id).ok();
        assert_eq!(id_in(&format!("{{\n\tid: \"{id}\"\n}}")), want);
        assert_eq!(id_in(&format!("{{\n  \"id\": \"{id}\",\n}}")), want);
        let numbers = "{\n\tid: [I; 19088743, -1985229329, -19088744, 1985229328]\n}";
        assert_eq!(id_in(numbers), want);
        assert_eq!(id_in("{ }"), None);
    }

    #[test]
    fn adds_each_place_once_and_keeps_what_was_there() {
        let mine = r##"{"waypoints":[{"name":"Home","x":1,"y":70,"z":2}]}"##;
        let village = [Waypoint {
            name: "1. Village".into(),
            x: 5,
            z: -6,
        }];
        let (text, added) = add(mine, &village).unwrap();
        assert_eq!(added, 1);
        assert!(text.contains("Home") && text.contains("1. Village"));
        assert_eq!(add(&text, &village).unwrap().1, 0);
        assert!(add("not json", &village).is_none());
    }
}
