//! Starting the game a few times with what a version change would make, before
//! anything changes. Some mods don't work together without saying so, and some
//! can't read their old settings. Only a start finds that. If it crashes, this
//! looks for what to blame by leaving things out, like Find the broken mod does.
//!
//! It all happens on a copy without worlds, and it stops at the main menu. No
//! world is loaded, because Minecraft then holds on to the mouse, also from a
//! desktop that nobody sees.

use std::{
    collections::BTreeSet,
    fs,
    path::Path,
    time::{Duration, Instant, SystemTime},
};

use serde::Serialize;
use tokio::sync::Mutex;
use walkdir::WalkDir;

use super::settings::java_left_behind;
use super::{
    Store,
    culprit::{active_mods, copy_folder},
    last_run::{blamed, how_it_ended, newest, read_text, tail},
};
use crate::{
    Answer, Api, LaunchOptions, Launcher, Loader, Pack, Progress, Result,
    crash::{Ending, clues, core_of, reached_menu, summary},
    halving::{Line, Next, Outcome},
    jar, privacy,
};

const CONFIG: &str = "config";
const MODS: &str = "mods";
/// Enough to narrow down one cause among hundreds. More would take too long.
const MOST_STARTS: usize = 24;
const MOST_SUSPECTS: usize = 3;
/// How many mods that a crash names one after another are switched off together.
const MOST_KEPT: usize = 8;
const MOST_NAMED_STARTS: usize = MOST_STARTS / 2;
/// A large pack can take minutes to load.
const LONGEST: Duration = Duration::from_secs(8 * 60);
/// What goes wrong right after loading does so sooner than this.
const SETTLE: Duration = Duration::from_secs(12);
/// A game that says nothing for this long before it got anywhere is stuck on an
/// error, often in a window of its own.
const SILENT: Duration = Duration::from_secs(180);

/// How one start went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Went {
    /// It got to the main menu.
    Started,
    /// The core of the crash report, or the end of the log.
    Crashed(String),
    /// Neither, after a long time.
    Stuck,
}

/// Starts the game in a folder and says how that went.
pub(super) trait Starter {
    fn start(&mut self, game: &Path) -> impl Future<Output = Result<Went>> + Send;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TestOutcome {
    /// As the check said.
    Starts,
    /// Only with the changes that are named.
    StartsWithChanges,
    /// It crashes, and this found nothing that helps.
    #[default]
    Crashes,
    /// It never finished loading.
    Unclear,
}

#[derive(Debug, Default, Serialize)]
pub struct TestReport {
    pub outcome: TestOutcome,
    /// Titles of the mods that have to be switched off.
    pub off: Vec<String>,
    /// Settings files that have to start over.
    pub settings: Vec<String>,
    /// What the first crash said.
    pub details: String,
    /// If nothing helped: the mods that the crashes named, in the order they did.
    pub broke: Vec<Broken>,
    /// How many times the game was started.
    pub tried: usize,
}

/// A mod that a crash named, and what that crash said.
#[derive(Debug, Clone, Serialize)]
pub struct Broken {
    pub title: String,
    pub reason: String,
}

/// What the search found, by path in the game folder.
#[derive(Debug, Default)]
pub(super) struct Found {
    pub report: TestReport,
    pub off: Vec<String>,
    pub reset: Vec<String>,
}

impl Store {
    /// Tries what the last check of a move found, by starting the game on a copy
    /// of the pack. What has to change for it to start is kept with the check.
    /// The pack itself isn't touched.
    #[expect(clippy::too_many_arguments)]
    pub async fn test_move(
        &self,
        api: &Api,
        id: &str,
        (minecraft, loader): (&str, Loader),
        launcher: &Launcher,
        turn: &Mutex<()>,
        say: &(dyn Fn(String) + Send + Sync),
        progress: Progress<'_>,
    ) -> Result<TestReport> {
        let folder = self.folder(id)?;
        let (mut plan, cache) = self.move_plan(id, &folder, minecraft, loader)?;
        plan.off.clear();
        plan.reset.clear();
        let mut options = self.launch_options(id)?;
        options.icon = None;
        if java_left_behind(&folder, &plan.before.minecraft, minecraft)?.is_some() {
            options.java = None;
        }

        say("Making a copy to try".into());
        let temp = self.temp()?;
        let game = temp.path.join("files");
        let mut after = plan.clone();
        self.make_changed(&folder, &mut after, &cache, &game, false, progress)
            .await?;
        quiet_options(&game)?;

        let mut starter = RealGame {
            api,
            launcher,
            turn,
            pack: after.after.clone(),
            options,
            progress,
        };
        let aside = temp.path.join("aside");
        let found = search(&mut starter, &game, &aside, &after.after, say).await?;
        plan.off = found.off;
        plan.reset = found.reset;
        self.keep_fixes(&cache, &plan)?;
        Ok(found.report)
    }
}

/// Turns the sound off and skips what would wait for a click.
fn quiet_options(game: &Path) -> Result<()> {
    const SET: [(&str, &str); 5] = [
        ("soundCategory_master", "0.0"),
        ("onboardAccessibility", "false"),
        ("pauseOnLostFocus", "false"),
        ("skipMultiplayerWarning", "true"),
        ("fullscreen", "false"),
    ];
    let file = game.join("options.txt");
    let text = fs::read_to_string(&file).unwrap_or_default();
    let mut lines: Vec<String> = text
        .lines()
        .filter(|line| {
            !SET.iter()
                .any(|(key, _)| line.split(':').next() == Some(key))
        })
        .map(str::to_owned)
        .collect();
    lines.extend(SET.iter().map(|(key, value)| format!("{key}:{value}")));
    Ok(fs::write(file, lines.join("\n") + "\n")?)
}

struct RealGame<'a> {
    api: &'a Api,
    launcher: &'a Launcher,
    turn: &'a Mutex<()>,
    pack: Pack,
    options: LaunchOptions,
    progress: Progress<'a>,
}

