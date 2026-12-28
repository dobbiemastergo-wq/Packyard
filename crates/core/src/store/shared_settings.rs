//! Keeps the player's options, keys and mod settings the same in every pack that
//! takes part. The official launcher starts the game, so this happens before a pack
//! is played and after a game closes.
//!
//! Packyard remembers how it left each pack. What is different now was changed by the
//! player, and that goes to the other packs. Whatever a pack had before something
//! was put over it is kept, so that the player can get it back.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use super::{
    Store,
    mod_settings::{CONFIG, MAX_BYTES, MAX_SETTINGS},
    settings::{read, read_bytes, write},
};
use crate::{
    Error, Pack, Result,
    config::{ConfigValue, Format},
    extras::OPTIONS,
    game::playing,
    game_options::{named_keys, players, same_form, spelled, takes, with_lines},
};

/// In Packyard's own folder, because it is about every pack.
const SHARED: &str = "shared-settings.json";
/// In a pack's folder.
const RECORD: &str = "shared-settings.json";

/// What the player chose.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SharingChoices {
    /// Minecraft's own options, with the keys.
    pub options: bool,
    /// The settings of mods.
    pub mods: bool,
    /// Ids of the packs that keep their own.
    pub excluded: BTreeSet<String>,
}

/// How one time of sharing went.
#[derive(Debug, Default, Serialize)]
pub struct SharingReport {
    /// Packs that take part.
    pub packs: usize,
    /// Names of those that couldn't be changed now.
    pub skipped: Vec<String>,
}

/// How sharing is for one pack.
#[derive(Debug, Serialize)]
pub struct PackSharing {
    /// Whether anything is shared at all.
    pub on: bool,
    pub included: bool,
    /// Whether something of this pack's own was replaced, and can be put back.
    pub replaced: bool,
}

