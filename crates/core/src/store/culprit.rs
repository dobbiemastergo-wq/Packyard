//! Finding the mod that breaks a pack, by playing with part of the mods.
//!
//! While that goes on, `<pack>/search` holds everything the player should get back:
//! the mods that are off now, all worlds, and a copy of the settings. `pack.json`
//! stays as it was. Minecraft only sees the mods that are being tried and a world
//! to try them in, because a world that is opened without some of its mods loses
//! what those mods put in it.
//!
//! Every step can be done again after it was cut short, even by a power cut. What
//! has to happen is written down first, and `prepare` or `put_back` finishes it.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde::{Deserialize, Serialize};

use super::{
    Store, TEMP_PREFIX,
    backups::{WORLDS, copy, folders_in},
    crashed, discard, read_pack,
    screenshots::files_in,
    switching::switched,
    worlds::worlds_in,
    write_pack,
};
use crate::{
    Error, Pack, PackFile, Result,
    content::own_mod,
    halving::{Answer, Goal, Line, Next, Outcome, Try},
    jar::{self, Mod, RuleKind},
    resolve::required,
    resolve::satisfies,
};

const SEARCH: &str = "search";
const STATE: &str = "search.json";
const MODS: &str = "mods";
/// The settings as they were. Mods that are off lose theirs, such as their keys.
const KEPT: &str = "kept";
const CONFIG: &str = "config";
/// The log ends a little after the crash report is written.
pub(super) const SAME_CRASH_SECONDS: u64 = 60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchedMod {
    /// Its name in the mods folder.
    pub(super) file: String,
    pub title: String,
    pub icon_url: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct State {
    mods: Vec<SearchedMod>,
    line: Line,
    answers: Vec<Answer>,
    /// The world that is copied for every try. Without one the player makes a new
    /// world.
    world: Option<String>,
    /// The game folder is ready for the next try.
    ready: bool,
    /// The search is over, and everything is on its way back.
    ending: bool,
    /// What was found is switched off at the end.
    switch_off: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchStep {
    /// Play with part of the mods.
    Halve,
    /// Play without the mods that were found, to be sure.
    Without,
    /// Play without any mods.
    NoMods,
    Found,
    NotAMod,
}

/// How far the search is, and what to do next.
#[derive(Debug, Serialize)]
pub struct Search {
    pub step: SearchStep,
    /// Tries that were played.
    pub played: usize,
    /// About how many are left.
    pub left: usize,
    pub total: usize,
    /// How many mods can still be the cause.
    pub possible: usize,
    /// Mods that are off for this try.
    pub off: Vec<SearchedMod>,
    /// The mods that were found.
    pub found: Vec<SearchedMod>,
    /// Mods of which one is to blame too, when it can't be told which.
    pub one_of: Vec<SearchedMod>,
    /// Mods that don't work without the ones that were found.
    pub dependents: Vec<SearchedMod>,
    /// The problem was seen to be gone without the mods that were found.
    pub sure: bool,
    /// The world that a copy is made of.
    pub world: Option<String>,
    /// False when preparing the next try was cut short.
    pub ready: bool,
    /// Putting everything back was cut short.
    pub ending: bool,
    /// The player chose to switch off what was found.
    pub switch_off: bool,
}

impl Store {
    /// The search that is going on in a pack, if there is one.
    pub fn search(&self, id: &str) -> Result<Option<Search>> {
        let aside = self.folder(id)?.join(SEARCH);
        let searching = aside.is_dir();
        searching
            .then(|| Ok(State::read(&aside)?.show()))
            .transpose()
    }

    /// Starts looking for the mod that causes a problem. `world` is the folder of a
    /// world to try things in. Only copies of it are used.
    pub fn start_search(&self, id: &str, world: Option<String>) -> Result<Search> {
        let folder = self.ready(id)?;
        let game = folder.join("files");
        if let Some(world) = &world
            && !worlds_in(&game.join(WORLDS))?.contains(world)
        {
            return Err(Error::msg("That world is no longer in this pack"));
        }
        let pack = read_pack(&folder)?;
        let (mods, needs) = active_mods(&pack, &game)?;
        if mods.is_empty() {
            return Err(Error::msg("No mods are switched on in this pack"));
        }
        let suspects = self.crash_suspects(id).unwrap_or_default();
        let suspects: Vec<usize> = (0..mods.len())
            .filter(|i| suspects.contains(&mods[*i].title))
            .collect();
        let mut state = State {
            line: Line::new(&needs, &suspects),
            mods,
            answers: Vec::new(),
            world,
            ready: false,
            ending: false,
            switch_off: false,
        };

        let temp = folder.join(format!("{TEMP_PREFIX}{SEARCH}"));
        remove(&temp)?;
        step()?;
        fs::create_dir_all(temp.join(KEPT))?;
        if game.join(CONFIG).is_dir() {
            copy_folder(&game.join(CONFIG), &temp.join(KEPT).join(CONFIG))?;
        }
        for (name, path) in files_in(&game)? {
            if name.starts_with("options") && name.ends_with(".txt") {
                step()?;
                fs::copy(path, temp.join(KEPT).join(name))?;
            }
        }
        state.write(&temp)?;
        shift(&temp, &folder.join(SEARCH))?;
        prepare(&folder, &mut state)?;
        Ok(state.show())
    }

    /// Tells how the last try went, and prepares the next one.
    pub fn answer_search(&self, id: &str, answer: Answer) -> Result<Search> {
        self.change_search(id, |state| {
            if matches!(state.line.next(&state.answers), Next::Done(_)) {
                return Err(Error::msg("The search is already done"));
            }
            state.answers.push(answer);
            Ok(())
        })
    }

    /// Takes the last answer back.
    pub fn undo_answer(&self, id: &str) -> Result<Search> {
        self.change_search(id, |state| {
            let last = state.answers.pop();
            last.map(drop)
                .ok_or_else(|| Error::msg("There is no answer to take back"))
        })
    }

    /// Finishes preparing a try that was cut short.
    pub fn resume_search(&self, id: &str) -> Result<Search> {
        self.change_search(id, |_| Ok(()))
    }

    /// Puts everything back as it was before the search. `switch_off` then switches
    /// off the mods that were found, with the ones that need them. If this was cut
    /// short, the first choice stands.
    pub fn end_search(&self, id: &str, switch_off: bool) -> Result<Pack> {
        let folder = self.unused(id)?;
        let aside = folder.join(SEARCH);
        let mut state = State::read(&aside)?;
        if !state.ending {
            state.ending = true;
            state.switch_off = switch_off;
            for path in state.to_switch_off() {
                let to = folder.join("files").join(switched(&path, false));
                if to.exists() {
                    let name = to.file_name().unwrap_or_default().to_string_lossy();
                    return Err(Error::msg(format!(
                        "There is already a file called {name} in this pack"
                    )));
                }
            }
            state.write(&aside)?;
        }
        put_back(&folder, &state)?;
        read_pack(&folder)
    }

    fn change_search(
        &self,
        id: &str,
        change: impl FnOnce(&mut State) -> Result<()>,
    ) -> Result<Search> {
        let folder = self.unused(id)?;
        let aside = folder.join(SEARCH);
        let mut state = State::read(&aside)?;
        if state.ending {
            return Err(Error::msg("The search is over. Put everything back first."));
        }
        let before = state.answers.len();
        change(&mut state)?;
        if state.answers.len() != before || !state.ready {
            state.ready = false;
            state.write(&aside)?;
            prepare(&folder, &mut state)?;
        }
        Ok(state.show())
    }

    /// Titles of the mods that the last crash points at, if the last game crashed.
    fn crash_suspects(&self, id: &str) -> Result<Vec<String>> {
        let logs = self.logs(id)?;
        let last = logs.iter().find(|l| l.name == "latest.log");
        let ended = last.map_or(0, |l| l.changed);
        let report = logs.iter().find(|l| l.name.starts_with("crash-"));
        let report = report.filter(|r| r.changed + SAME_CRASH_SECONDS >= ended);
        let Some(log) = report.or(last) else {
            return Ok(Vec::new());
        };
        Ok(self.read_log(id, &log.name)?.suspects)
    }
}

/// Where the pack's worlds are during a search.
pub(super) fn worlds_aside(pack: &Path) -> PathBuf {
    pack.join(SEARCH).join(WORLDS)
}

pub(super) fn is_searching(pack: &Path) -> bool {
    pack.join(SEARCH).is_dir()
}

impl State {
    fn read(aside: &Path) -> Result<Self> {
        if !aside.is_dir() {
            return Err(Error::msg("There is no search in this pack"));
        }
        Ok(serde_json::from_slice(&fs::read(aside.join(STATE))?)?)
    }

    fn write(&self, aside: &Path) -> Result<()> {
        let temp = aside.join("search.json.tmp");
        step()?;
        fs::write(&temp, serde_json::to_vec(self)?)?;
        shift(&temp, &aside.join(STATE))
    }

    /// Paths of the mods that go off when everything is back.
    fn to_switch_off(&self) -> Vec<String> {
        if !self.switch_off {
            return Vec::new();
        }
        let shown = self.show();
        let mods = shown.found.iter().chain(&shown.dependents);
        mods.map(|m| format!("{MODS}/{}", m.file)).collect()
    }

    fn show(&self) -> Search {
        let named = |mods: &[usize]| mods.iter().map(|m| self.mods[*m].clone()).collect();
        let mut search = Search {
            step: SearchStep::NotAMod,
            played: self.answers.len(),
            left: 0,
            total: self.mods.len(),
            possible: 0,
            off: Vec::new(),
            found: Vec::new(),
            one_of: Vec::new(),
            dependents: Vec::new(),
            sure: false,
            world: self.world.clone(),
            ready: self.ready,
            ending: self.ending,
            switch_off: self.switch_off,
        };
        match self.line.next(&self.answers) {
            Next::Try(next) => {
                search.step = match next.goal {
                    Goal::Halve => SearchStep::Halve,
                    Goal::Without => SearchStep::Without,
                    Goal::NoMods => SearchStep::NoMods,
                };
                search.left = next.left;
                search.possible = next.possible.len();
                search.off = named(&self.off(&next));
                if next.goal == Goal::Without {
                    search.found = named(&next.possible);
                }
            }
            Next::Done(Outcome::Found { mods, one_of, sure }) => {
                search.step = SearchStep::Found;
                let mut others = self.line.with_dependents(&mods);
                others.retain(|m| !mods.contains(m));
                search.dependents = named(&others);
                search.found = named(&mods);
                search.one_of = named(&one_of);
                search.sure = sure;
            }
            Next::Done(Outcome::NotAMod) => {}
        }
        search
    }

    fn off(&self, next: &Try) -> Vec<usize> {
        let all = 0..self.mods.len();
        all.filter(|m| !next.on.contains(m)).collect()
    }
}

/// Every mod in the folder that is on, and which others each of them needs. Also
/// the ones that were put there by hand.
pub(super) fn active_mods(pack: &Pack, game: &Path) -> Result<(Vec<SearchedMod>, Vec<Vec<usize>>)> {
    let mut files = files_in(&game.join(MODS))?;
    files.retain(|(name, _)| name.to_lowercase().ends_with(".jar"));
    files.sort();
    let listed: Vec<Option<&PackFile>> = files
        .iter()
        .map(|(name, _)| {
            let path = format!("{MODS}/{name}");
            pack.files.iter().find(|f| f.path == path)
        })
        .collect();
    let inside: Vec<Vec<Mod>> = files
        .iter()
        .map(|(_, path)| jar::read(path, pack.loader).unwrap_or_default())
        .collect();

    let mods = files.iter().zip(&listed).map(|((name, path), listed)| {
        let own = || own_mod(path, pack.loader).map(|m| m.name);
        SearchedMod {
            file: name.clone(),
            title: match listed {
                Some(file) => file.title.clone(),
                None => own().unwrap_or_else(|| name.clone()),
            },
            icon_url: listed.and_then(|f| f.icon_url.clone()),
        }
    });
    let mods = mods.collect();
    let mut needs = needs_in_files(&inside);
    for (i, file) in listed.iter().enumerate() {
        let Some(file) = file else { continue };
        needs[i].extend(needs_on_modrinth(pack, file, &listed));
    }
    for (i, needs) in needs.iter_mut().enumerate() {
        needs.retain(|n| *n != i);
        needs.sort();
        needs.dedup();
    }
    Ok((mods, needs))
}

fn needs_on_modrinth<'a>(
    pack: &'a Pack,
    file: &'a PackFile,
    listed: &'a [Option<&PackFile>],
) -> impl Iterator<Item = usize> + 'a {
    required(&file.dependencies).filter_map(move |need| {
        listed.iter().position(|other| {
            let Some(other) = other else { return false };
            let project = need.project_id.as_deref().zip(other.project_id.as_deref());
            project.is_some_and(|(a, b)| satisfies(pack, b, a))
                || (need.version_id.is_some() && need.version_id == other.version_id)
        })
    })
}

