//! Shares the player's Minecraft options, keys and server list between packs.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::{
    Store, read_pack,
    screenshots::changed,
    servers::{LIST, add_servers},
    settings::{read, read_bytes, remove, write},
};
use crate::{
    Error, Pack, Result,
    extras::OPTIONS,
    game_options::{share, usable},
};

/// Next to the folder of all packs.
const NEW_PACKS: &str = "new-packs.json";
/// In a pack's folder: the files as they were before the last copy.
const BEFORE: &str = "game-settings-before";
/// In that folder: the names of the files that were changed.
const CHANGED: &str = "changed.json";

/// Whose settings new packs start with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StartFrom {
    /// The pack that was played last, or else the game without Packyard.
    #[default]
    Latest,
    /// The game as the official launcher starts it by itself.
    Minecraft,
    Nothing,
    Pack(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NewPackSettings {
    pub from: StartFrom,
    pub servers: bool,
}

/// How copying to one pack went.
#[derive(Debug, Serialize)]
pub struct SettingsCopy {
    pub name: String,
    /// False when that Minecraft has other names for keys.
    pub keys: bool,
    pub error: Option<String>,
}

impl Store {
    fn new_packs_file(&self) -> PathBuf {
        self.beside.join(NEW_PACKS)
    }

    pub fn new_pack_settings(&self) -> Result<NewPackSettings> {
        Ok(read(&self.new_packs_file())?.unwrap_or_default())
    }

    pub fn save_new_pack_settings(&self, settings: &NewPackSettings) -> Result<()> {
        write(&self.new_packs_file(), &serde_json::to_vec(settings)?)
    }

    /// Gives a pack that was just made the player's own settings. A pack that
    /// brought its own keeps those. `minecraft` is the `.minecraft` folder.
    pub fn start_new_pack(&self, id: &str, minecraft: Option<&Path>) -> Result<()> {
        let folder = self.folder(id)?;
        let game = folder.join("files");
        let wanted = self.new_pack_settings()?;
        let Some(source) = self.source(&wanted.from, minecraft, id)? else {
            return Ok(());
        };
        if !game.join(OPTIONS).exists() {
            give_options(&source, &game, &read_pack(&folder)?)?;
        }
        if wanted.servers {
            add_servers(&source.join(LIST), &game.join(LIST))?;
        }
        Ok(())
    }

    /// The game folder to take settings from, if there is one that has any.
    fn source(
        &self,
        from: &StartFrom,
        minecraft: Option<&Path>,
        new: &str,
    ) -> Result<Option<PathBuf>> {
        let minecraft = minecraft.map(Path::to_owned).filter(|m| has_options(m));
        match from {
            StartFrom::Nothing => return Ok(None),
            StartFrom::Minecraft => return Ok(minecraft),
            // That pack may be gone by now.
            StartFrom::Pack(id) => {
                let game = self.game_folder(id).ok().filter(|g| has_options(g));
                if game.is_some() {
                    return Ok(game);
                }
            }
            StartFrom::Latest => {}
        }
        let packs = self.list()?.packs.into_iter().filter(|p| p.id != new);
        let last = packs
            .filter_map(|pack| self.game_folder(&pack.id).ok())
            .map(|game| (game.join("logs").join("latest.log"), game))
            .filter(|(log, game)| log.is_file() && has_options(game))
            .max_by_key(|(log, _)| changed(log));
        Ok(last.map(|(_, game)| game).or(minecraft))
    }

    /// Copies one pack's options and keys to others, and adds its servers to
    /// theirs if asked. A pack that can't be changed doesn't stop the rest.
    pub fn copy_game_settings(
        &self,
        id: &str,
        to: &[String],
        servers: bool,
    ) -> Result<Vec<SettingsCopy>> {
        let source = self.game_folder(id)?;
        if !has_options(&source) {
            return Err(Error::msg(
                "This pack has no options yet. Play it once, then try again.",
            ));
        }
        let to = to.iter().filter(|other| *other != id);
        let copies = to.map(|other| {
            let name = self.get(other).map_or_else(|_| "A pack".into(), |p| p.name);
            match self.copy_to(&source, other, servers) {
                Ok(keys) => SettingsCopy {
                    name,
                    keys,
                    error: None,
                },
                Err(error) => SettingsCopy {
                    name,
                    keys: false,
                    error: Some(error.to_string()),
                },
            }
        });
        Ok(copies.collect())
    }

    fn copy_to(&self, source: &Path, id: &str, servers: bool) -> Result<bool> {
        let folder = self.ready(id)?;
        let game = folder.join("files");
        let files = if servers {
            &[OPTIONS, LIST][..]
        } else {
            &[OPTIONS]
        };
        keep(&folder, files)?;
        let result = (|| {
            let keys = give_options(source, &game, &read_pack(&folder)?)?;
            if servers {
                add_servers(&source.join(LIST), &game.join(LIST))?;
            }
            Ok(keys)
        })();
        if result.is_err() {
            let _ = put_back(&folder);
        }
        result
    }

    pub fn can_undo_game_settings(&self, id: &str) -> Result<bool> {
        // While the pack shares its options, what is put back would go to all of
        // them. Sharing has its own way back.
        if self.shares_options(id)? {
            return Ok(false);
        }
        Ok(self.folder(id)?.join(BEFORE).join(CHANGED).is_file())
    }

    /// Puts the options, keys and servers back as they were before the last copy.
    pub fn undo_game_settings(&self, id: &str) -> Result<()> {
        put_back(&self.ready(id)?)
    }
}

fn has_options(game: &Path) -> bool {
    text(&game.join(OPTIONS)).is_ok_and(|text| text.is_some_and(|t| usable(&t)))
}

fn text(file: &Path) -> Result<Option<String>> {
    let bytes = read_bytes(file)?;
    Ok(bytes.map(|b| String::from_utf8_lossy(&b).into_owned()))
}

/// Returns whether the keys came along.
fn give_options(source: &Path, game: &Path, pack: &Pack) -> Result<bool> {
    let from = text(&source.join(OPTIONS))?.unwrap_or_default();
    let to = text(&game.join(OPTIONS))?;
    let shared = share(&from, to.as_deref(), &pack.minecraft, pack.loader)
        .ok_or_else(|| Error::msg("Those options can't be read"))?;
    write(&game.join(OPTIONS), shared.text.as_bytes())?;
    Ok(shared.keys)
}

/// Keeps these files of the game as they are now, instead of what was kept before.
fn keep(folder: &Path, files: &[&str]) -> Result<()> {
    let before = folder.join(BEFORE);
    if before.is_dir() {
        fs::remove_dir_all(&before)?;
    }
    fs::create_dir(&before)?;
    for name in files {
        let file = folder.join("files").join(name);
        if file.is_file() {
            fs::copy(file, before.join(name))?;
        }
    }
    write(&before.join(CHANGED), &serde_json::to_vec(files)?)
}

fn put_back(folder: &Path) -> Result<()> {
    let before = folder.join(BEFORE);
    let changed: Option<HashSet<String>> = read(&before.join(CHANGED))?;
    let changed = changed.ok_or_else(|| Error::msg("There is nothing to undo"))?;
    for name in [OPTIONS, LIST] {
        if !changed.contains(name) {
            continue;
        }
        let (old, now) = (before.join(name), folder.join("files").join(name));
        match read_bytes(&old)? {
            Some(bytes) => write(&now, &bytes)?,
            None => remove(&now)?,
        }
    }
    Ok(fs::remove_dir_all(before)?)
}
