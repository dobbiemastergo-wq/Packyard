//! Keys that more than one mod uses. The game writes which key does what in
//! `options.txt`, and the names of a mod's keys are in its English texts.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs::{self, File},
    io::Read,
    path::Path,
};

use serde::Serialize;
use serde_json::Value;
use zip::ZipArchive;

use super::{Store, read_pack, settings::write};
use crate::{
    Error, Pack, Result,
    extras::OPTIONS,
    game_options::{self, KeyLine},
};

/// Larger texts than this aren't from a mod that wants to be read.
const MAX_TEXTS: u64 = 8 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Keys {
    pub clashes: Vec<KeyClash>,
    /// Every key that does something, also in the game itself.
    pub used: BTreeSet<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct KeyClash {
    /// As the game writes it, such as `key.keyboard.r`, or `key.keyboard.r:CONTROL`.
    pub key: String,
    pub uses: Vec<KeyUse>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyUse {
    /// What the game calls it, such as `key.jei.showRecipe`.
    pub id: String,
    /// What the player sees in the game's list of keys.
    pub name: String,
    /// The mod's title.
    pub title: String,
    pub icon_url: Option<String>,
}

impl Store {
    /// The keys that two or more mods use. There are none before the pack was
    /// played, and before Minecraft 1.13 the game wrote them in another way.
    pub fn keys(&self, id: &str) -> Result<Keys> {
        let folder = self.folder(id)?;
        let game = folder.join("files");
        let lines = match fs::read(game.join(OPTIONS)) {
            Ok(text) => game_options::keys(&text),
            Err(_) => Vec::new(),
        };
        let used = lines.iter().map(|line| plain(&line.key).to_owned());
        let used = used.collect();
        let mut by_key: BTreeMap<&str, Vec<&KeyLine>> = BTreeMap::new();
        for line in &lines {
            by_key.entry(&line.key).or_default().push(line);
        }
        by_key.retain(|_, lines| lines.len() > 1);
        let wanted: HashSet<&str> = by_key.values().flatten().map(|l| l.id.as_str()).collect();
        if wanted.is_empty() {
            return Ok(Keys {
                clashes: Vec::new(),
                used,
            });
        }

        let known = owners(&game, &read_pack(&folder)?, &wanted);
        let clashes = by_key.into_iter().filter_map(|(key, lines)| {
            // What isn't found belongs to the game itself, or to a mod that is gone.
            let uses = lines.iter().filter_map(|line| known.get(&line.id).cloned());
            let uses: Vec<KeyUse> = uses.collect();
            let mods: HashSet<&str> = uses.iter().map(|one| one.title.as_str()).collect();
            (mods.len() > 1).then(|| KeyClash {
                key: key.to_owned(),
                uses,
            })
        });
        Ok(Keys {
            clashes: clashes.collect(),
            used,
        })
    }

    /// Gives something another key. `from` is what the player saw, because the game
    /// may have changed it since.
    pub fn change_key(&self, id: &str, name: &str, from: &str, to: &str) -> Result<Keys> {
        let options = self.ready(id)?.join("files").join(OPTIONS);
        let now = fs::read(&options)?;
        let after = game_options::with_key(&now, name, from, to).ok_or_else(|| {
            Error::msg(
                "This key has changed in the meantime. Look at it again, and then change it.",
            )
        })?;
        write(&options, &after)?;
        self.keys(id)
    }
}

/// Without the Ctrl, Shift or Alt that some loaders put behind it.
fn plain(key: &str) -> &str {
    key.split_once(':').map_or(key, |(key, _)| key)
}

/// Which mod each of these belongs to, and what that calls it.
fn owners(game: &Path, pack: &Pack, wanted: &HashSet<&str>) -> HashMap<String, KeyUse> {
    let mut found = HashMap::new();
    let mut files: Vec<_> = fs::read_dir(game.join("mods"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("jar"))
        })
        .collect();
    files.sort();
    for file in files {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let listed = pack.files.iter().find(|f| f.path == format!("mods/{name}"));
        // One that can't be read is no reason to hide the rest.
        for (id, text) in names(&file, wanted).unwrap_or_default() {
            found.entry(id.clone()).or_insert_with(|| KeyUse {
                id,
                name: text,
                title: listed.map_or_else(
                    || name.trim_end_matches(".jar").to_owned(),
                    |f| f.title.clone(),
                ),
                icon_url: listed.and_then(|f| f.icon_url.clone()),
            });
        }
    }
    found
}

fn names(jar: &Path, wanted: &HashSet<&str>) -> Result<Vec<(String, String)>> {
    let mut zip = ZipArchive::new(File::open(jar)?)?;
    let texts: Vec<String> = zip
        .file_names()
        .filter_map(|name| Some(name.ok()?.into_owned()))
        .filter(|name| name.starts_with("assets/") && name.ends_with("/lang/en_us.json"))
        .collect();
    let mut found = Vec::new();
    for name in texts {
        let mut text = Vec::new();
        let file = zip.by_name(&name)?;
        file.take(MAX_TEXTS).read_to_end(&mut text)?;
        let Ok(Value::Object(all)) = serde_json::from_slice(&text) else {
            continue;
        };
        for (id, text) in all {
            if let (true, Value::String(text)) = (wanted.contains(id.as_str()), text) {
                found.push((id, text));
            }
        }
    }
    Ok(found)
}