/// The settings in mod files, by the file and then the setting's name.
type Configs = BTreeMap<String, BTreeMap<String, ConfigValue>>;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Shared {
    choices: SharingChoices,
    /// Whether the player has answered the question about sharing, or found it
    /// by themselves.
    asked: bool,
    /// The newest version of Minecraft that wrote one of the options.
    version: u32,
    options: BTreeMap<String, String>,
    /// Only what the player changed, so that a pack maker's settings stay.
    config: Configs,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Record {
    /// The Minecraft and modpack version, and the mods, to tell an update from
    /// what the player does.
    made_for: String,
    mods_had: BTreeSet<String>,
    /// Since when those are different, until the game has run with them. A new
    /// version of a mod may rewrite its settings then.
    changed_at: Option<u64>,
    /// How the options were left. Nothing if they weren't looked at before.
    options: Option<BTreeMap<String, String>>,
    /// Which game and modpack version wrote them. A new one rewrites the file, and
    /// what is different then isn't the player's.
    options_from: String,
    config: Option<Configs>,
    /// How they were when the pack was left out or sharing was switched off, to
    /// tell later what the player changed since.
    left_options: Option<BTreeMap<String, String>>,
    left_config: Option<Configs>,
    /// What was there before something else was put over it. Nothing if the
    /// line wasn't there.
    own_options: BTreeMap<String, Option<String>>,
    own_config: Configs,
}

struct Target {
    pack: Pack,
    folder: PathBuf,
    record: Record,
    /// When it was last played or changed.
    used: SystemTime,
}

impl Store {
    fn shared(&self) -> Result<Shared> {
        Ok(read(&self.beside.join(SHARED))?.unwrap_or_default())
    }

    fn save_shared(&self, shared: &Shared) -> Result<()> {
        write(&self.beside.join(SHARED), &serde_json::to_vec(shared)?)
    }

    pub fn sharing_choices(&self) -> Result<SharingChoices> {
        Ok(self.shared()?.choices)
    }

    pub(super) fn shares_options(&self, id: &str) -> Result<bool> {
        let choices = self.sharing_choices()?;
        Ok(choices.options && !choices.excluded.contains(id))
    }

    /// Saves the choices and shares right away. `from` is the pack whose options
    /// the others get when sharing them is switched on.
    pub fn choose_sharing(
        &self,
        choices: SharingChoices,
        from: Option<&str>,
    ) -> Result<SharingReport> {
        let mut shared = self.shared()?;
        let start = choices.options && !shared.choices.options;
        let options_off = !choices.options;
        let mods_off = !choices.mods;
        if options_off {
            shared.options.clear();
            shared.version = 0;
        }
        if mods_off {
            shared.config.clear();
        }
        // What happens while a pack or a part is left out isn't the player's
        // wish for the others, so it isn't compared with later.
        for pack in self.list()?.packs {
            let folder = self.folder(&pack.id)?;
            let mut record = record(&folder)?;
            let out = choices.excluded.contains(&pack.id);
            let had = (record.options.is_some(), record.config.is_some());
            if (out || options_off) && record.options.is_some() {
                record.left_options = record.options.take();
            }
            if (out || mods_off) && record.config.is_some() {
                record.left_config = record.config.take();
            }
            if had != (record.options.is_some(), record.config.is_some()) {
                save_record(&folder, &record)?;
            }
        }
        shared.asked |= choices.options || choices.mods;
        shared.choices = choices;
        if start && let Some(from) = from {
            let text = read_bytes(&self.game_folder(from)?.join(OPTIONS))?.unwrap_or_default();
            let (options, version) = players(&String::from_utf8_lossy(&text)).ok_or_else(|| {
                Error::msg("That pack has no options yet. Play it once, then try again.")
            })?;
            shared.options = options
                .into_iter()
                .filter(|(name, _)| shareable(name, version))
                .map(|(name, value)| {
                    let value = spelled(&name, &value, u32::MAX);
                    (name, value)
                })
                .collect();
            shared.version = version;
        }
        self.save_shared(&shared)?;
        self.share_settings()
    }

    /// The packs whose options all can get, when it is time to ask the player
    /// about that: once, when there are two packs or more. The one that was
    /// played last comes first. Nothing when it isn't time.
    pub fn sharing_offer(&self) -> Result<Vec<String>> {
        let shared = self.shared()?;
        if shared.asked || shared.choices.options || shared.choices.mods {
            return Ok(Vec::new());
        }
        let packs = self.list()?.packs;
        if packs.len() < 2 {
            return Ok(Vec::new());
        }
        let mut found = Vec::new();
        for pack in packs {
            let game = self.game_folder(&pack.id)?;
            if let Some((_, version)) = options_of(&game) {
                // A pack that was never played may only have what its maker chose.
                let played = modified(&game.join("logs").join("latest.log"));
                let written = modified(&game.join(OPTIONS));
                found.push((named_keys(version), played, written, pack.id));
            }
        }
        found.sort_by(|a, b| b.cmp(a));
        Ok(found.into_iter().map(|(_, _, _, id)| id).collect())
    }

    /// The player doesn't want to be asked again.
    pub fn decline_sharing(&self) -> Result<()> {
        let mut shared = self.shared()?;
        shared.asked = true;
        self.save_shared(&shared)
    }

    /// A copy of a pack that keeps its own settings keeps them too.
    pub(super) fn keep_out_as(&self, original: &str, copy: &str) -> Result<()> {
        let mut shared = self.shared()?;
        if shared.choices.excluded.contains(original) {
            shared.choices.excluded.insert(copy.to_owned());
            self.save_shared(&shared)?;
        }
        Ok(())
    }

    /// Takes what the player changed since last time, and gives it to the other
    /// packs. A pack whose game runs is left alone.
    pub fn share_settings(&self) -> Result<SharingReport> {
        let mut shared = self.shared()?;
        let choices = shared.choices.clone();
        let mut report = SharingReport::default();
        if !choices.options && !choices.mods {
            return Ok(report);
        }
        let running = playing();
        let mut targets = Vec::new();
        for pack in self.list()?.packs {
            if choices.excluded.contains(&pack.id) {
                continue;
            }
            report.packs += 1;
            let ready = self.ready(&pack.id);
            let found = ready.and_then(|folder| Ok((record(&folder)?, folder)));
            let Ok((record, folder)) = found else {
                report.skipped.push(pack.name);
                continue;
            };
            if running.contains(&pack.id) {
                report.skipped.push(pack.name);
                continue;
            }
            let game = folder.join("files");
            let used = [game.join(OPTIONS), game.join("logs").join("latest.log")]
                .iter()
                .filter_map(|file| modified(file))
                .max()
                .unwrap_or(UNIX_EPOCH);
            targets.push(Target {
                pack,
                folder,
                record,
                used,
            });
        }
        // The one used last has the last word.
        targets.sort_by_key(|target| target.used);

        for target in &mut targets {
            let record = &mut target.record;
            // Adding a mod leaves the settings of the others alone. Another
            // version of one may not.
            let made_for = format!("{} {}", target.pack.minecraft, target.pack.version);
            let mods = mods_of(&target.pack);
            if !record.made_for.is_empty()
                && (record.made_for != made_for || !record.mods_had.is_subset(&mods))
            {
                record.changed_at = Some(seconds(SystemTime::now()));
            }
            record.made_for = made_for;
            record.mods_had = mods;
            let game = target.folder.join("files");
            if choices.options
                && let Some(before) = &record.options
                && let Some((now, version)) = whole_options_of(&game)
                && let Some(converted) = converted(&record.options_from, &target.pack, version)
            {
                for (name, value) in now {
                    // A game that rewrites the file as its own version may write
                    // some things another way. That isn't the player.
                    let changed = before
                        .get(&name)
                        .is_some_and(|old| *old != value && (!converted || same_form(old, &value)));
                    if !changed || !shareable(&name, version) {
                        continue;
                    }
                    // An older game mustn't bring back how it used to be written.
                    let outdated = version < shared.version
                        && (shared.options.get(&name)).is_some_and(|s| !same_form(s, &value));
                    if !outdated {
                        let value = spelled(&name, &value, u32::MAX);
                        shared.options.insert(name, value);
                        shared.version = shared.version.max(version);
                    }
                }
            }
            if choices.mods
                && record.changed_at.is_none()
                && let Some(before) = &record.config
            {
                for (path, now) in configs(&game) {
                    let Some(before) = before.get(&path) else {
                        continue;
                    };
                    for (name, value) in now {
                        if before.get(&name).is_some_and(|old| !same(old, &value)) {
                            shared
                                .config
                                .entry(path.clone())
                                .or_default()
                                .insert(name, value);
                        }
                    }
                }
            }
        }
        // What no pack has given yet, from the one used last.
        if choices.options {
            for target in targets.iter().rev() {
                if let Some((now, version)) = whole_options_of(&target.folder.join("files")) {
                    for (name, value) in now {
                        if shareable(&name, version) {
                            let value = spelled(&name, &value, u32::MAX);
                            shared.options.entry(name).or_insert(value);
                        }
                    }
                    shared.version = shared.version.max(version);
                }
            }
        }
        // Kept first, so that a change isn't lost when a pack can't be written.
        self.save_shared(&shared)?;

        for target in targets {
            let name = target.pack.name.clone();
            if give(&shared, target).is_err() {
                report.skipped.push(name);
            }
        }
        Ok(report)
    }

    pub fn pack_sharing(&self, id: &str) -> Result<PackSharing> {
        let folder = self.folder(id)?;
        let choices = self.sharing_choices()?;
        let record = record(&folder)?;
        Ok(PackSharing {
            on: choices.options || choices.mods,
            included: !choices.excluded.contains(id),
            // Lines that were only added don't count.
            replaced: record.own_options.values().any(Option::is_some)
                || !record.own_config.is_empty(),
        })
    }

    /// Puts back what this pack had before sharing replaced it, and leaves it out
    /// from now on. Everything else in its files stays.
    pub fn put_back_own_settings(&self, id: &str) -> Result<()> {
        let folder = self.ready(id)?;
        if playing().iter().any(|running| running == id) {
            return Err(Error::msg("Close this pack's game first"));
        }
        let record = record(&folder)?;
        let game = folder.join("files");
        // First out, so that nothing is shared over it again.
        let mut shared = self.shared()?;
        shared.choices.excluded.insert(id.to_owned());
        self.save_shared(&shared)?;

        let file = game.join(OPTIONS);
        if let Some(bytes) = read_bytes(&file)?
            && !record.own_options.is_empty()
        {
            write(&file, &with_lines(&bytes, &record.own_options))?;
        }
        for (path, own) in &record.own_config {
            if let Some((format, text)) = config_text(&game, path) {
                let (after, _) = changed(format, text.clone(), own);
                if after != text {
                    write(&game.join(CONFIG).join(path), after.as_bytes())?;
                }
            }
        }
        save_record(&folder, &Record::default())
    }
}

/// Puts the shared settings into one pack and remembers how it was left.
fn give(shared: &Shared, target: Target) -> Result<()> {
    let Target {
        pack,
        folder,
        mut record,
        ..
    } = target;
    let game = folder.join("files");
    let mut writes: Vec<(PathBuf, Vec<u8>)> = Vec::new();

    let mut options = None;
    if shared.choices.options && !shared.options.is_empty() {
        let file = game.join(OPTIONS);
        // A game that was ended while saving can leave a file without settings.
        // It gets them back before the game fills in its defaults.
        let bytes = read_bytes(&file)?.filter(|b| has_settings(b));
        let now = bytes
            .as_ref()
            .and_then(|b| players(&String::from_utf8_lossy(b)));
        // A pack maker may list a few options without the line that says which
        // game wrote them.
        let unversioned = now.is_none() && bytes.as_deref().is_some_and(is_unversioned);
        let (bytes, now) = match bytes {
            Some(bytes) if unversioned => {
                let version = shared
                    .version
                    .min(crate::game_options::data_version(&pack.minecraft));
                let mut text = format!("version:{version}\n").into_bytes();
                text.extend_from_slice(&bytes);
                let now = players(&String::from_utf8_lossy(&text));
                (Some(text), now)
            }
            bytes => (bytes, now),
        };
        let new = match (&bytes, &now) {
            // A pack that wasn't played yet. The game fills in the rest.
            (None, _) => {
                let mut text = format!("version:{}\n", shared.version);
                let game = crate::game_options::data_version(&pack.minecraft);
                for (name, value) in &shared.options {
                    text += &format!("{name}:{}\n", spelled(name, value, game));
                }
                let new = crate::game_options::share(&text, None, &pack.minecraft, pack.loader)
                    .ok_or_else(|| Error::msg("Those options can't be read"))?;
                // Nothing of the pack's own is replaced, so there is nothing to put back.
                Some(new.text.into_bytes())
            }
            (Some(bytes), Some((now, version))) => {
                let mut changes = BTreeMap::new();
                for (name, value) in &shared.options {
                    let value = &spelled(name, value, *version);
                    let old = now.get(name);
                    // A pack maker's file may only list a few options. The same
                    // version of the game knows the rest too.
                    let missing = old.is_none() && (*version == shared.version || unversioned);
                    if old != Some(value)
                        && (missing && !name.starts_with("key_")
                            || takes(name, value, old.map(String::as_str), *version, pack.loader))
                    {
                        // The first value that was replaced is the pack's own, until something
                        // else than sharing puts another there, such as an update.
                        let last = record.options.as_ref().or(record.left_options.as_ref());
                        let written = last.and_then(|o| o.get(name));
                        let outside = written.is_some() && written != old;
                        if outside || !record.own_options.contains_key(name) {
                            record.own_options.insert(name.clone(), old.cloned());
                        }
                        changes.insert(name.clone(), Some(value.clone()));
                    }
                }
                (!changes.is_empty() || unversioned).then(|| with_lines(bytes, &changes))
            }
            // Not written by the game, so it stays as it is.
            _ => None,
        };
        let after = new.as_deref().or(bytes.as_deref());
        options = after.and_then(|b| players(&String::from_utf8_lossy(b)).map(|(l, _)| l));
        if let Some(new) = new {
            writes.push((file, new));
        }
    }

    if let Some((_, version)) =
        options_of_text(writes.first().map(|(_, b)| b.as_slice())).or_else(|| options_of(&game))
    {
        record.options_from = written_by(&pack, version);
    }

    let mut config = None;
    if shared.choices.mods {
        let mut all = configs(&game);
        for (path, wanted) in &shared.config {
            let Some((format, text)) = config_text(&game, path) else {
                continue;
            };
            let (after, replaced) = changed(format, text.clone(), wanted);
            for (name, old) in replaced {
                let last = record.config.as_ref().or(record.left_config.as_ref());
                let written = last.and_then(|c| c.get(path)?.get(&name));
                let outside = written.is_some_and(|written| !same(written, &old));
                let own = record.own_config.entry(path.clone()).or_default();
                if outside || !own.contains_key(&name) {
                    own.insert(name, old);
                }
            }
            if after != text {
                all.insert(path.clone(), values(format, &after));
                writes.push((game.join(CONFIG).join(path), after.into_bytes()));
            }
        }
        config = Some(all);
    }

    // The way back is saved before anything changes.
    if !writes.is_empty() {
        save_record(&folder, &record)?;
    }
    for (file, bytes) in writes {
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }
        write(&file, &bytes)?;
    }
    if options.is_some() {
        record.left_options = None;
    }
    if config.is_some() {
        record.left_config = None;
    }
    record.options = options;
    record.config = config;
    // The game has run with these mods now, so from here on the player changes things.
    if record.changed_at.is_some_and(|since| {
        modified(&game.join("logs").join("latest.log")).is_some_and(|log| seconds(log) > since)
    }) {
        record.changed_at = None;
    }
    save_record(&folder, &record)
}

