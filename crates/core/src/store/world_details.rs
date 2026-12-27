//! What there is to know about a world: its seed, its rules and what the player
//! achieved in it.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::Serialize;
use serde_json::Value;
use time::{Date, Month, PrimitiveDateTime, Time, UtcOffset};

use super::{Store, worlds::existing};
use crate::{
    AdvancementTab, Result,
    advancements::{Finished, GameTexts},
    nbt::Nbt,
};

pub(super) const DIFFICULTIES: [&str; 4] = ["Peaceful", "Easy", "Normal", "Hard"];
/// Far more than a real list of finished advancements has.
const MAX_PROGRESS_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Serialize)]
pub struct WorldDetails {
    /// As text, because it can be larger than what the window can count to.
    pub seed: Option<String>,
    pub difficulty: Option<&'static str>,
    /// Its difficulty can't change.
    pub hardcore: bool,
    /// Whether commands are allowed.
    pub cheats: Option<bool>,
    pub rules: Vec<WorldRule>,
    pub advancements: Vec<AdvancementTab>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct WorldRule {
    /// What the game calls it.
    pub id: String,
    pub name: String,
    /// `true`, `false` or a number.
    pub value: String,
}

impl Store {
    /// `minecraft` is the game's own file, which has the names of everything. The
    /// official launcher downloads it when the pack is first played.
    pub fn world_details(&self, id: &str, world: &str, minecraft: &Path) -> Result<WorldDetails> {
        let game = self.game_folder(id)?;
        let world = existing(&self.folder(id)?, world)?;
        let mut texts = GameTexts::default();
        texts.add(minecraft);
        for file in files_in(&game.join("mods"), "jar") {
            texts.add(&file);
        }
        for file in files_in(&world.join("datapacks"), "zip") {
            texts.add(&file);
        }

        let level = Nbt::read(&world.join("level.dat"));
        let level = level.or_else(|| Nbt::read(&world.join("level.dat_old")));
        let data = level.as_ref().and_then(|l| l.get("Data"));
        Ok(WorldDetails {
            seed: seed(data, &world).map(|seed| seed.to_string()),
            difficulty: data.and_then(difficulty),
            hardcore: data.is_some_and(|d| {
                let new = d.get("difficulty_settings");
                d.is_true("hardcore") || new.is_some_and(|new| new.is_true("hardcore"))
            }),
            cheats: data.and_then(|d| Some(d.number("allowCommands")? != 0)),
            rules: rules(data, &world, &texts),
            advancements: texts.tabs(&finished(&world)),
        })
    }
}

fn files_in(folder: &Path, ending: &str) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut all: Vec<_> = entries
        .map(|entry| entry.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case(ending))
        })
        .collect();
    all.sort();
    all
}

/// Since Minecraft 26.1, some parts of `level.dat` have a file of their own.
pub(super) fn part(world: &Path, name: &str) -> Option<Nbt> {
    Nbt::read(&part_file(world, name))?.get("data").cloned()
}

pub(super) fn part_file(world: &Path, name: &str) -> PathBuf {
    world.join("data/minecraft").join(format!("{name}.dat"))
}

pub(super) fn seed(data: Option<&Nbt>, world: &Path) -> Option<i64> {
    data.and_then(|d| d.get("WorldGenSettings")?.number("seed"))
        // Before Minecraft 1.16.
        .or_else(|| data?.number("RandomSeed"))
        .or_else(|| part(world, "world_gen_settings")?.number("seed"))
}

fn difficulty(data: &Nbt) -> Option<&'static str> {
    // Minecraft 26.1 writes the name instead of a number.
    let name = data.get("difficulty_settings");
    if let Some(name) = name.and_then(|d| d.text("difficulty")) {
        return DIFFICULTIES
            .into_iter()
            .find(|d| d.eq_ignore_ascii_case(name));
    }
    let number = usize::try_from(data.number("Difficulty")?).ok()?;
    DIFFICULTIES.get(number).copied()
}

