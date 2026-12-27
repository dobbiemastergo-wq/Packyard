//! Puts places of the seed map in the waypoint files of the pack's map mods:
//! Xaero's Minimap, JourneyMap and FTB Chunks.

mod ftb;
mod journeymap;

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::Deserialize;

use super::{Store, worlds::existing};
use crate::{Error, MapDimension, Result};

/// A place to mark.
#[derive(Debug, Clone, Deserialize)]
pub struct Waypoint {
    pub name: String,
    pub x: i32,
    pub z: i32,
}

const HEADER: &str = "#\n#waypoint:name:initials:x:y:z:color:disabled:type:set:rotate_on_tp:tp_yaw:visibility_type:destination\n#\n";

/// The letters on the marker: a route stop's number ("2. Village"), else the first letter.
fn initial_of(name: &str) -> String {
    match name.split_once(". ") {
        Some((number, _)) if number.parse::<u32>().is_ok() => number.into(),
        _ => name
            .chars()
            .next()
            .unwrap_or('X')
            .to_uppercase()
            .to_string(),
    }
}

/// Whether the pack has a mod, by the name of its file.
fn has_mod(game: &Path, is_it: impl Fn(&str) -> bool) -> bool {
    let mods = fs::read_dir(game.join("mods")).into_iter().flatten();
    mods.flatten().any(|file| {
        let name = file.file_name().to_string_lossy().to_lowercase();
        name.ends_with(".jar") && is_it(&name)
    })
}

fn has_minimap(game: &Path) -> bool {
    has_mod(game, |name| {
        name.contains("xaero") && name.contains("minimap")
    })
}

/// A waypoint file's text, empty if there is none yet. One that can't be read is
/// never written over.
fn read(file: &Path) -> Result<String> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(Error::msg(format!("Couldn't read the waypoints: {e}"))),
    }
}

fn write(file: &Path, data: impl AsRef<[u8]>) -> Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(file, data)?;
    Ok(())
}

/// The mod's name for a world's folder.
fn folder_of(world: &str) -> String {
    world
        .replace('_', "%us%")
        .replace('/', "%fs%")
        .replace('\\', "%bs%")
        .replace('[', "%lb%")
        .replace(']', "%rb%")
}

/// The file to add to. Older versions of the mod keep them somewhere else.
fn file_of(game: &Path, world: &str, dimension: MapDimension) -> PathBuf {
    let old = game.join("XaeroWaypoints");
    let new = game.join("xaero").join("minimap");
    let root = if !new.is_dir() && old.is_dir() {
        old
    } else {
        new
    };
    let dimension = match dimension {
        MapDimension::Overworld => "dim%0",
        MapDimension::Nether => "dim%-1",
        MapDimension::End => "dim%1",
    };
    let folder = root.join(folder_of(world)).join(dimension);
    // What the mod reads in a world of one's own. With a mod that tells worlds apart,
    // it has a file for each, named after what that mod says.
    let usual = folder.join("waypoints.txt");
    if usual.is_file() {
        return usual;
    }
    let mut named: Vec<PathBuf> = fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|file| file.path())
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            name.starts_with("mw") && !name.starts_with("mw$default") && name.ends_with(".txt")
        })
        .collect();
    named.sort();
    named.into_iter().next().unwrap_or(usual)
}

/// The file with these places added, and how many were new.
fn add(mut text: String, places: &[Waypoint]) -> (String, usize) {
    if text.is_empty() {
        text = HEADER.into();
    } else if !text.ends_with('\n') {
        text.push('\n');
    }
    let mut added = 0;
    for place in places {
        // A colon would end the name.
        let name = place.name.replace([':', '\n', '\r'], " ");
        let there = text.lines().any(|line| {
            let parts: Vec<&str> = line.split(':').collect();
            parts.len() > 5
                && parts[1] == name
                && parts[3] == place.x.to_string()
                && parts[5] == place.z.to_string()
        });
        if there {
            continue;
        }
        let initial = initial_of(&name);
        // `~` is a height that isn't known, and 14 is yellow.
        text.push_str(&format!(
            "waypoint:{name}:{initial}:{}:~:{}:14:false:0:gui.xaero_default:false:0:0:false\n",
            place.x, place.z
        ));
        added += 1;
    }
    (text, added)
}

/// Adds them to Xaero's Minimap.
fn send_to_minimap(
    game: &Path,
    world: &str,
    dimension: MapDimension,
    places: &[Waypoint],
) -> Result<usize> {
    let file = file_of(game, world, dimension);
    let (after, added) = add(read(&file)?, places);
    if added > 0 {
        write(&file, after)?;
    }
    Ok(added)
}

