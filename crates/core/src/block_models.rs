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

use crate::{Api, Error, Result};

/// Far more than any of these files.
const MAX_BYTES: u64 = 1024 * 1024;
/// Models build on each other, a few deep.
const MAX_PARENTS: usize = 16;
const ASSETS: &str = "assets/minecraft";

impl Api {
    /// The folder to read the game's pictures and models from. That is the launcher's,
    /// but someone who has never played has no game there. Then Packyard keeps its
    /// own copy of the newest release in `own`, straight from Mojang.
    pub async fn game_folder(&self, launcher: &Path, own: &Path) -> Result<PathBuf> {
        if newest_jar(&launcher.join("versions")).is_some() {
            return Ok(launcher.to_owned());
        }
        if newest_jar(&own.join("versions")).is_none() {
            let versions = self.minecraft_snapshots_too().await?;
            let release = versions
                .iter()
                .find(|v| v.split('.').all(|n| n.parse::<u32>().is_ok()))
                .ok_or_else(|| Error::msg("Mojang lists no Minecraft release"))?;
            let jar = own.join("versions").join(release);
            self.minecraft_jar(release, &jar.join(format!("{release}.jar")))
                .await?;
        }
        Ok(own.to_owned())
    }
}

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

/// The models of these blocks from the newest release that there is in `folder`. Blocks that it doesn't know are left out, all of them without a game.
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

/// A picture with rows of letters.
#[derive(Debug, Serialize)]
pub struct FontPage {
    /// PNG.
    pub picture: Vec<u8>,
    /// The letters of each row. An empty place holds the character 0.
    pub chars: Vec<String>,
    /// How high a row is drawn, and how far its letters reach above the line.
    pub height: i64,
    pub ascent: i64,
}

/// The letters of the game's own font, for showing text the way the game does.
/// Nothing without a game.
pub fn game_font(folder: &Path) -> Result<Vec<FontPage>> {
    let mut found = Vec::new();
    let Some(jar) = newest_jar(&folder.join("versions")) else {
        return Ok(found);
    };
    let mut zip = ZipArchive::new(File::open(jar)?)?;
    // Newer games keep the list of pictures in a file of its own.
    let list = ["font/include/default.json", "font/default.json"]
        .iter()
        .find_map(|name| read(&mut zip, &format!("{ASSETS}/{name}")))
        .and_then(|data| serde_json::from_slice::<Value>(&data).ok())
        .unwrap_or_default();
    for provider in list["providers"].as_array().into_iter().flatten() {
        let (Some("bitmap"), Some(file)) = (provider["type"].as_str(), provider["file"].as_str())
        else {
            continue;
        };
        let Some(picture) = read(&mut zip, &format!("{ASSETS}/textures/{}", plain(file))) else {
            continue;
        };
        let rows = provider["chars"].as_array().into_iter().flatten();
        found.push(FontPage {
            picture,
            chars: rows
                .filter_map(|row| row.as_str().map(str::to_owned))
                .collect(),
            height: provider["height"].as_i64().unwrap_or(8),
            ascent: provider["ascent"].as_i64().unwrap_or(7),
        });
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
pub(crate) fn newest_jar(versions: &Path) -> Option<PathBuf> {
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
    fn reads_the_letters_of_the_game() {
        let folder = tempfile::tempdir().unwrap();
        assert!(game_font(folder.path()).unwrap().is_empty());
        let version = folder.path().join("versions/1.21.1");
        std::fs::create_dir_all(&version).unwrap();
        let mut zip = ZipWriter::new(File::create(version.join("1.21.1.jar")).unwrap());
        let list = r#"{"providers":[{"type":"space"},
            {"type":"bitmap","file":"minecraft:font/ascii.png","ascent":7,"chars":["AB"]}]}"#;
        for (name, data) in [
            ("font/include/default.json", list),
            ("textures/font/ascii.png", "a picture"),
        ] {
            zip.start_file(format!("{ASSETS}/{name}"), SimpleFileOptions::default())
                .unwrap();
            zip.write_all(data.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        let pages = game_font(folder.path()).unwrap();
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].picture, b"a picture");
        assert_eq!((pages[0].height, pages[0].ascent), (8, 7));
        assert_eq!(pages[0].chars, ["AB"]);
    }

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

    #[tokio::test]
    async fn fetches_the_game_for_someone_who_never_played() {
        use sha1::{Digest, Sha1};
        use wiremock::{Mock, MockServer, ResponseTemplate, matchers::path};

        let server = MockServer::start().await;
        let at = |to: &str| format!("{}{to}", server.uri());
        let manifest = serde_json::json!({ "versions": [
            { "id": "26w01a", "type": "snapshot", "url": at("/snapshot.json") },
            { "id": "1.21.4", "type": "release", "url": at("/1.21.4.json") },
        ] });
        let client = serde_json::json!({
            "url": at("/client.jar"), "sha1": hex::encode(Sha1::digest(b"the game")),
        });
        for (to, reply) in [
            (
                "/manifest.json",
                ResponseTemplate::new(200).set_body_json(manifest),
            ),
            (
                "/1.21.4.json",
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({ "downloads": { "client": client } })),
            ),
            (
                "/client.jar",
                ResponseTemplate::new(200).set_body_bytes(b"the game"),
            ),
        ] {
            Mock::given(path(to))
                .respond_with(reply)
                .expect(if to == "/manifest.json" { 1..=2 } else { 1..=1 })
                .mount(&server)
                .await;
        }
        let api = Api::new(crate::Endpoints {
            minecraft: at("/manifest.json"),
            allow_http: true,
            ..Default::default()
        })
        .unwrap();
        let folder = tempfile::tempdir().unwrap();
        let (launcher, own) = (folder.path().join("launcher"), folder.path().join("own"));

        assert_eq!(api.game_folder(&launcher, &own).await.unwrap(), own);
        assert!(own.join("versions/1.21.4/1.21.4.jar").is_file());
        // The second time it is there already.
        assert_eq!(api.game_folder(&launcher, &own).await.unwrap(), own);

        // Once the player has played, the launcher's game is used.
        let played = launcher.join("versions/1.20.1");
        std::fs::create_dir_all(&played).unwrap();
        std::fs::write(played.join("1.20.1.jar"), "").unwrap();
        assert_eq!(api.game_folder(&launcher, &own).await.unwrap(), launcher);
    }
}