impl Starter for RealGame<'_> {
    async fn start(&mut self, game: &Path) -> Result<Went> {
        for old in ["logs", "crash-reports", "saves"] {
            let old = game.join(old);
            if old.exists() {
                fs::remove_dir_all(old)?;
            }
        }
        let since = SystemTime::now() - Duration::from_secs(2);
        let mut running = {
            let _turn = self.turn.lock().await;
            let progress = self.progress;
            self.launcher
                .start_unseen(self.api, &self.pack, game, &self.options, &|done, total| {
                    progress(done, total)
                })
                .await?
        };
        watch(game, since, || running.running()).await
    }
}

/// Waits until it is clear how a start went.
async fn watch(game: &Path, since: SystemTime, mut running: impl FnMut() -> bool) -> Result<Went> {
    let log = game.join("logs").join("latest.log");
    let read = || read_text(&log).unwrap_or_default();
    let crashed = |text: &str| -> Option<String> {
        if let Some(report) = newest(&game.join("crash-reports"), "crash-", ".txt", since) {
            return Some(core_of(&read_text(&report).unwrap_or_default()).to_owned());
        }
        (how_it_ended(game, text) == Ending::Crashed).then(|| tail(text))
    };
    let begun = Instant::now();
    let mut menu = None;
    let (mut length, mut heard) = (0, Instant::now());
    while begun.elapsed() < LONGEST {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let text = read();
        let open = running();
        if let Some(mut said) = crashed(&text) {
            // The report can still be on its way.
            tokio::time::sleep(Duration::from_secs(3)).await;
            said = crashed(&read()).unwrap_or(said);
            return Ok(Went::Crashed(said));
        }
        if !open {
            let mut said = tail(&text);
            if said.is_empty() {
                said = "Minecraft closed by itself.".into();
            }
            return Ok(Went::Crashed(said));
        }
        if text.len() != length {
            (length, heard) = (text.len(), Instant::now());
        }
        if menu.is_none() && !text.is_empty() && heard.elapsed() >= SILENT {
            return Ok(Went::Crashed(tail(&text)));
        }
        if reached_menu(&text) {
            menu.get_or_insert_with(Instant::now);
        }
        if menu.is_some_and(|at: Instant| at.elapsed() >= SETTLE) {
            return Ok(Went::Started);
        }
    }
    Ok(Went::Stuck)
}

