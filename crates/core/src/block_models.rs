//! The shapes and pictures of blocks, read from the game that the player has
//! installed. None of it comes with the app.

use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use serde::Serialize;
use serde_json::Value;
use zip::ZipArchive;

use crate::Result;

/// Far more than any of these files.
const MAX_BYTES: u64 = 1024 * 1024;
/// Models build on each other, a few deep.
const MAX_PARENTS: usize = 16;
const ASSETS: &str = "assets/minecraft";

/// What the game says about some blocks. Names are without `minecraft:`.
#[derive(Debug, Default, Serialize)]
pub struct BlockModels {
    /// Which models each block uses, for each of its states.
    pub states: HashMap<String, Value>,
    /// Those models and the ones they build on, by names such as `block/stairs`.
    pub models: HashMap<String, Value>,
    /// The pictures of those, as PNG.
    pub textures: HashMap<String, Vec<u8>>,
}

/// The models of these blocks from the newest release that the launcher has in
/// `folder`. Blocks that it doesn't know are left out, all of them without a game.
pub fn block_models(folder: &Path, blocks: &[String]) -> Result<BlockModels> {
    let mut found = BlockModels::default();
    let Some(jar) = newest_jar(&folder.join("versions")) else {
        return Ok(found);
    };
    let mut zip = ZipArchive::new(File::open(jar)?)?;
    let mut wanted = Vec::new();
    // Liquids have no model, only a picture.
    let mut pictures = vec![
        "block/water_still".to_owned(),
        "block/lava_still".to_owned(),
    ];
    for block in blocks {
        // Chests and beds have no model either, but one picture for all sides.
        match block.as_str() {
            "chest" => pictures.push("entity/chest/normal".to_owned()),
            "trapped_chest" => pictures.push("entity/chest/trapped".to_owned()),
            "ender_chest" => pictures.push("entity/chest/ender".to_owned()),
            _ => {}
        }
        if let Some(colour) = block.strip_suffix("_bed") {
            pictures.push(format!("entity/bed/{colour}"));
        }
        let path = format!("{ASSETS}/blockstates/{block}.json");
        if let Some(state) = read(&mut zip, &path).and_then(|d| serde_json::from_slice(&d).ok()) {
            named(&state, &mut wanted);
            found.states.insert(block.clone(), state);
        }
    }
    for _ in 0..MAX_PARENTS {
        for name in std::mem::take(&mut wanted) {
            if found.models.contains_key(&name) {
                continue;
            }
            let path = format!("{ASSETS}/models/{name}.json");
            let Some(model) =
                read(&mut zip, &path).and_then(|d| serde_json::from_slice::<Value>(&d).ok())
            else {
                continue;
            };
            if let Some(parent) = model["parent"].as_str() {
                wanted.push(plain(parent));
            }
            if let Some(all) = model["textures"].as_object() {
                // Newer games can say more about a picture than its name.
                let names = all
                    .values()
                    .filter_map(|t| t.as_str().or(t["sprite"].as_str()));
                pictures.extend(names.filter(|n| !n.starts_with('#')).map(plain));
            }
            found.models.insert(name, model);
        }
    }
    for name in pictures {
        if !found.textures.contains_key(&name)
            && let Some(data) = read(&mut zip, &format!("{ASSETS}/textures/{name}.png"))
        {
            found.textures.insert(name, data);
        }
    }
    Ok(found)
}

/// These pictures, by names such as `item/bone`, from the same game. Those that it doesn't
/// have are left out, all of them without a game.
pub fn game_textures(folder: &Path, names: &[String]) -> Result<HashMap<String, Vec<u8>>> {
    let mut found = HashMap::new();
    let Some(jar) = newest_jar(&folder.join("versions")) else {
        return Ok(found);
    };
    let mut zip = ZipArchive::new(File::open(jar)?)?;
    for name in names {
        if let Some(data) = read(&mut zip, &format!("{ASSETS}/textures/{name}.png")) {
            found.insert(name.clone(), data);
        }
    }
    Ok(found)
}

fn plain(name: &str) -> String {
    name.strip_prefix("minecraft:").unwrap_or(name).to_owned()
}

/// Every `model` anywhere in a block's states.
fn named(value: &Value, into: &mut Vec<String>) {
    match value {
        Value::Object(all) => {
            for (key, value) in all {
                match value.as_str() {
                    Some(name) if key == "model" => into.push(plain(name)),
                    _ => named(value, into),
                }
            }
        }
        Value::Array(all) => all.iter().for_each(|value| named(value, into)),
        _ => {}
    }
}

fn read(zip: &mut ZipArchive<File>, path: &str) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    let entry = zip.by_name(path).ok()?;
    entry.take(MAX_BYTES).read_to_end(&mut data).ok()?;
    Some(data)
}

/// Only releases: what mod loaders add has no blocks of its own.
fn newest_jar(versions: &Path) -> Option<PathBuf> {
    std::fs::read_dir(versions)
        .ok()?
        .flatten()
        .filter_map(|folder| {
            let name = folder.file_name().into_string().ok()?;
            let parts: Vec<u32> = name
                .split('.')
                .map(|n| n.parse().ok())
                .collect::<Option<_>>()?;
            let jar = folder.path().join(format!("{name}.jar"));
            jar.is_file().then_some((parts, jar))
        })
        .max()
        .map(|(_, jar)| jar)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use zip::{ZipWriter, write::SimpleFileOptions};

    use super::*;

    #[test]
    fn follows_a_block_to_its_pictures() {
        let folder = tempfile::tempdir().unwrap();
        let asked = ["stone", "nothing"].map(str::to_owned);
        assert!(
            block_models(folder.path(), &asked)
                .unwrap()
                .states
                .is_empty()
        );
        let jar = |version: &str, files: &[(&str, &str)]| {
            let at = folder.path().join("versions").join(version);
            std::fs::create_dir_all(&at).unwrap();
            let file = File::create(at.join(format!("{version}.jar"))).unwrap();
            let mut zip = ZipWriter::new(file);
            for (name, text) in files {
                zip.start_file(format!("{ASSETS}/{name}"), SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(text.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
        };
        jar("1.9", &[]);
        jar(
            "1.21.1",
            &[
                (
                    "blockstates/stone.json",
                    r#"{"variants":{"":[{"model":"minecraft:block/stone"}]}}"#,
                ),
                (
                    "models/block/stone.json",
                    r##"{"parent":"block/cube","textures":{"all":"minecraft:block/stone","up":"#all"}}"##,
                ),
                ("models/block/cube.json", "{}"),
                ("textures/block/stone.png", "a picture"),
            ],
        );
        jar("fabric-loader-9-1.22", &[]);
        let found = block_models(folder.path(), &asked).unwrap();
        assert_eq!(found.states.len(), 1);
        assert_eq!(found.models.len(), 2);
        assert_eq!(found.textures["block/stone"], b"a picture");
        let named = ["block/stone", "item/nothing"].map(str::to_owned);
        let pictures = game_textures(folder.path(), &named).unwrap();
        assert_eq!(pictures.len(), 1);
        assert_eq!(pictures["block/stone"], b"a picture");
    }
}
