//! Zips from Prism Launcher and MultiMC, and zips that someone made by hand.

use std::{collections::HashSet, path::Path};

use serde::Deserialize;
use uuid::Uuid;

use crate::{
    Api, Error, Loader, Pack, Result, Version,
    archive::Archive,
    content::{hash_content, list_rest, recognise},
    jar,
    store::LEFT_BEHIND,
};

pub const PRISM: &str = "mmc-pack.json";
const LITELOADER: &str = "com.mumfrey.liteloader";
/// What a launcher keeps in `.minecraft`. The first can hold sign-ins, and none
/// of it is part of a pack.
const LAUNCHER_FILES: [&str; 9] = [
    "launcher_",
    "usercache",
    "assets/",
    "libraries/",
    "versions/",
    "runtime/",
    "bin/",
    "webcache",
    "natives/",
];

#[derive(Deserialize)]
struct Prism {
    components: Vec<Component>,
}

#[derive(Deserialize)]
struct Component {
    uid: String,
    #[serde(default)]
    version: Option<String>,
}

/// The Minecraft version, and the mod loader with its version.
pub fn read_prism(text: &[u8]) -> Result<(String, Loader, String)> {
    let info: Prism = serde_json::from_slice(text)?;
    let version = |uid: &str| {
        let found = info.components.iter().find(|c| c.uid == uid);
        found.and_then(|c| c.version.clone())
    };
    let minecraft = version("net.minecraft")
        .ok_or_else(|| Error::msg("This pack doesn't say which Minecraft version it needs"))?;
    if info.components.iter().any(|c| c.uid == LITELOADER) {
        return Err(Error::msg(
            "This pack uses LiteLoader, which Packyard doesn't support",
        ));
    }
    let (loader, loader_version) = [
        (Loader::Fabric, "net.fabricmc.fabric-loader"),
        (Loader::NeoForge, "net.neoforged"),
        (Loader::Forge, "net.minecraftforge"),
        (Loader::Quilt, "org.quiltmc.quilt-loader"),
    ]
    .into_iter()
    .find_map(|(loader, uid)| Some((loader, version(uid)?)))
    .unwrap_or((Loader::Vanilla, String::new()));
    Ok((minecraft, loader, loader_version))
}

pub async fn import_prism(
    api: &Api,
    zip: &mut Archive,
    root: &str,
    game: &Path,
    fallback: &str,
) -> Result<Pack> {
    let text = zip.read(&format!("{root}{PRISM}"))?.unwrap_or_default();
    let (minecraft, loader, loader_version) = read_prism(&text)?;
    let config = zip
        .read(&format!("{root}instance.cfg"))?
        .unwrap_or_default();
    let name = read_name(&String::from_utf8_lossy(&config));

    for folder in [".minecraft/", "minecraft/"] {
        let folder = format!("{root}{folder}");
        zip.unpack(game, |path| {
            let inner = path.strip_prefix(folder.as_str())?;
            // Prism's own notes about the mods.
            (belongs(inner) && !inner.starts_with("mods/.index/")).then(|| inner.to_owned())
        })?;
    }
    let mut pack = new_pack(
        name.as_deref().unwrap_or(fallback),
        minecraft,
        loader,
        loader_version,
    );
    list_rest(api, &mut pack.files, game, loader).await?;
    Ok(pack)
}

pub fn read_name(config: &str) -> Option<String> {
    let mut lines = config.lines();
    let name = lines.find_map(|l| l.trim().strip_prefix("name="))?;
    let name = name.trim().trim_matches('"').trim();
    (!name.is_empty()).then(|| name.to_owned())
}

fn new_pack(name: &str, minecraft: String, loader: Loader, loader_version: String) -> Pack {
    Pack {
        stand_ins: Default::default(),
        id: Uuid::new_v4().to_string(),
        name: name.to_owned(),
        version: "1.0.0".into(),
        minecraft,
        loader,
        loader_version,
        files: Vec::new(),
        origin: None,
    }
}

/// Whether something in a game folder is part of the pack.
fn belongs(path: &str) -> bool {
    let top = path.split('/').next().unwrap_or(path);
    let lower = path.to_lowercase();
    !path.is_empty()
        && !LEFT_BEHIND.contains(&top)
        && !LAUNCHER_FILES.iter().any(|l| lower.starts_with(l))
}

/// A zip with a `mods` folder, or with just the mods. Neither says what the pack
/// is for, so that comes from the mods.
pub async fn import_plain(api: &Api, zip: &mut Archive, game: &Path, name: &str) -> Result<Pack> {
    match layout(zip.names()) {
        Some(Layout::Game(root)) => zip.unpack(game, |path| {
            let inner = path.strip_prefix(root.as_str())?;
            belongs(inner).then(|| inner.to_owned())
        })?,
        Some(Layout::Mods(root)) => zip.unpack(game, |path| {
            let file = path.strip_prefix(root.as_str())?;
            (is_jar(file) && !file.contains('/')).then(|| format!("mods/{file}"))
        })?,
        None => {
            return Err(Error::msg(
                "There is no modpack in this file. Choose a pack from Modrinth, CurseForge, Prism \
                 Launcher or MultiMC, or a zip with mods in it.",
            ));
        }
    }
    let (minecraft, loader, loader_version) = work_out(api, game).await?;
    let mut pack = new_pack(name, minecraft, loader, loader_version);
    list_rest(api, &mut pack.files, game, loader).await?;
    Ok(pack)
}