/// The copy that is tried, and what is left out of it at the moment.
struct Copy<'a> {
    game: &'a Path,
    aside: &'a Path,
    /// File names in the mods folder.
    mods: Vec<String>,
    titles: Vec<String>,
    /// Settings files, by their path in the game folder.
    settings: Vec<String>,
    starts: usize,
}

impl Copy<'_> {
    /// Starts it without these mods and settings files.
    async fn try_without(
        &mut self,
        starter: &mut impl Starter,
        off: &BTreeSet<usize>,
        reset: &BTreeSet<usize>,
    ) -> Result<Went> {
        let config = self.game.join(CONFIG);
        if config.exists() {
            fs::remove_dir_all(&config)?;
        }
        let kept = self.aside.join(CONFIG);
        if kept.is_dir() {
            copy_folder(&kept, &config)?;
        }
        for i in reset {
            fs::remove_file(self.game.join(&self.settings[*i]))?;
        }
        for (i, name) in self.mods.iter().enumerate() {
            let on = self.game.join(MODS).join(name);
            let away = self.game.join(MODS).join(format!("{name}.disabled"));
            let (from, to) = if off.contains(&i) {
                (on, away)
            } else {
                (away, on)
            };
            if from.exists() {
                fs::rename(from, to)?;
            }
        }
        self.starts += 1;
        starter.start(self.game).await
    }

    /// The settings files that go by the name of a mod.
    fn settings_of(&self, ids: &[String]) -> BTreeSet<usize> {
        let plain = |text: &str| -> String {
            let letters = text.chars().filter(char::is_ascii_alphanumeric);
            letters.collect::<String>().to_lowercase()
        };
        let ids: Vec<String> = ids.iter().map(|id| plain(id)).collect();
        let belongs = |path: &str| {
            let mut parts = path.split('/').skip(1);
            let first = parts.next().unwrap_or_default();
            let stem = first.split('.').next().unwrap_or_default();
            // Such as `sodium-options.json` or `sodium-client.toml`.
            let start = stem.rsplit_once('-').map_or(stem, |(start, _)| start);
            ids.iter()
                .any(|id| *id == plain(stem) || *id == plain(start))
        };
        let all = self.settings.iter().enumerate();
        all.filter(|(_, path)| belongs(path))
            .map(|(i, _)| i)
            .collect()
    }

    /// The settings files that a crash names.
    fn named_settings(&self, crash: &str) -> BTreeSet<usize> {
        let crash = crash.replace('\\', "/");
        let named = |path: &str| {
            let name = path.rsplit('/').next().unwrap_or_default();
            // Short names could be anything.
            crash.contains(path) || (name.len() > 8 && crash.contains(name))
        };
        let all = self.settings.iter().enumerate();
        all.filter(|(_, path)| named(path))
            .map(|(i, _)| i)
            .collect()
    }
}

/// Every settings file of the game, but not the many other things that mods keep
/// beside them, such as pictures.
fn settings_files(game: &Path) -> Vec<String> {
    const ENDINGS: [&str; 7] = ["toml", "json", "json5", "properties", "cfg", "txt", "yaml"];
    let mut found: Vec<String> = WalkDir::new(game.join(CONFIG))
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .filter(|e| {
            let ending = e.path().extension().and_then(|x| x.to_str());
            ending.is_some_and(|x| ENDINGS.contains(&x))
        })
        .filter_map(|e| {
            let inside = e.path().strip_prefix(game).ok()?;
            Some(inside.to_string_lossy().replace('\\', "/"))
        })
        .collect();
    found.sort();
    found
}