fn rules(data: Option<&Nbt>, world: &Path, texts: &GameTexts) -> Vec<WorldRule> {
    let in_level = |name| data.and_then(|d| d.get(name)).cloned();
    let found = in_level("GameRules")
        .or_else(|| in_level("game_rules"))
        .or_else(|| part(world, "game_rules"));
    let Some(Nbt::Compound(all)) = found else {
        return Vec::new();
    };
    let mut rules: Vec<_> = all
        .iter()
        .filter_map(|(id, value)| {
            let value = match value {
                Nbt::Text(text) => text.clone(),
                Nbt::Byte(yes) => (*yes != 0).to_string(),
                Nbt::Number(number) => number.to_string(),
                _ => return None,
            };
            let name = texts.name(&format!("gamerule.{}", id.replace(':', ".")));
            let name = name.map_or_else(|| words(id), str::to_owned);
            Some(WorldRule {
                id: id.clone(),
                name,
                value,
            })
        })
        .collect();
    rules.sort_by_key(|rule| rule.name.to_lowercase());
    rules
}

/// `Keep inventory` for `keepInventory` and `minecraft:keep_inventory`.
pub(super) fn words(id: &str) -> String {
    let id = id.rsplit(':').next().unwrap_or(id);
    let mut name = String::new();
    for c in id.chars() {
        match c {
            '_' => name.push(' '),
            _ if name.is_empty() => name.extend(c.to_uppercase()),
            _ if c.is_uppercase() => {
                name.push(' ');
                name.extend(c.to_lowercase());
            }
            _ => name.push(c),
        }
    }
    name
}

/// What was finished by whoever played this world last, which is nearly always
/// the player of this PC.
fn finished(world: &Path) -> Finished {
    let changed = |path: &PathBuf| fs::metadata(path).and_then(|m| m.modified()).ok();
    // The second one is since Minecraft 26.1.
    let players = ["advancements", "players/advancements"];
    let players = players
        .iter()
        .flat_map(|f| files_in(&world.join(f), "json"));
    let Some(newest) = players.max_by_key(changed) else {
        return Finished::new();
    };
    if fs::metadata(&newest).map_or(true, |m| m.len() > MAX_PROGRESS_BYTES) {
        return Finished::new();
    }
    let text = fs::read(newest).unwrap_or_default();
    let progress: Value = serde_json::from_slice(&text).unwrap_or_default();
    let all = progress.as_object().into_iter().flatten();
    all.filter(|(_, about)| about["done"] == true)
        .map(|(id, about)| {
            let criteria = about["criteria"].as_object().into_iter().flatten();
            let times = criteria.filter_map(|(_, time)| moment(time.as_str()?));
            (id.clone(), times.max())
        })
        .collect()
}

/// Reads a time such as `2026-12-24 10:03:01 +0100`.
fn moment(text: &str) -> Option<i64> {
    let mut parts = text.split(' ');
    let (date, time, offset) = (parts.next()?, parts.next()?, parts.next()?);
    let mut date = date.splitn(3, '-');
    let year = date.next()?.parse().ok()?;
    let month = Month::try_from(date.next()?.parse::<u8>().ok()?).ok()?;
    let date = Date::from_calendar_date(year, month, date.next()?.parse().ok()?).ok()?;
    let mut clock = time.splitn(3, ':').map(|n| n.parse::<u8>().ok());
    let mut next = || clock.next().flatten();
    let time = Time::from_hms(next()?, next()?, next()?).ok()?;
    let number: i16 = offset.parse().ok()?;
    let offset = UtcOffset::from_hms(
        i8::try_from(number / 100).ok()?,
        i8::try_from(number % 100).ok()?,
        0,
    );
    let moment = PrimitiveDateTime::new(date, time).assume_offset(offset.ok()?);
    Some(moment.unix_timestamp())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_times() {
        assert_eq!(moment("1970-01-02 01:00:00 +0100"), Some(24 * 60 * 60));
        assert_eq!(moment("1970-01-01 00:00:00 -0330"), Some(12_600));
        for bad in ["", "1970-01-01", "1970-13-01 00:00:00 +0000", "a b c"] {
            assert_eq!(moment(bad), None, "{bad}");
        }
    }

    #[test]
    fn makes_words_of_ids() {
        assert_eq!(words("keepInventory"), "Keep inventory");
        assert_eq!(words("minecraft:keep_inventory"), "Keep inventory");
    }
}