/// The text with these values where it has the setting, and what each had before.
/// A setting that the file doesn't have, or can't take the value, stays.
fn changed(
    format: Format,
    mut text: String,
    wanted: &BTreeMap<String, ConfigValue>,
) -> (String, Vec<(String, ConfigValue)>) {
    let mut replaced = Vec::new();
    for (name, value) in wanted {
        let found = format.read(&text);
        let setting = found.settings.iter().find(|s| key(&s.name) == *name);
        if let Some(setting) = setting
            && !same(&setting.value, value)
            && let Ok(after) = format.change(&text, setting, value)
        {
            replaced.push((name.clone(), setting.value.clone()));
            text = after;
        }
    }
    (text, replaced)
}

/// `1.0` and `1` are the same number.
fn same(a: &ConfigValue, b: &ConfigValue) -> bool {
    match (a, b) {
        (ConfigValue::Number(a), ConfigValue::Number(b)) => {
            a == b || a.parse::<f64>().ok() == b.parse::<f64>().ok()
        }
        _ => a == b,
    }
}

fn key(name: &[String]) -> String {
    serde_json::json!(name).to_string()
}

/// The settings that can be shared. Numbers that mods keep for themselves, such as
/// the version of a file, aren't the player's.
fn values(format: Format, text: &str) -> BTreeMap<String, ConfigValue> {
    let found = format.read(text).settings;
    if found.len() > MAX_SETTINGS {
        return BTreeMap::new();
    }
    let players = found.into_iter().filter(|setting| {
        let name = setting.name.last().map(|n| n.to_lowercase());
        name.is_some_and(|n| {
            !n.contains("version") && !n.contains("timestamp") && !n.starts_with("last")
        })
    });
    players.map(|s| (key(&s.name), s.value)).collect()
}