/// Starts the copy, and if it crashes looks for what to leave out. Settings are
/// tried before mods, as losing a setting is less bad than losing a mod.
pub(super) async fn search(
    starter: &mut impl Starter,
    game: &Path,
    aside: &Path,
    pack: &Pack,
    say: &(dyn Fn(String) + Send + Sync),
) -> Result<Found> {
    let (mods, needs) = active_mods(pack, game)?;
    fs::create_dir_all(aside)?;
    if game.join(CONFIG).is_dir() {
        copy_folder(&game.join(CONFIG), &aside.join(CONFIG))?;
    }
    let mut copy = Copy {
        game,
        aside,
        titles: mods.iter().map(|m| m.title.clone()).collect(),
        mods: mods.into_iter().map(|m| m.file).collect(),
        settings: settings_files(game),
        starts: 0,
    };
    let none = BTreeSet::new();
    let mut found = Found::default();

    say("Starting the game. This can take a few minutes.".into());
    let crash = match copy.try_without(starter, &none, &none).await? {
        Went::Started => {
            found.report.outcome = TestOutcome::Starts;
            return Ok(found);
        }
        Went::Stuck => {
            found.report.outcome = TestOutcome::Unclear;
            return Ok(found);
        }
        Went::Crashed(crash) => crash,
    };
    found.report.details = privacy::clean(&summary(&crash));
    let line = Line::new(&needs, &[]);

    let done = |copy: &Copy, mut found: Found, off: &[usize], reset: &BTreeSet<usize>| {
        found.report.outcome = TestOutcome::StartsWithChanges;
        found.report.off = off.iter().map(|i| copy.titles[*i].clone()).collect();
        found.off = off
            .iter()
            .map(|i| format!("{MODS}/{}", copy.mods[*i]))
            .collect();
        found.reset = reset.iter().map(|i| copy.settings[*i].clone()).collect();
        found.report.settings = found.reset.clone();
        found
    };

    // First what the crash itself points at.
    let named = copy.named_settings(&crash);
    if !named.is_empty() {
        say("The crash names a settings file. Trying it fresh.".into());
        if let Went::Started = copy.try_without(starter, &none, &named).await? {
            return Ok(done(&copy, found, &[], &named));
        }
    }
    let suspects_of = |copy: &Copy, crash: &str| -> Result<Vec<usize>> {
        let mods = blamed(pack, game, &clues(crash))?.into_iter();
        Ok(mods
            .filter_map(|(_, file)| {
                let name = file.path.rsplit('/').next()?;
                copy.mods.iter().position(|m| m == name)
            })
            .collect())
    };
    let suspects = suspects_of(&copy, &crash)?;
    let mut broke = Vec::new();
    name_broken(&mut broke, &copy, &suspects, &crash);
    // Several mods can be broken at once, as after a big change of version. So a
    // mod stays off when the crash then moves on to another one.
    let mut kept: Vec<usize> = Vec::new();
    let mut queue = suspects.clone();
    'moved: while kept.len() < MOST_KEPT {
        let first = queue.first().copied();
        let open: Vec<usize> = queue
            .iter()
            .copied()
            .filter(|i| !kept.contains(i))
            .collect();
        for &suspect in open.iter().take(MOST_SUSPECTS) {
            // The rest of the starts are for finding what no crash names.
            if copy.starts >= MOST_NAMED_STARTS {
                break 'moved;
            }
            let title = copy.titles[suspect].clone();
            let file = game.join(MODS).join(&copy.mods[suspect]);
            // It can be switched off by an earlier try.
            let inside = jar::read(&file, pack.loader).unwrap_or_default();
            let ids: Vec<String> = inside
                .into_iter()
                .filter(|m| !m.nested)
                .map(|m| m.id)
                .collect();
            let own = copy.settings_of(&ids);
            let mut off = line.with_dependents(&kept);
            if !own.is_empty() {
                say(format!("Trying fresh settings for {title}"));
                let without = off.iter().copied().collect();
                if let Went::Started = copy.try_without(starter, &without, &own).await? {
                    off.sort();
                    return Ok(done(&copy, found, &off, &own));
                }
            }
            say(format!("Trying without {title}"));
            let mut group = kept.clone();
            group.push(suspect);
            off = line.with_dependents(&group);
            off.sort();
            let without = off.iter().copied().collect();
            match copy.try_without(starter, &without, &none).await? {
                Went::Started => {
                    // Switch back on what turns out not to matter.
                    for earlier in kept {
                        let fewer: Vec<usize> =
                            group.iter().copied().filter(|i| *i != earlier).collect();
                        let mut less = line.with_dependents(&fewer);
                        less.sort();
                        if less.contains(&earlier) || copy.starts >= MOST_STARTS {
                            continue;
                        }
                        say(format!("Trying with {} again", copy.titles[earlier]));
                        let without = less.iter().copied().collect();
                        if let Went::Started = copy.try_without(starter, &without, &none).await? {
                            group = fewer;
                            off = less;
                        }
                    }
                    return Ok(done(&copy, found, &off, &none));
                }
                Went::Crashed(next) => {
                    let named = suspects_of(&copy, &next)?;
                    name_broken(&mut broke, &copy, &named, &next);
                    let new = named.first().copied();
                    if new.is_some() && new != first && !off.contains(&new.unwrap_or_default()) {
                        kept = group;
                        queue = named;
                        continue 'moved;
                    }
                }
                Went::Stuck => {}
            }
        }
        break;
    }

    // Then all settings, and if that helps, which of them.
    let all: BTreeSet<usize> = (0..copy.settings.len()).collect();
    if !all.is_empty() {
        say("Trying with all settings fresh".into());
        if let Went::Started = copy.try_without(starter, &none, &all).await? {
            let files = Line::new(&vec![Vec::new(); all.len()], &[]);
            let mut answers = Vec::new();
            let causes = loop {
                match files.next(&answers) {
                    Next::Done(Outcome::Found { mods, one_of, .. }) => {
                        break mods.into_iter().chain(one_of).collect();
                    }
                    Next::Done(Outcome::NotAMod) => break all.clone(),
                    Next::Try(_) if copy.starts >= MOST_STARTS => break all.clone(),
                    Next::Try(next) => {
                        say(format!(
                            "Finding the settings file, about {} starts left",
                            next.left
                        ));
                        let reset = all.iter().copied().filter(|i| !next.on.contains(i));
                        let went = copy.try_without(starter, &none, &reset.collect()).await?;
                        answers.push(answer(&went));
                    }
                }
            };
            return Ok(done(&copy, found, &[], &causes));
        }
    }

    let line = Line::new(&needs, &suspects);
    let mut answers = Vec::new();
    loop {
        match line.next(&answers) {
            Next::Done(Outcome::Found {
                mods, sure: true, ..
            }) => {
                let mut off = line.with_dependents(&mods);
                off.sort();
                // The search saw it work without them, maybe only at the menu.
                return Ok(done(&copy, found, &off, &none));
            }
            Next::Done(_) => return Ok(gave_up(found, &copy, broke)),
            Next::Try(_) if copy.starts >= MOST_STARTS => return Ok(gave_up(found, &copy, broke)),
            Next::Try(next) => {
                say(format!("Finding the mod, about {} starts left", next.left));
                let off = (0..copy.mods.len()).filter(|i| !next.on.contains(i));
                let went = copy.try_without(starter, &off.collect(), &none).await?;
                answers.push(answer(&went));
            }
        }
    }
}

fn gave_up(mut found: Found, copy: &Copy, broke: Vec<Broken>) -> Found {
    found.report.tried = copy.starts;
    found.report.broke = broke;
    found
}

/// Notes the mod that this crash names first, if it is a new one.
fn name_broken(broke: &mut Vec<Broken>, copy: &Copy, named: &[usize], crash: &str) {
    const LONGEST_REASON: usize = 240;
    let Some(title) = named.first().map(|i| copy.titles[*i].clone()) else {
        return;
    };
    if broke.iter().any(|b| b.title == title) {
        return;
    }
    let said = privacy::clean(&summary(crash));
    let line = said.lines().next().unwrap_or_default();
    // Without the time and the thread that a log line starts with.
    let line = match line.split_once("]: ") {
        Some((start, rest)) if start.starts_with('[') => rest,
        _ => line,
    };
    let mut reason: String = line.chars().take(LONGEST_REASON).collect();
    if reason.len() < line.len() {
        reason.push('…');
    }
    broke.push(Broken { title, reason });
}

fn answer(went: &Went) -> Answer {
    match went {
        Went::Started => Answer::Fine,
        Went::Crashed(_) => Answer::Happens,
        Went::Stuck => Answer::Other,
    }
}

#[cfg(test)]
mod tests;