/// What the mods say themselves. Several files can have the same library in them.
/// Then the best one counts: the right version, and not packed inside another mod.
fn needs_in_files(inside: &[Vec<Mod>]) -> Vec<Vec<usize>> {
    type Provider<'a> = (usize, bool, Option<&'a str>);
    let mut providers: HashMap<&str, Vec<Provider>> = HashMap::new();
    for (i, mods) in inside.iter().enumerate() {
        for m in mods {
            let provided = m.provides.iter().map(|(id, version)| (id, version));
            for (id, version) in std::iter::once((&m.id, &m.version)).chain(provided) {
                let provider = (i, m.nested, version.as_deref());
                providers.entry(id).or_default().push(provider);
            }
        }
    }
    let of_file = |(i, mods): (usize, &Vec<Mod>)| {
        let rules = mods.iter().flat_map(|m| &m.rules);
        let needs = rules.filter(|r| r.kind == RuleKind::Needs);
        needs
            .filter_map(|rule| {
                // What isn't there is either part of the loader or a problem the
                // pack already had.
                let there = providers.get(rule.target.as_str())?;
                let wrong = |version: Option<&str>| {
                    version.and_then(|v| rule.range.contains(v)) == Some(false)
                };
                let best = there
                    .iter()
                    .min_by_key(|(from, nested, version)| (wrong(*version), *from != i, *nested));
                best.map(|(from, ..)| *from)
            })
            .collect()
    };
    inside.iter().enumerate().map(of_file).collect()
}

