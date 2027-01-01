//! The settings of a pack's mods, which are files in its `config` folder. Every
//! change can be undone, the newest first.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use super::{
    Store,
    backups::{clean_up, create},
    read_pack,
    settings::{read, write},
};
use crate::{
    Error, Kind, Pack, Result,
    config::{ConfigSetting, ConfigValue, Format},
    content::own_mod,
    paths::safe_relative,
};

pub(super) const CONFIG: &str = "config";
/// Where some modpacks keep the settings that a missing file is made from.
const DEFAULTS: &str = "modpack_defaults/config/";
/// How the backup that comes before a reset is called.
pub(super) const BEFORE_RESET: &str = "Before resetting";
/// In the pack's folder: what was changed, oldest first.
const CHANGES: &str = "mod-settings.json";
const KEEP: usize = 50;
const KEEP_BYTES: usize = 4 * 1024 * 1024;
/// Larger files are data, not settings.
pub(super) const MAX_BYTES: u64 = 1024 * 1024;
/// With more than this, a file is easier to change as text.
pub(super) const MAX_SETTINGS: usize = 1500;

#[derive(Debug, Serialize)]
pub struct ConfigPage {
    pub files: Vec<ConfigFile>,
    pub undo: Option<ConfigUndo>,
}

#[derive(Debug, Serialize)]
pub struct ConfigFile {
    /// In the config folder, with forward slashes.
    pub path: String,
    /// The mod it belongs to, if that is clear.
    pub title: Option<String>,
    pub icon_url: Option<String>,
    pub settings: Vec<ConfigSetting>,
    /// Whether there is more in it, that can only be changed as text.
    pub more: bool,
}

/// The change that would be undone now.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct ConfigUndo {
    pub path: String,
    /// The setting that was changed. Nothing if it was the text.
    pub name: Option<Vec<String>>,
}

/// How a file is after a change.
#[derive(Debug, Serialize)]
pub struct ConfigChanged {
    pub path: String,
    pub settings: Vec<ConfigSetting>,
    pub more: bool,
    pub undo: Option<ConfigUndo>,
}

#[derive(Serialize, Deserialize)]
struct Change {
    path: String,
    name: Option<Vec<String>>,
    before: String,
    after: String,
}

impl Store {
    pub fn mod_settings(&self, id: &str) -> Result<ConfigPage> {
        let folder = self.folder(id)?;
        let pack = read_pack(&folder)?;
        let owners = Owners::of(&pack, &folder.join("files"));
        let config = folder.join("files").join(CONFIG);
        let mut files = Vec::new();
        // One that can't be opened is no reason to hide the rest.
        for entry in WalkDir::new(&config)
            .sort_by_file_name()
            .into_iter()
            .flatten()
        {
            let Ok(relative) = entry.path().strip_prefix(&config) else {
                continue;
            };
            let path = relative.to_string_lossy().replace('\\', "/");
            let Some(format) = Format::of(&path) else {
                continue;
            };
            let small = entry.metadata().is_ok_and(|m| m.len() <= MAX_BYTES);
            if !entry.file_type().is_file() || !small {
                continue;
            }
            let Ok(text) = fs::read_to_string(entry.path()) else {
                continue;
            };
            let (settings, more) = contents(format, &text);
            let owner = owners.find(&path).map(|i| &pack.files[i]);
            files.push(ConfigFile {
                path,
                title: owner.map(|f| f.title.clone()),
                icon_url: owner.and_then(|f| f.icon_url.clone()),
                settings,
                more,
            });
        }
        let undo = changes(&folder).last().map(undo_of);
        Ok(ConfigPage { files, undo })
    }

    /// Takes away the settings of the mod with this file, after a backup, so that
    /// it starts with its own again.
    pub fn reset_mod_settings(&self, id: &str, file: &str) -> Result<()> {
        let folder = self.ready(id)?;
        let pack = read_pack(&folder)?;
        let game = folder.join("files");
        let files = settings_of(&pack, &game, file);
        if files.is_empty() {
            return Err(Error::msg("That mod has no settings to reset"));
        }
        let title = pack.files.iter().find(|f| f.path == file);
        let title = title.map_or("a mod", |f| f.title.as_str());
        let reason = format!("{BEFORE_RESET} {title}'s settings");
        create(&folder, &reason, false, Vec::new())?;
        for path in files {
            fs::remove_file(path)?;
        }
        clean_up(&folder, self.kept_backups());
        Ok(())
    }