fn config_text(game: &Path, path: &str) -> Option<(Format, String)> {
    let format = Format::of(path)?;
    let file = game.join(CONFIG).join(path);
    let small = fs::metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= MAX_BYTES);
    let text = small.then(|| fs::read_to_string(file).ok()).flatten()?;
    Some((format, text))
}

/// Every setting in a pack's mod files. Those for a server decide how a world
/// plays, so they stay with their pack.
fn configs(game: &Path) -> Configs {
    let config = game.join(CONFIG);
    let entries = WalkDir::new(&config).into_iter().flatten();
    let found = entries.filter_map(|entry| {
        let relative = entry.path().strip_prefix(&config).ok()?;
        let path = relative.to_string_lossy().replace('\\', "/");
        let lower = path.to_lowercase();
        let server = lower.contains("-server.") || lower.starts_with("server");
        let (format, text) = config_text(game, &path).filter(|_| !server)?;
        let values = values(format, &text);
        (!values.is_empty()).then_some((path, values))
    });
    found.collect()
}

/// Keys that are numbers, from before Minecraft 1.13, can't be given to others.
fn shareable(name: &str, version: u32) -> bool {
    !name.starts_with("key_") || named_keys(version)
}

fn written_by(pack: &Pack, version: u32) -> String {
    format!("{version} {} {}", pack.minecraft, pack.version)
}