/// Makes the game folder ready for the next try. When the search is done there is
/// nothing left to play, so then everything stays as it is.
fn prepare(folder: &Path, state: &mut State) -> Result<()> {
    let (game, aside) = (folder.join("files"), folder.join(SEARCH));
    if let Next::Try(next) = state.line.next(&state.answers) {
        // First the worlds, so that none is ever within reach of half the mods.
        let (saves, real) = (game.join(WORLDS), aside.join(WORLDS));
        fs::create_dir_all(&saves)?;
        if !real.exists() {
            shift(&saves, &real)?;
            fs::create_dir_all(&saves)?;
        }
        fs::create_dir_all(aside.join(MODS))?;
        for (i, m) in state.mods.iter().enumerate() {
            let (here, away) = (
                game.join(MODS).join(&m.file),
                aside.join(MODS).join(&m.file),
            );
            let (from, to) = match next.on.contains(&i) {
                true => (away, here),
                false => (here, away),
            };
            if from.exists() {
                if to.exists() {
                    return Err(Error::msg(format!(
                        "There are two files called {}. Take one out of the mods folder.",
                        m.file
                    )));
                }
                shift(&from, &to)?;
            }
        }
        clear_test_worlds(&saves, &real, state.world.as_deref())?;
        if let Some(world) = &state.world {
            let fresh = aside.join("fresh");
            remove(&fresh)?;
            copy_folder(&real.join(world), &fresh)?;
            shift(&fresh, &saves.join(world))?;
        }
    }
    state.ready = true;
    state.write(&aside)
}