    pub fn mod_settings_text(&self, id: &str, path: &str) -> Result<String> {
        read_text(&file_in(&self.folder(id)?, path)?.0)
    }

    /// `from` is what the player saw, because the game may have changed it since.
    pub fn change_mod_setting(
        &self,
        id: &str,
        path: &str,
        name: &[String],
        from: &ConfigValue,
        to: &ConfigValue,
    ) -> Result<ConfigChanged> {
        let folder = self.ready(id)?;
        let (file, format) = file_in(&folder, path)?;
        let before = read_text(&file)?;
        let found = format.read(&before);
        let setting = found.settings.iter().find(|s| s.name == name);
        let setting = setting.filter(|s| s.value == *from).ok_or_else(changed)?;
        let after = format.change(&before, setting, to)?;
        save(&folder, &file, path, Some(name.to_vec()), before, after)
    }

    /// Saves a whole file. `from` is the text that the player started with.
    pub fn save_mod_settings_text(
        &self,
        id: &str,
        path: &str,
        from: &str,
        to: &str,
    ) -> Result<ConfigChanged> {
        let folder = self.ready(id)?;
        let (file, format) = file_in(&folder, path)?;
        let before = read_text(&file)?;
        let plain = |text: &str| text.replace("\r\n", "\n");
        // A text box forgets how the lines ended.
        if plain(&before) != plain(from) {
            return Err(changed());
        }
        let mut after = plain(to);
        if before.contains("\r\n") {
            after = after.replace('\n', "\r\n");
        }
        if let Some(line) = format.check(&after)
            && format.check(&before).is_none()
        {
            return Err(Error::msg(format!(
                "Something is wrong at line {line}, so the mod couldn't read this. It isn't saved yet."
            )));
        }
        save(&folder, &file, path, None, before, after)
    }

    /// Undoes the newest change. What the game changed after it stays.
    pub fn undo_mod_settings(&self, id: &str) -> Result<ConfigChanged> {
        let folder = self.ready(id)?;
        let mut all = changes(&folder);
        let last = all
            .pop()
            .ok_or_else(|| Error::msg("There is nothing to undo"))?;
        let (file, format) = file_in(&folder, &last.path)?;
        let now = read_text(&file).ok();
        let text = now.as_ref().and_then(|now| last.undone(format, now));
        if let Some(text) = &text {
            write(&file, text.as_bytes())?;
        }
        // Otherwise it would be in the way of the changes before it.
        write_changes(&folder, &all)?;
        let text = text.ok_or_else(|| {
            Error::msg(format!(
                "{} has changed too much since, so that change can't be undone",
                last.path
            ))
        })?;
        Ok(ConfigChanged::new(&folder, last.path, format, &text))
    }
}

impl Change {
    /// The text without this change. Nothing if that can't be done any more.
    fn undone(&self, format: Format, now: &str) -> Option<String> {
        if now == self.after {
            return Some(self.before.clone());
        }
        // Mods often write their file again when the game starts.
        let (before, after) = (format.read(&self.before), format.read(&self.after));
        if before.settings.is_empty() || before.settings.len() != after.settings.len() {
            return None;
        }
        let mut text = now.to_owned();
        let mut any = false;
        for (old, new) in before.settings.iter().zip(&after.settings) {
            if old.name != new.name {
                return None;
            }
            if old.value == new.value {
                continue;
            }
            let found = format.read(&text);
            let setting = found.settings.iter().find(|s| s.name == new.name)?;
            if setting.value != new.value {
                return None;
            }
            text = format.change(&text, setting, &old.value).ok()?;
            any = true;
        }
        any.then_some(text)
    }
}

impl ConfigChanged {
    fn new(folder: &Path, path: String, format: Format, text: &str) -> Self {
        let (settings, more) = contents(format, text);
        Self {
            path,
            settings,
            more,
            undo: changes(folder).last().map(undo_of),
        }
    }
}

fn changed() -> Error {
    Error::msg("This file has changed in the meantime. Look at it again, and then change it.")
}

fn contents(format: Format, text: &str) -> (Vec<ConfigSetting>, bool) {
    let found = format.read(text);
    if found.settings.len() > MAX_SETTINGS {
        return (Vec::new(), true);
    }
    (found.settings, found.more)
}

fn file_in(folder: &Path, path: &str) -> Result<(PathBuf, Format)> {
    let file = folder.join("files").join(CONFIG).join(safe_relative(path)?);
    let format = Format::of(path).ok_or_else(|| Error::msg("That file isn't text"))?;
    Ok((file, format))
}