fn options_of_text(bytes: Option<&[u8]>) -> Option<(BTreeMap<String, String>, u32)> {
    players(&String::from_utf8_lossy(bytes?))
}

fn options_of(game: &Path) -> Option<(BTreeMap<String, String>, u32)> {
    let bytes = read_bytes(&game.join(OPTIONS)).ok().flatten()?;
    players(&String::from_utf8_lossy(&bytes))
}

fn mods_of(pack: &Pack) -> BTreeSet<String> {
    let mods = pack.files.iter().filter(|f| f.path.starts_with("mods/"));
    mods.map(|f| f.sha1.clone()).collect()
}

/// Whether the options can be compared with how they were left, and if so,
/// whether the game has rewritten them as another version since then.
fn converted(left_by: &str, pack: &Pack, version: u32) -> Option<bool> {
    if left_by == written_by(pack, version) {
        return Some(false);
    }
    // The same Minecraft and modpack, so only the game's own version number.
    let before: u32 = left_by.split(' ').next()?.parse().ok()?;
    let same_pack = left_by == written_by(pack, before);
    (same_pack && named_keys(before) == named_keys(version)).then_some(true)
}

/// Without a last line that was only half written, by a game that was ended.
fn whole_options_of(game: &Path) -> Option<(BTreeMap<String, String>, u32)> {
    let bytes = read_bytes(&game.join(OPTIONS)).ok().flatten()?;
    let end = bytes.iter().rposition(|b| *b == b'\n')?;
    players(&String::from_utf8_lossy(&bytes[..=end]))
}

