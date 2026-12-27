//! Starts a real Minecraft with Fabric and a mod from a pack, visits the three
//! dimensions, measures its speed, closes it and draws the world map of what it saved.
//!
//! It downloads Minecraft without its sounds (about 150 MB) and opens a game
//! window, without an account: `PACKYARD_GAME` is a version or `newest`, and
//! `PACKYARD_JAVA` a Java that is new enough for it.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};

use serde_json::Value;
use tokio::sync::Semaphore;

use super::*;
use crate::MapDimension;

/// What the game is called in the sentence it says when it has been everywhere.
const TOURED: &str = "packyard-toured";

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the internet and a screen"]
async fn live_real_game() {
    let wanted = std::env::var("PACKYARD_GAME").unwrap_or_else(|_| "newest".into());
    let java = std::env::var("PACKYARD_JAVA").unwrap_or_else(|_| "java".into());
    let dir = TempDir::new().unwrap();
    let store = Store::open(dir.path().join("packs")).unwrap();
    let api = Api::new(Endpoints::default()).unwrap();
    let web = reqwest::Client::new();

    let manifest = json_at(
        &web,
        "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json",
    )
    .await;
    let minecraft = match wanted.as_str() {
        "newest" => manifest["latest"]["release"].as_str().unwrap().to_owned(),
        _ => wanted,
    };
    println!("Minecraft {minecraft}");
    let pack = store
        .create(&api, "Real", &minecraft, Loader::Fabric, None)
        .await
        .unwrap();
    let sodium = api.project_page("sodium").await.unwrap().id;
    store
        .add(&api, &pack.id, Kind::Mod, &sodium, false, &quiet)
        .await
        .unwrap();

    let files = dir.path().join("packs").join(&pack.id).join("files");
    let data_version = prepare(&web, &manifest, &minecraft, dir.path()).await;
    make_world(&files, &minecraft, data_version.number);
    fs::write(
        files.join("options.txt"),
        "fullscreen:false\nexclusiveFullscreen:false\nonboardAccessibility:false\npauseOnLostFocus:false\ntutorialStep:none\n\
         enableVsync:false\nmaxFps:260\ninactivityFpsLimit:minimized\nrenderDistance:6\nsimulationDistance:5\n",
    )
    .unwrap();

    let log = dir.path().join("game.log");
    let out = fs::File::create(&log).unwrap();
    let mut game = std::process::Command::new(&java)
        .args(&data_version.arguments)
        .arg("--gameDir")
        .arg(&files)
        .args(["--quickPlaySingleplayer", "Tour"])
        .current_dir(&files)
        .stdin(Stdio::null())
        .stdout(out.try_clone().unwrap())
        .stderr(out)
        .spawn()
        .unwrap();
    let tail = || {
        let text = String::from_utf8_lossy(&fs::read(&log).unwrap()).into_owned();
        let lines: Vec<&str> = text.lines().collect();
        lines[lines.len().saturating_sub(60)..].join("\n")
    };

    // The game must not stay open when a check fails.
    let checked = async {
        let give_up = tokio::time::Instant::now() + Duration::from_secs(600);
        while !String::from_utf8_lossy(&fs::read(&log).unwrap()).contains(TOURED) {
            if game.try_wait().unwrap().is_some() {
                return Err("The game closed by itself".into());
            }
            if tokio::time::Instant::now() > give_up {
                return Err("The game didn't get through the world".into());
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        let run = store
            .measure_speed(&pack.id)
            .await
            .map_err(|e| e.to_string())?;
        println!(
            "{} FPS, {} at the slowest, {:?}",
            run.fps, run.low, run.mods
        );
        if run.fps == 0 || !run.mods.iter().any(|m| m.title == "Sodium" && m.draws > 0) {
            return Err(format!("Sodium draws the world, but: {run:?}"));
        }
        match crate::game::stop(&pack.id).await {
            Ok(true) => Ok(()),
            Ok(false) => Err("Minecraft didn't close".to_owned()),
            Err(error) => Err(error.to_string()),
        }
    }
    .await;
    if checked.is_err() {
        let _ = game.kill();
    }
    game.wait().unwrap();
    if let Err(why) = checked {
        panic!("{why}\n{}", tail());
    }

    // Where the game was left: the seed, and the player back in the overworld.
    let worlds = store.seed_worlds().unwrap();
    assert_eq!(worlds[0].seed, "4815162342");
    let player = worlds[0].player.as_ref().unwrap();
    assert_eq!((player.x, player.z, player.dimension), (0, 0, "overworld"));

    for (dimension, ground) in [
        (
            MapDimension::Overworld,
            ["grass_block", "water", "sand", "stone"].as_slice(),
        ),
        (
            MapDimension::Nether,
            &[
                "netherrack",
                "lava",
                "soul_sand",
                "basalt",
                "crimson_nylium",
                "warped_nylium",
            ],
        ),
        (MapDimension::End, &["end_stone", "obsidian"]),
    ] {
        let explored = store.explored_chunks(&pack.id, "Tour", dimension).unwrap();
        let mut seen = HashSet::new();
        let mut filled = 0;
        for (x, z) in [(-1, -1), (-1, 0), (0, -1), (0, 0)] {
            let tile = store
                .world_tile(&pack.id, "Tour", dimension, 1, x, z)
                .unwrap();
            filled += tile.blocks.iter().filter(|&&b| b != 0).count();
            seen.extend(tile.palette.into_iter().filter(|name| !name.is_empty()));
        }
        println!(
            "{dimension:?}: {} chunks, {filled} cells, {seen:?}",
            explored.len()
        );
        assert!(!explored.is_empty(), "{dimension:?} has no chunks");
        // The End's island doesn't fill the square around it.
        assert!(filled > 5_000, "{dimension:?} is nearly empty: {filled}");
        assert!(
            ground.iter().any(|block| seen.contains(*block)),
            "{dimension:?} shows {seen:?}"
        );
    }
}

struct Installed {
    /// Everything that comes before what says where to play.
    arguments: Vec<String>,
    /// The number that the game gives the format of its saves.
    number: i32,
}

async fn json_at(web: &reqwest::Client, url: &str) -> Value {
    let response = web.get(url).send().await.unwrap();
    response.error_for_status().unwrap().json().await.unwrap()
}

/// Downloads what is missing, several at a time.
async fn fetch_all(web: &reqwest::Client, all: Vec<(String, PathBuf)>) {
    let free = Arc::new(Semaphore::new(16));
    let mut running = tokio::task::JoinSet::new();
    for (url, path) in all {
        if path.is_file() {
            continue;
        }
        let (web, free) = (web.clone(), free.clone());
        running.spawn(async move {
            let _turn = free.acquire_owned().await.unwrap();
            let response = web.get(&url).send().await.unwrap();
            let body = response.error_for_status().unwrap().bytes().await.unwrap();
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, body).unwrap();
        });
    }
    while let Some(done) = running.join_next().await {
        done.unwrap();
    }
}

/// Whether a library of Minecraft is for this system.
fn for_this_system(library: &Value) -> bool {
    let here = if cfg!(windows) { "windows" } else { "linux" };
    let Some(rules) = library["rules"].as_array() else {
        return true;
    };
    rules
        .iter()
        .fold(false, |allowed, rule| match rule["os"]["name"].as_str() {
            Some(name) if name != here => allowed,
            _ => rule["action"] == "allow",
        })
}

/// `group:name:version` or with `:classifier`, as a path in a Maven repository.
fn maven_path(name: &str) -> String {
    let parts: Vec<&str> = name.split(':').collect();
    let group = parts[0].replace('.', "/");
    let classifier = parts.get(3).map(|c| format!("-{c}")).unwrap_or_default();
    format!(
        "{group}/{}/{}/{}-{}{classifier}.jar",
        parts[1], parts[2], parts[1], parts[2]
    )
}

/// What the official launcher does before it starts Fabric.
async fn prepare(
    web: &reqwest::Client,
    manifest: &Value,
    minecraft: &str,
    dir: &Path,
) -> Installed {
    let versions = manifest["versions"].as_array().unwrap();
    let entry = versions.iter().find(|v| v["id"] == minecraft).unwrap();
    let version = json_at(web, entry["url"].as_str().unwrap()).await;
    let loaders = json_at(
        web,
        &format!("https://meta.fabricmc.net/v2/versions/loader/{minecraft}"),
    )
    .await;
    let loader = loaders[0]["loader"]["version"].as_str().unwrap();
    let fabric = json_at(
        web,
        &format!("https://meta.fabricmc.net/v2/versions/loader/{minecraft}/{loader}/profile/json"),
    )
    .await;

    let mut all = Vec::new();
    let mut classpath = Vec::new();
    for library in version["libraries"].as_array().unwrap() {
        let artifact = &library["downloads"]["artifact"];
        if let (true, Some(url), Some(path)) = (
            for_this_system(library),
            artifact["url"].as_str(),
            artifact["path"].as_str(),
        ) {
            let path = dir.join("libraries").join(path);
            all.push((url.to_owned(), path.clone()));
            classpath.push(path);
        }
    }
    for library in fabric["libraries"].as_array().unwrap() {
        let inside = maven_path(library["name"].as_str().unwrap());
        let url = format!("{}{inside}", library["url"].as_str().unwrap());
        let path = dir.join("libraries").join(inside);
        all.push((url, path.clone()));
        classpath.push(path);
    }
    let client = dir.join("client.jar");
    let url = version["downloads"]["client"]["url"].as_str().unwrap();
    all.push((url.to_owned(), client.clone()));
    classpath.push(client.clone());

    let assets = dir.join("assets");
    let index = &version["assetIndex"];
    let index_id = index["id"].as_str().unwrap();
    let index_file = assets.join("indexes").join(format!("{index_id}.json"));
    fetch_all(
        web,
        vec![(
            index["url"].as_str().unwrap().to_owned(),
            index_file.clone(),
        )],
    )
    .await;
    let objects: Value = serde_json::from_slice(&fs::read(index_file).unwrap()).unwrap();
    for (name, object) in objects["objects"].as_object().unwrap() {
        // The game plays on without sounds, and they are most of the download.
        if name.ends_with(".ogg") {
            continue;
        }
        let hash = object["hash"].as_str().unwrap();
        let inside = format!("{}/{hash}", &hash[..2]);
        all.push((
            format!("https://resources.download.minecraft.net/{inside}"),
            assets.join("objects").join(inside),
        ));
    }
    fetch_all(web, all).await;

    let number = {
        let file = fs::File::open(client).unwrap();
        let mut jar = zip::ZipArchive::new(file).unwrap();
        let about: Value = serde_json::from_reader(jar.by_name("version.json").unwrap()).unwrap();
        about["world_version"].as_i64().unwrap() as i32
    };

    let classpath = std::env::join_paths(classpath).unwrap();
    let mut arguments = vec![
        "-Xmx2G".to_owned(),
        "-cp".to_owned(),
        classpath.to_string_lossy().into_owned(),
    ];
    let extra = fabric["arguments"]["jvm"].as_array();
    arguments.extend(
        extra
            .into_iter()
            .flatten()
            .filter_map(|a| a.as_str().map(str::to_owned)),
    );
    arguments.push(fabric["mainClass"].as_str().unwrap().to_owned());
    for (name, value) in [
        ("--username", "Packyard"),
        ("--version", minecraft),
        ("--assetsDir", &assets.to_string_lossy()),
        ("--assetIndex", index_id),
        ("--uuid", "00000000000000000000000000000000"),
        ("--accessToken", "0"),
        ("--versionType", "release"),
    ] {
        arguments.extend([name.to_owned(), value.to_owned()]);
    }
    Installed { arguments, number }
}

/// One named value of the format that Minecraft saves in.
fn tag(kind: u8, name: &str, value: &[u8]) -> Vec<u8> {
    let length = (name.len() as u16).to_be_bytes();
    [&[kind], &length[..], name.as_bytes(), value].concat()
}

fn number(name: &str, value: i32) -> Vec<u8> {
    tag(3, name, &value.to_be_bytes())
}

fn text(name: &str, value: &str) -> Vec<u8> {
    let length = (value.len() as u16).to_be_bytes();
    tag(8, name, &[&length[..], value.as_bytes()].concat())
}

fn group(name: &str, inside: &[Vec<u8>]) -> Vec<u8> {
    let mut value = inside.concat();
    value.push(0);
    tag(10, name, &value)
}

/// A world to watch from, with a data pack that goes past the three dimensions.
/// It is written the way the version writes it, so the game doesn't ask to upgrade
/// it: from 26.1 on, how the world is made has a file of its own.
fn make_world(files: &Path, minecraft: &str, number_of_saves: i32) {
    let world = files.join("saves").join("Tour");
    let dimension = |name: &str, settings: &str, biomes: Vec<Vec<u8>>| {
        group(
            &format!("minecraft:{name}"),
            &[
                text("type", &format!("minecraft:{name}")),
                group(
                    "generator",
                    &[
                        text("type", "minecraft:noise"),
                        text("settings", settings),
                        group("biome_source", &biomes),
                    ],
                ),
            ],
        )
    };
    let preset = |name: &str| {
        vec![
            text("type", "minecraft:multi_noise"),
            text("preset", &format!("minecraft:{name}")),
        ]
    };
    let dimensions = group(
        "dimensions",
        &[
            dimension("overworld", "minecraft:overworld", preset("overworld")),
            dimension("the_nether", "minecraft:nether", preset("nether")),
            dimension(
                "the_end",
                "minecraft:end",
                vec![text("type", "minecraft:the_end")],
            ),
        ],
    );
    let settings = [
        tag(4, "seed", &4815162342_i64.to_be_bytes()),
        tag(1, "generate_features", &[1]),
        tag(1, "generate_structures", &[1]),
        tag(1, "bonus_chest", &[0]),
        dimensions,
    ];
    let mut data = vec![
        number("DataVersion", number_of_saves),
        number("version", 19133),
        // Without it the game takes the world for an old one.
        group(
            "Version",
            &[
                number("Id", number_of_saves),
                text("Name", minecraft),
                text("Series", "main"),
                tag(1, "Snapshot", &[0]),
            ],
        ),
        text("LevelName", "Tour"),
        number("GameType", 3),
        tag(1, "allowCommands", &[1]),
        tag(1, "initialized", &[1]),
    ];
    let save = |path: &Path, root: &[Vec<u8>]| {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        crate::nbt::write_zipped(path, &group("", root)).unwrap();
    };
    if minecraft.starts_with("1.") {
        data.push(group("WorldGenSettings", &settings));
    } else {
        save(
            &world.join("data/minecraft/world_gen_settings.dat"),
            &[
                number("DataVersion", number_of_saves),
                group("data", &settings),
            ],
        );
    }
    save(&world.join("level.dat"), &[group("Data", &data)]);

    let pack = world.join("datapacks").join("tour").join("data");
    let write = |path: &str, content: &str| {
        let path = pack.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    };
    write(
        "../pack.mcmeta",
        r#"{"pack":{"pack_format":48,"supported_formats":[48,999],"min_format":48,"max_format":999,"description":""}}"#,
    );
    write(
        "minecraft/tags/function/load.json",
        r#"{"values":["tour:load"]}"#,
    );
    write(
        "minecraft/tags/function/tick.json",
        r#"{"values":["tour:tick"]}"#,
    );
    write(
        "tour/function/load.mcfunction",
        "scoreboard objectives add tour dummy\n",
    );
    let visit = |at: u32, dimension: &str, place: &str| {
        format!(
            "execute if score clock tour matches {at} in minecraft:{dimension} run tp @a {place}\n"
        )
    };
    write(
        "tour/function/tick.mcfunction",
        &[
            "scoreboard players add clock tour 1\n".to_owned(),
            visit(100, "the_nether", "0 80 0"),
            visit(500, "the_end", "0 100 0"),
            visit(900, "overworld", "0 150 0 0 40"),
            format!("execute if score clock tour matches 1300 run say {TOURED}\n"),
        ]
        .concat(),
    );
}