impl Store {
    /// Adds places to the pack's map mods for a world. Returns how many weren't there yet.
    pub fn send_waypoints(
        &self,
        id: &str,
        world: &str,
        dimension: MapDimension,
        places: &[Waypoint],
    ) -> Result<usize> {
        let pack = self.folder(id)?;
        let folder = existing(&pack, world)?;
        let game = pack.join("files");
        let mut sent = Vec::new();
        if has_minimap(&game) {
            let added = send_to_minimap(&game, world, dimension, places);
            sent.push(("Xaero's Minimap", added));
        }
        if let Some(mod_file) = journeymap::file_in(&game) {
            let added = journeymap::send(&game, &mod_file, &folder, world, dimension, places);
            sent.push(("JourneyMap", added));
        }
        if ftb::is_in(&game) {
            sent.push(("FTB Chunks", ftb::send(&game, &folder, dimension, places)));
        }
        if sent.is_empty() {
            return Err(Error::msg(
                "Add Xaero's Minimap, JourneyMap or FTB Chunks to this pack first",
            ));
        }
        together(sent)
    }
}

/// What the player hears after sending to each of the pack's map mods.
fn together(sent: Vec<(&str, Result<usize>)>) -> Result<usize> {
    let mut have = Vec::new();
    // With more than one mod, a place new to any of them counts.
    let mut most = 0;
    let mut problem = None;
    for (name, added) in sent {
        match added {
            Ok(added) => {
                have.push(name);
                most = added.max(most);
            }
            Err(error) => problem = problem.or(Some(error)),
        }
    }
    match problem {
        None => Ok(most),
        Some(error) if have.is_empty() => Err(error),
        // Otherwise it looks as if nothing was sent anywhere.
        Some(error) => Err(Error::msg(format!(
            "{} {} them now. {error}",
            have.join(" and "),
            if have.len() == 1 { "has" } else { "have" },
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str, x: i32) -> Waypoint {
        Waypoint {
            name: name.into(),
            x,
            z: -20,
        }
    }

    #[test]
    fn says_which_mods_got_them_when_another_could_not() {
        let not_yet = || Err(Error::msg("Open the world first."));
        let said = |sent| together(sent).unwrap_err().to_string();
        assert_eq!(
            said(vec![("JourneyMap", not_yet())]),
            "Open the world first."
        );
        let one = vec![("Xaero's Minimap", Ok(1)), ("JourneyMap", not_yet())];
        assert_eq!(
            said(one),
            "Xaero's Minimap has them now. Open the world first."
        );
        assert_eq!(together(vec![("a", Ok(0)), ("b", Ok(2))]).unwrap(), 2);
    }

    #[test]
    fn a_route_stop_shows_its_number() {
        assert_eq!(initial_of("2. Village"), "2");
        assert_eq!(initial_of("12. Village"), "12");
        assert_eq!(initial_of("Village"), "V");
        assert_eq!(initial_of("St. Ives"), "S");
    }

    #[test]
    fn adds_each_place_once_and_keeps_what_was_there() {
        let mine = "waypoint:Home:H:1:64:2:4:false:0:gui.xaero_default:false:0:0:false";
        let (text, added) = add(mine.into(), &[place("Village", 100), place("A: b", 5)]);
        assert_eq!(added, 2);
        assert!(text.starts_with(mine));
        assert!(text.contains("waypoint:Village:V:100:~:-20:14:"));
        assert!(text.contains("waypoint:A  b:A:5:~:-20:14:"));
        let (again, added) = add(text.clone(), &[place("Village", 100)]);
        assert_eq!((again, added), (text, 0));
        assert!(add(String::new(), &[]).0.starts_with("#\n#waypoint"));
    }

    #[test]
    fn finds_the_file_of_old_and_new_versions() {
        let game = tempfile::tempdir().unwrap();
        let game = game.path();
        assert!(!has_minimap(game));
        fs::create_dir_all(game.join("mods")).unwrap();
        fs::write(game.join("mods/Xaeros_Minimap_25.jar"), "").unwrap();
        assert!(has_minimap(game));

        let nether = MapDimension::Nether;
        let new = file_of(game, "My_World", nether);
        assert!(new.ends_with("xaero/minimap/My%us%World/dim%-1/waypoints.txt"));
        let folder = game.join("XaeroWaypoints/w/dim%0");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("mw1,2,3_1.txt"), "").unwrap();
        let apart = file_of(game, "w", MapDimension::Overworld);
        assert!(apart.ends_with("XaeroWaypoints/w/dim%0/mw1,2,3_1.txt"));
        fs::write(folder.join("waypoints.txt"), "").unwrap();
        let own = file_of(game, "w", MapDimension::Overworld);
        assert!(own.ends_with("XaeroWaypoints/w/dim%0/waypoints.txt"));
    }
}