fn has_settings(options: &[u8]) -> bool {
    let text = String::from_utf8_lossy(options);
    let set = |line: &str| line.contains(':') && !line.starts_with("version:");
    text.lines().any(set)
}

/// Settings without the line that says which version wrote them, and not from
/// before versions, when keys were numbers.
fn is_unversioned(options: &[u8]) -> bool {
    let text = String::from_utf8_lossy(options);
    !text.contains('\0')
        && text.lines().any(|line| line.contains(':'))
        && !text.lines().any(|line| line.starts_with("version:"))
}

/// Forgets how a pack's mod settings were left, after an older copy of them was
/// put back. What is different then isn't a change to hand to other packs.
pub(super) fn forget_config(folder: &Path) -> Result<()> {
    let mut record = record(folder)?;
    record.config = None;
    record.left_config = None;
    save_record(folder, &record)
}

fn modified(file: &Path) -> Option<SystemTime> {
    fs::metadata(file).ok()?.modified().ok()
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |t| t.as_secs())
}

/// One that is damaged is refused, because it may hold the only copy of what a
/// pack had.
fn record(folder: &Path) -> Result<Record> {
    Ok(read(&folder.join(RECORD))?.unwrap_or_default())
}

fn save_record(folder: &Path, record: &Record) -> Result<()> {
    write(&folder.join(RECORD), &serde_json::to_vec(record)?)
}
