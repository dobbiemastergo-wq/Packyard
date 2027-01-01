//! Explains the last crash of a pack, and which fix fits. It only says that a mod
//! did it when the mod loader or the crash itself names that mod.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use super::{
    Snapshot, Store,
    culprit::{SAME_CRASH_SECONDS, is_searching},
    last_run::{
        MAX_SUSPECTS, blamed, changed_in, how_it_ended, java_crash_details, newest, read_text, tail,
    },
    mod_settings::settings_of,
    read_pack,
    settings::{SETTINGS, read, write},
    updates::mods_in,
};
use crate::{
    Api, MemoryAdvice, Pack, PackFile, Related, Result,
    crash::{Ending, Trouble, clues, core_of, java_trouble, named, reached_menu, summary, trouble},
    game::playing,
    jar,
    kind::OFF,
    paths::safe_relative,
    privacy::clean,
    resolve::required,
    rules::{Problem, Setup},
};

/// Next to the folder of all packs.
const EXPLAIN: &str = "crashes.json";
/// In a pack's folder: the last crash that the player has seen enough of.
const SEEN: &str = "crash-seen.json";
/// How much memory to add at a time, in GB.
const MORE_MEMORY: u32 = 2;

#[derive(Serialize, Deserialize)]
struct Settings {
    explain: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CrashMod {
    /// Its place in the pack.
    pub path: String,
    pub title: String,
    /// Whether the last update changed it.
    pub updated: bool,
}

/// What most likely went wrong.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Cause {
    /// The game used up the memory it may use. Both in GB.
    Memory {
        now: u32,
        more: Option<u32>,
    },
    /// The whole PC was out of memory.
    PcMemory,
    /// The Java that was used is too old.
    Java,
    /// The graphics driver.
    Graphics,
    /// Something in the pack needs a mod that isn't there or is off.
    Missing {
        text: String,
        /// The mod's id, and the path of the file that needs it.
        id: String,
        by: String,
        /// The missing mod, if it is only switched off.
        off: Option<CrashMod>,
    },
    /// Mods that don't fit together, or don't fit this game.
    Misfit {
        /// What doesn't fit. Empty when only the error says it.
        texts: Vec<String>,
        /// What can be switched off to solve the first one.
        off: Option<CrashMod>,
    },
    /// These are blamed by name, the most likely first.
    Mods {
        mods: Vec<CrashMod>,
    },
    /// These were busy when it went wrong, which doesn't say that they did it.
    Unsure {
        mods: Vec<CrashMod>,
    },
    /// Java itself crashed, and doesn't say why.
    JavaCrash,
    Unknown,
}

#[derive(Debug, Serialize)]
pub struct Crash {
    /// When it happened, in milliseconds since 1970.
    pub at: u64,
    /// Whether it got to the main menu first.
    pub reached_menu: bool,
    pub cause: Cause,
    /// The error itself, which is mostly useful for asking for help.
    pub details: String,
    /// Going back to this backup undoes the last update.
    pub undo: Option<Snapshot>,
    /// The mod that couldn't read its settings, which can be reset.
    pub reset: Option<CrashMod>,
}

impl Store {
    fn explain_file(&self) -> PathBuf {
        self.beside.join(EXPLAIN)
    }

    /// Whether the player wants crashes explained.
    pub fn explains_crashes(&self) -> Result<bool> {
        let settings: Option<Settings> = read(&self.explain_file())?;
        Ok(settings.is_none_or(|s| s.explain))
    }

    pub fn explain_crashes(&self, explain: bool) -> Result<()> {
        write(
            &self.explain_file(),
            &serde_json::to_vec(&Settings { explain })?,
        )
    }

    /// Don't explain this crash any more.
    pub fn dismiss_crash(&self, id: &str, at: u64) -> Result<()> {
        dismiss(&self.folder(id)?, UNIX_EPOCH + Duration::from_millis(at))
    }