fn read_text(file: &Path) -> Result<String> {
    if !file.is_file() {
        return Err(Error::msg("That file is gone"));
    }
    if fs::metadata(file)?.len() > MAX_BYTES {
        return Err(Error::msg("That file is too large to change here"));
    }
    String::from_utf8(fs::read(file)?).map_err(|_| Error::msg("That file isn't text"))
}

fn save(
    folder: &Path,
    file: &Path,
    path: &str,
    name: Option<Vec<String>>,
    before: String,
    after: String,
) -> Result<ConfigChanged> {
    if before != after {
        let mut all = changes(folder);
        all.push(Change {
            path: path.to_owned(),
            name,
            before,
            after: after.clone(),
        });
        // First, so that there is no change without a way back.
        write_changes(folder, &all)?;
        if let Err(error) = write(file, after.as_bytes()) {
            all.pop();
            let _ = write_changes(folder, &all);
            return Err(error);
        }
    }
    let (_, format) = file_in(folder, path)?;
    Ok(ConfigChanged::new(folder, path.to_owned(), format, &after))
}

/// If they can't be read, only undoing is gone.
fn changes(folder: &Path) -> Vec<Change> {
    read(&folder.join(CHANGES))
        .ok()
        .flatten()
        .unwrap_or_default()
}

/// Forgets the oldest ones when there are many.
fn write_changes(folder: &Path, all: &[Change]) -> Result<()> {
    let mut bytes = 0;
    let fits = |change: &&Change| {
        bytes += change.before.len() + change.after.len();
        bytes <= KEEP_BYTES
    };
    let kept = all.iter().rev().take(KEEP).take_while(fits).count();
    let kept = &all[all.len() - kept..];
    write(&folder.join(CHANGES), &serde_json::to_vec(kept)?)
}

fn undo_of(change: &Change) -> ConfigUndo {
    ConfigUndo {
        path: change.path.clone(),
        name: change.name.clone(),
    }
}

/// The settings files of the mod with this file in the pack, also the copies
/// that they would be made from again.
pub(super) fn settings_of(pack: &Pack, game: &Path, file: &str) -> Vec<PathBuf> {
    let owners = Owners::of(pack, game);
    let config = game.join(CONFIG);
    let all = WalkDir::new(&config).into_iter().flatten();
    all.filter(|entry| entry.file_type().is_file())
        .filter(|entry| {
            let Ok(relative) = entry.path().strip_prefix(&config) else {
                return false;
            };
            let path = relative.to_string_lossy().replace('\\', "/");
            let path = path.strip_prefix(DEFAULTS).unwrap_or(&path);
            let owner = owners.find(path).map(|i| pack.files[i].path.as_str());
            Format::of(path).is_some() && owner == Some(file)
        })
        .map(walkdir::DirEntry::into_path)
        .collect()
}

/// Tells which mod a file is from by its name, because nothing else says so.
struct Owners(Vec<(String, usize)>);

impl Owners {
    fn of(pack: &Pack, game: &Path) -> Self {
        let mut names = Vec::new();
        for (i, file) in pack.files.iter().enumerate() {
            if Kind::of(file) != Some(Kind::Mod) {
                continue;
            }
            names.push((letters(&file.title), i));
            if let Some(own) = own_mod(&game.join(&file.path), pack.loader) {
                names.push((letters(&own.id), i));
            }
        }
        // `sodium-extra-options` is not from Sodium when both are there.
        names.retain(|(name, _)| name.len() > 1);
        names.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
        Self(names)
    }

    fn find(&self, path: &str) -> Option<usize> {
        path.split('/').find_map(|part| {
            let part = letters(part.rsplit_once('.').map_or(part, |(stem, _)| stem));
            let is_its = |name: &str| part.strip_prefix(name).is_some_and(only_usual);
            let found = self.0.iter().find(|(name, _)| is_its(name));
            found.map(|(_, i)| *i)
        })
    }
}

/// Whether there are only words that many mods put behind their name.
fn only_usual(mut rest: &str) -> bool {
    const USUAL: [&str; 10] = [
        "client", "common", "server", "options", "config", "settings", "mixins", "mixin", "main",
        "general",
    ];
    while !rest.is_empty() {
        let Some(shorter) = USUAL.iter().find_map(|word| rest.strip_prefix(word)) else {
            return false;
        };
        rest = shorter;
    }
    true
}

fn letters(text: &str) -> String {
    let text = text.chars().filter(|c| c.is_alphanumeric());
    text.flat_map(char::to_lowercase).collect()
}