#[derive(Debug, PartialEq)]
enum Layout {
    /// The folder in the zip that is the game folder.
    Game(String),
    /// The folder in the zip that has the mods in it.
    Mods(String),
}

fn is_jar(name: &str) -> bool {
    name.to_lowercase().ends_with(".jar")
}

fn layout(names: &[String]) -> Option<Layout> {
    let jars = || {
        names
            .iter()
            .filter(|n| is_jar(n) && !n.starts_with("__MACOSX/") && !n.starts_with("META-INF/"))
    };
    let parent = |name: &String| name[..name.rfind('/').map_or(0, |i| i + 1)].to_owned();
    let depth = |folder: &String| folder.matches('/').count();
    let game = jars()
        .map(parent)
        .filter_map(|p| p.strip_suffix("mods/").map(str::to_owned))
        .filter(|root| root.is_empty() || root.ends_with('/'))
        .min_by_key(depth);
    let mods = || jars().map(parent).min_by_key(depth);
    game.map(Layout::Game).or_else(|| mods().map(Layout::Mods))
}

/// Something in the mods folder, as far as it says what it runs on.
enum Clue {
    Modrinth(Box<Version>),
    /// What the file says about itself, for each loader.
    File(Vec<(Loader, Vec<jar::Mod>)>),
}

impl Clue {
    fn fits(&self, minecraft: &str, loader: Loader) -> bool {
        match self {
            Clue::Modrinth(version) => version.fits(minecraft, loader.accepted_tags()),
            Clue::File(all) => all.iter().filter(|(l, _)| *l == loader).any(|(_, mods)| {
                let mut own = mods.iter().filter(|m| !m.nested).peekable();
                own.peek().is_some()
                    && own.flat_map(|m| &m.rules).all(|rule| {
                        rule.kind != jar::RuleKind::Needs
                            || rule.target != "minecraft"
                            || rule.range.contains(minecraft).unwrap_or(true)
                    })
            }),
        }
    }
}

/// The Minecraft version and mod loader that most of the mods are for.
async fn work_out(api: &Api, game: &Path) -> Result<(String, Loader, String)> {
    let mut hashed = hash_content(game)?;
    hashed.retain(|(path, _)| path.starts_with("mods/"));
    let known = recognise(api, &hashed).await?;
    let names: HashSet<&str> = known.iter().map(|(f, _)| f.path.as_str()).collect();
    let mut clues = Vec::new();
    for (path, _) in hashed.iter().filter(|(p, _)| !names.contains(p.as_str())) {
        let read = |loader| Some((loader, jar::read(&game.join(path), loader).ok()?));
        clues.push(Clue::File(
            Loader::ALL.into_iter().filter_map(read).collect(),
        ));
    }
    let known = known.into_iter();
    clues.extend(known.map(|(_, version)| Clue::Modrinth(Box::new(version))));

    let mut options = Vec::new();
    for minecraft in api.minecraft_versions().await? {
        for loader in Loader::ALL {
            let fits = clues.iter().filter(|c| c.fits(&minecraft, loader)).count();
            if fits > 0 {
                options.push((fits, minecraft.clone(), loader));
            }
        }
    }
    // Keeps newer Minecraft versions first among equals.
    options.sort_by_key(|(fits, ..)| std::cmp::Reverse(*fits));
    let best = options.first().map_or(0, |(fits, ..)| *fits);
    for (_, minecraft, loader) in options.into_iter().filter(|(fits, ..)| *fits == best) {
        // Not every loader exists for every Minecraft version.
        match api.loader_version(loader, &minecraft).await {
            Ok(version) => return Ok((minecraft, loader, version)),
            Err(Error::Message(_)) => {}
            Err(error) => return Err(error),
        }
    }
    Err(Error::msg(
        "Packyard can't tell which Minecraft version these mods are for. Make a new pack with \
         the right version and add the mods there.",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_mods_in_a_plain_zip() {
        let find = |names: &[&str]| {
            let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
            layout(&names)
        };
        let game = |root: &str| Some(Layout::Game(root.into()));
        let mods = |root: &str| Some(Layout::Mods(root.into()));
        assert_eq!(find(&["mods/a.jar", "config/x"]), game(""));
        assert_eq!(
            find(&["Pack/.minecraft/mods/a.jar"]),
            game("Pack/.minecraft/")
        );
        assert_eq!(find(&["a.jar", "b.jar"]), mods(""));
        assert_eq!(find(&["My mods/a.jar"]), mods("My mods/"));
        assert_eq!(find(&["supermods/a.jar"]), mods("supermods/"));
        assert_eq!(find(&["readme.txt", "__MACOSX/a.jar"]), None);
    }

    #[test]
    fn leaves_launcher_files_out() {
        for no in [
            "launcher_accounts.json",
            "versions/1.21/1.21.jar",
            "logs/latest.log",
            "",
        ] {
            assert!(!belongs(no), "{no}");
        }
        for yes in [
            "mods/a.jar",
            "saves/World/level.dat",
            "options.txt",
            "config/versions/x",
        ] {
            assert!(belongs(yes), "{yes}");
        }
    }

    #[test]
    fn reads_the_name_of_a_prism_pack() {
        let name = |text| read_name(text);
        assert_eq!(
            name("[General]\r\niconKey=x\r\nname=My pack\r\n").as_deref(),
            Some("My pack")
        );
        assert_eq!(name("name=\"Quoted\"").as_deref(), Some("Quoted"));
        assert_eq!(name("name=\nx=1"), None);
    }
}