    /// Explains how the last game crashed. Nothing if it didn't, or if the pack was
    /// changed since then.
    pub fn last_crash(&self, id: &str) -> Result<Option<Crash>> {
        let folder = self.folder(id)?;
        if !self.explains_crashes()? || is_searching(&folder) || playing().iter().any(|p| p == id) {
            return Ok(None);
        }
        let game = folder.join("files");
        let log = game.join("logs").join("latest.log");
        let ended = time_of(&log);
        let java = newest(&game, "hs_err_pid", ".log", around(ended));
        let Some(at) = java.as_deref().and_then(time_of).max(ended) else {
            return Ok(None);
        };
        let seen: Option<u64> = read(&folder.join(SEEN)).unwrap_or_default();
        if seen.is_some_and(|seen| millis(at) <= seen) {
            return Ok(None);
        }
        let log = match ended {
            Some(_) => read_text(&log)?,
            None => String::new(),
        };
        let crashed = how_it_ended(&game, &log) == Ending::Crashed;
        if !crashed && java.is_none() {
            return Ok(None);
        }

        let pack = read_pack(&folder)?;
        let changed = |file: &Path| time_of(file).is_some_and(|time| time > at);
        let pack_changed = changed(&folder.join("pack.json"));
        let settings_changed = changed(&folder.join(SETTINGS)) || changed(&self.defaults_file());
        let undo = self.before_last_update(id, &folder)?;
        let undo = undo.filter(|b| u64::try_from(b.created).unwrap_or(0) * 1000 <= millis(at));
        let mut crash = Crash {
            at: millis(at),
            reached_menu: reached_menu(&log),
            cause: Cause::Unknown,
            details: String::new(),
            undo,
            reset: None,
        };
        if let Some(java) = java.filter(|_| !crashed) {
            // Java stopped so suddenly that the game couldn't write anything itself.
            crash.cause = match java_trouble(&read_text(&java)?) {
                Some(Trouble::Graphics) => Cause::Graphics,
                Some(_) => Cause::PcMemory,
                None => Cause::JavaCrash,
            };
            crash.details = java_crash_details();
            return Ok((!pack_changed && !settings_changed).then_some(crash));
        }

        let reports = game.join("crash-reports");
        let text = match newest(&reports, "crash-", ".txt", around(ended)) {
            Some(path) => core_of(&read_text(&path)?).to_owned(),
            None => tail(&log),
        };
        crash.details = clean(&summary(&text));
        let trouble = trouble(&text).or_else(|| trouble(&tail(&log)));
        let about = About {
            pack: &pack,
            game: &game,
            changes: crash.undo.as_ref().map_or(&[], |b| &b.changes),
        };
        crash.cause = match trouble {
            Some(Trouble::Memory) => {
                let (now, most) = (self.memory(id)?, MemoryAdvice::for_this_pc().most);
                let more = Some((now + MORE_MEMORY).min(most)).filter(|more| *more > now);
                Cause::Memory { now, more }
            }
            Some(Trouble::PcMemory) => Cause::PcMemory,
            Some(Trouble::Java) => Cause::Java,
            Some(Trouble::Graphics) => Cause::Graphics,
            Some(Trouble::Refused) => {
                let problems = about.problems()?;
                // One change can leave other problems that also stop the game.
                if pack_changed && problems.is_empty() {
                    return Ok(None);
                }
                crash.cause = about.misfit(&problems)?;
                return Ok(Some(crash));
            }
            None => about.mods(&text)?,
        };
        if let Cause::Mods { mods } | Cause::Unsure { mods } = &crash.cause
            && unreadable_settings(&text)
        {
            let has = |m: &&CrashMod| !settings_of(&pack, &game, &m.path).is_empty();
            crash.reset = mods.first().filter(has).cloned();
        }
        let outdated = match crash.cause {
            Cause::Memory { .. } | Cause::PcMemory | Cause::Java | Cause::Graphics => {
                pack_changed || settings_changed
            }
            _ => pack_changed,
        };
        Ok((!outdated).then_some(crash))
    }

    /// The project on Modrinth of a mod that is missing. `by` is the file that needs
    /// it. Nothing if it isn't certain which project that is.
    pub async fn missing_mod(
        &self,
        api: &Api,
        id: &str,
        by: &str,
        missing: &str,
    ) -> Result<Option<Related>> {
        let pack = self.get(id)?;
        let has = |project: &String| {
            let mut all = pack.files.iter().filter_map(|f| f.project_id.as_ref());
            all.any(|p| p == project)
        };
        let owner = pack.files.iter().find(|f| f.path == by);
        let needed = owner.into_iter().flat_map(|f| required(&f.dependencies));
        let mut wanted: Vec<String> = needed.filter_map(|d| d.project_id.clone()).collect();
        wanted.retain(|project| !has(project));
        let found = match wanted.is_empty() {
            true => Default::default(),
            false => api.projects(&wanted).await?,
        };
        let is_it = |name: &str| plain(name) == plain(missing);
        let mut all: Vec<_> = found.into_values().collect();
        let at = all
            .iter()
            .position(|p| is_it(&p.title) || p.slug.as_deref().is_some_and(is_it));
        let name = match at.or((all.len() == 1).then_some(0)) {
            Some(at) => all.swap_remove(at).id,
            // Many mods have the same name there as in the game. Slugs only have
            // these characters.
            None if missing
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) =>
            {
                missing.replace('_', "-")
            }
            None => return Ok(None),
        };
        let related = api.find_project(&name).await?;
        Ok(related.filter(|r| !has(&r.id)))
    }
}