/// Gives the player back everything that was set aside.
fn put_back(folder: &Path, state: &State) -> Result<()> {
    let (game, aside) = (folder.join("files"), folder.join(SEARCH));
    fs::create_dir_all(game.join(MODS))?;
    for (name, path) in files_in(&aside.join(MODS))? {
        let to = game.join(MODS).join(name);
        if to.exists() {
            // Added again during the search.
            step()?;
            discard(&path)?;
        } else {
            shift(&path, &to)?;
        }
    }

    let (saves, real) = (game.join(WORLDS), aside.join(WORLDS));
    // As long as they are set aside, the worlds in the game are only for testing.
    if real.exists() {
        if saves.exists() {
            clear_test_worlds(&saves, &real, state.world.as_deref())?;
            remove(&saves)?;
        }
        shift(&real, &saves)?;
    }

    let kept = aside.join(KEPT);
    for (name, path) in files_in(&kept)? {
        shift(&path, &game.join(name))?;
    }
    if kept.join(CONFIG).is_dir() {
        let used = aside.join("used-config");
        if game.join(CONFIG).exists() {
            remove(&used)?;
            shift(&game.join(CONFIG), &used)?;
        }
        shift(&kept.join(CONFIG), &game.join(CONFIG))?;
    }

    // Part of the search, so that it's also finished when it is cut short.
    let off = state.to_switch_off();
    if !off.is_empty() {
        for path in &off {
            let from = game.join(path);
            if from.exists() {
                shift(&from, &game.join(switched(path, false)))?;
            }
        }
        let mut pack = read_pack(folder)?;
        for file in pack.files.iter_mut().filter(|f| off.contains(&f.path)) {
            file.path = switched(&file.path, false);
        }
        step()?;
        write_pack(folder, &pack)?;
    }

    // The last game had only some of the mods, so its crash says little about the pack.
    step()?;
    crashed::dismiss(folder, SystemTime::now())?;

    // In one go, so that a search is never half gone.
    let done = folder.join(format!("{TEMP_PREFIX}{SEARCH}"));
    remove(&done)?;
    shift(&aside, &done)?;
    let _ = fs::remove_dir_all(done);
    Ok(())
}