/// Whether the error is about a settings file that a mod can't make sense of.
fn unreadable_settings(text: &str) -> bool {
    let has = |all: &[&str]| all.iter().any(|t| text.contains(t));
    let parsing = has(&["JsonSyntaxException", "MalformedJsonException"]);
    has(&[
        "ConfigSerializer",
        "Invalid value on line",
        "nightconfig.core.io.ParsingException",
        "ConfigLoadingException",
    ]) || (parsing && text.to_lowercase().contains("config"))
}

/// `cloth-config` and `Cloth Config` are the same.
fn plain(name: &str) -> String {
    let letters = name.chars().filter(char::is_ascii_alphanumeric);
    letters.collect::<String>().to_lowercase()
}

/// Leaves out crashes until this moment.
pub(super) fn dismiss(folder: &Path, until: SystemTime) -> Result<()> {
    write(&folder.join(SEEN), &serde_json::to_vec(&millis(until))?)
}

fn millis(time: SystemTime) -> u64 {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    since.as_millis().try_into().unwrap_or(u64::MAX)
}

fn time_of(file: &Path) -> Option<SystemTime> {
    fs::metadata(file).and_then(|m| m.modified()).ok()
}

/// From when files belong to a game that ended at this time.
fn around(ended: Option<SystemTime>) -> SystemTime {
    let start = ended.and_then(|t| t.checked_sub(Duration::from_secs(SAME_CRASH_SECONDS)));
    start.unwrap_or(UNIX_EPOCH)
}

/// The pack that crashed.
struct About<'a> {
    pack: &'a Pack,
    game: &'a Path,
    changes: &'a [super::Change],
}

impl About<'_> {
    fn crash_mod(&self, file: &PackFile) -> CrashMod {
        CrashMod {
            path: file.path.clone(),
            title: file.title.clone(),
            updated: changed_in(self.changes, file),
        }
    }

    fn mods(&self, text: &str) -> Result<Cause> {
        let blamed = blamed(self.pack, self.game, &clues(text))?;
        let named = named(text).len();
        let by_name = blamed.iter().filter(|(at, _)| *at < named).count();
        let count = if by_name > 0 { by_name } else { blamed.len() };
        let mods: Vec<CrashMod> = blamed
            .iter()
            .take(count.min(MAX_SUSPECTS))
            .map(|(_, file)| self.crash_mod(file))
            .collect();
        Ok(match (by_name, mods.is_empty()) {
            (_, true) => Cause::Unknown,
            (0, _) => Cause::Unsure { mods },
            _ => Cause::Mods { mods },
        })
    }

    /// Why the game can't start with the mods that are in the folder now. Missing
    /// mods come first, because those are the easiest to solve.
    fn problems(&self) -> Result<Vec<Problem>> {
        let setup = Setup {
            minecraft: &self.pack.minecraft,
            loader: self.pack.loader,
            loader_version: &self.pack.loader_version,
            installed: mods_in(self.pack, self.game)?,
        };
        let mut problems = setup.problems();
        problems.retain(|p| p.fatal);
        problems.sort_by_key(|p| !p.is_missing());
        Ok(problems)
    }

    fn misfit(&self, problems: &[Problem]) -> Result<Cause> {
        // The rules are mostly used for packs that don't exist yet.
        let text = |p: &Problem| p.text.replace("This pack would have", "This pack has");
        let Some(first) = problems.first() else {
            return Ok(Cause::Misfit {
                texts: Vec::new(),
                off: None,
            });
        };
        if first.is_missing() {
            return Ok(Cause::Missing {
                text: text(first),
                id: first.id.target.clone(),
                by: first.by.clone(),
                off: self.switched_off(&first.id.target)?,
            });
        }
        let owner = self.pack.files.iter().find(|f| f.path == first.by);
        Ok(Cause::Misfit {
            texts: problems.iter().take(MAX_SUSPECTS).map(text).collect(),
            off: owner.map(|f| self.crash_mod(f)),
        })
    }

    /// The mod with this id, if it is in the pack but off.
    fn switched_off(&self, id: &str) -> Result<Option<CrashMod>> {
        for file in self.pack.files.iter().filter(|f| f.path.ends_with(OFF)) {
            let path = self.game.join(safe_relative(&file.path)?);
            let mods = jar::read(&path, self.pack.loader).unwrap_or_default();
            if mods.iter().any(|m| !m.nested && m.answers_to(id)) {
                return Ok(Some(self.crash_mod(file)));
            }
        }
        Ok(None)
    }
}