/// Takes the worlds of the last try away. Copies are deleted. Worlds that the
/// player made go to the Recycle Bin, or between their own if that fails.
fn clear_test_worlds(saves: &Path, real: &Path, copied: Option<&str>) -> Result<()> {
    for name in folders_in(saves)? {
        let world = saves.join(&name);
        if copied == Some(name.as_str()) {
            remove(&world)?;
            continue;
        }
        step()?;
        if discard(&world).is_err() {
            let mut names = (1..).map(|n| real.join(format!("{name} (test {n})")));
            let free = names.find(|path| !path.exists());
            let free: PathBuf = free.unwrap_or_else(|| real.join(&name));
            shift(&world, &free)?;
        }
    }
    Ok(())
}

fn remove(folder: &Path) -> Result<()> {
    if folder.exists() {
        step()?;
        fs::remove_dir_all(folder).map_err(in_use)?;
    }
    Ok(())
}

fn shift(from: &Path, to: &Path) -> Result<()> {
    step()?;
    fs::rename(from, to).map_err(in_use)
}

pub(super) fn copy_folder(from: &Path, to: &Path) -> Result<()> {
    step()?;
    fs::create_dir_all(to)?;
    step()?;
    copy(from, to)
}

/// Comes before everything that changes files. Tests stop the app here.
#[cfg(not(test))]
fn step() -> Result<()> {
    Ok(())
}

#[cfg(test)]
pub(super) use stopping::step;

fn in_use(_: std::io::Error) -> Error {
    Error::msg(
        "Some of the pack's files are in use. Close Minecraft and any window that shows the \
         pack's folder, then try again.",
    )
}

#[cfg(test)]
pub(super) mod stopping {
    use std::cell::Cell;

    use crate::{Error, Result};

    thread_local! {
        static STEPS_LEFT: Cell<Option<usize>> = const { Cell::new(None) };
    }

    /// From this many steps on nothing works any more, as if the app was closed.
    pub fn stop_after(steps: Option<usize>) {
        STEPS_LEFT.set(steps);
    }

    pub fn step() -> Result<()> {
        match STEPS_LEFT.get() {
            Some(0) => Err(Error::msg("The app was stopped")),
            left => {
                STEPS_LEFT.set(left.map(|n| n - 1));
                Ok(())
            }
        }
    }
}
