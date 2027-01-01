//! Finds out how the game went after an update, from the files it leaves behind.
//! The official launcher starts the game, so there is nothing else to go by.

use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::Serialize;

use super::{
    Change, Snapshot, Store, culprit::SAME_CRASH_SECONDS, mod_settings::BEFORE_RESET, read_pack,
    storage::newest_deleted,
};
use crate::{
    Pack, PackFile, Result,
    crash::{Clue, Ending, classes, clues, core_of, ending, reached_menu, summary},
    game::playing,
    jar,
    paths::safe_relative,
};

const MAX_LOG_BYTES: u64 = 16 * 1024 * 1024;
pub(super) const MAX_SUSPECTS: usize = 3;
/// How much of the end of a log to search when there is no crash report.
const TAIL_LINES: usize = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    NotPlayed,
    Playing,
    /// It got to the main menu and didn't crash.
    Fine,
    Crashed,
    /// It was started, but it isn't clear how that went.
    Unclear,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Suspect {
    pub title: String,
    /// Whether the last update changed it.
    pub updated: bool,
}

/// How the last game after an update went.
#[derive(Debug, Serialize)]
pub struct LastRun {
    /// Going back to this backup undoes the update.
    pub backup: Snapshot,
    pub state: RunState,
    /// Whether it got to the main menu before it crashed.
    pub reached_menu: bool,
    /// The most likely cause first.
    pub suspects: Vec<Suspect>,
    /// The error itself, which is mostly useful for asking for help.
    pub details: String,
}

impl Store {
    /// Returns nothing if the last thing that happened to the pack wasn't an update.
    pub fn last_run(&self, id: &str) -> Result<Option<LastRun>> {
        let folder = self.folder(id)?;
        let Some(backup) = self.before_last_update(id, &folder)? else {
            return Ok(None);
        };
        let game = folder.join("files");
        let since = UNIX_EPOCH + Duration::from_secs(backup.created.try_into().unwrap_or(0));
        let mut run = LastRun {
            backup,
            state: RunState::NotPlayed,
            reached_menu: false,
            suspects: Vec::new(),
            details: String::new(),
        };

        let log = game.join("logs").join("latest.log");
        let log = changed_since(&log, since).then(|| read_text(&log));
        let java_crash = newest(&game, "hs_err_pid", ".log", since);
        let Some(log) = log.transpose()? else {
            if java_crash.is_some() {
                run.state = RunState::Crashed;
                run.details = java_crash_details();
            }
            return Ok(Some(run));
        };
        run.reached_menu = reached_menu(&log);
        run.state = match how_it_ended(&game, &log) {
            Ending::Crashed => RunState::Crashed,
            _ if playing().iter().any(|p| p == id) => RunState::Playing,
            Ending::Started => RunState::Fine,
            Ending::Unclear => RunState::Unclear,
        };
        if run.state == RunState::Crashed {
            let report = newest(&game.join("crash-reports"), "crash-", ".txt", since);
            let text = match report {
                Some(path) => core_of(&read_text(&path)?).to_owned(),
                None => tail(&log),
            };
            run.details = summary(&text);
            run.suspects = suspects(
                &read_pack(&folder)?,
                &game,
                &clues(&text),
                &run.backup.changes,
            )?;
        } else if java_crash.is_some() && run.state != RunState::Playing {
            // Java stopped so suddenly that the game couldn't write anything itself.
            run.state = RunState::Crashed;
            run.details = java_crash_details();
        }
        Ok(Some(run))
    }

    /// The backup that undoes the last update, if that was the last thing that
    /// happened to the pack.
    pub(super) fn before_last_update(&self, id: &str, folder: &Path) -> Result<Option<Snapshot>> {
        let mut all = self.backups(id)?.into_iter();
        let automatic = all.find(|b| !b.by_hand && !b.reason.starts_with(BEFORE_RESET));
        Ok(automatic.filter(|b| !b.changes.is_empty() && b.created > newest_deleted(folder)))
    }
}

/// How the game in this pack's folder ended, going by its log that says `log`.
/// Minecraft 26 doesn't put a crash while starting in the log, so a crash report
/// from that moment counts too.
pub(super) fn how_it_ended(game: &Path, log: &str) -> Ending {
    let ended = fs::metadata(game.join("logs").join("latest.log")).and_then(|m| m.modified());
    let start = ended
        .ok()
        .and_then(|t| t.checked_sub(Duration::from_secs(SAME_CRASH_SECONDS)));
    let reports = game.join("crash-reports");
    match start.and_then(|start| newest(&reports, "crash-", ".txt", start)) {
        Some(_) => Ending::Crashed,
        None => ending(log),
    }
}

pub(super) fn java_crash_details() -> String {
    "Java itself crashed. That is often caused by the graphics driver or too little memory.".into()
}

pub(super) fn changed_since(path: &Path, since: SystemTime) -> bool {
    let changed = fs::metadata(path).and_then(|m| m.modified());
    changed.is_ok_and(|time| time >= since)
}

pub(super) fn newest(folder: &Path, start: &str, end: &str, since: SystemTime) -> Option<PathBuf> {
    let entries = fs::read_dir(folder).ok()?;
    let fits = |path: &PathBuf| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        name.starts_with(start) && name.ends_with(end) && changed_since(path, since)
    };
    entries
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(fits)
        .max_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).ok())
}

pub(super) fn read_text(path: &Path) -> Result<String> {
    let mut data = Vec::new();
    File::open(path)?
        .take(MAX_LOG_BYTES)
        .read_to_end(&mut data)?;
    Ok(String::from_utf8_lossy(&data).into_owned())
}

/// The end of a log. Without the warnings, which name mods that work fine.
pub(super) fn tail(log: &str) -> String {
    let warns = |line: &&str| line.contains("/WARN]");
    let lines: Vec<&str> = log.lines().filter(|l| !warns(l)).collect();
    lines[lines.len().saturating_sub(TAIL_LINES)..].join("\n")
}

/// `changes` are those of the last update.
pub(super) fn suspects(
    pack: &Pack,
    game: &Path,
    clues: &[Clue],
    changes: &[Change],
) -> Result<Vec<Suspect>> {
    let found = blamed(pack, game, clues)?.into_iter().take(MAX_SUSPECTS);
    let suspect = |(_, file): (usize, &PackFile)| Suspect {
        title: file.title.clone(),
        updated: changed_in(changes, file),
    };
    Ok(found.map(suspect).collect())
}

pub(super) fn changed_in(changes: &[Change], file: &PackFile) -> bool {
    changes.iter().any(|c| c.path.as_ref() == Some(&file.path))
}

/// The mods that clues point at, each with the place of its strongest clue.
pub(super) fn blamed<'a>(
    pack: &'a Pack,
    game: &Path,
    clues: &[Clue],
) -> Result<Vec<(usize, &'a PackFile)>> {
    let wanted = classes(clues);
    let mut found = Vec::new();
    for file in pack.files.iter().filter(|f| f.is_active_mod()) {
        let path = game.join(safe_relative(&file.path)?);
        let mods = jar::read(&path, pack.loader).unwrap_or_default();
        let classes = jar::find_classes(&path, &wanted).unwrap_or_default();
        let name = file.path.rsplit('/').next().unwrap_or_default();
        let at = clues.iter().position(|clue| match clue {
            Clue::Id(id) => mods.iter().any(|m| m.id == *id),
            Clue::File(file) => file == name,
            Clue::Class(class) => classes.contains(class),
        });
        // Fabric API is part of nearly every crash without being the cause.
        let is_library = mods.iter().any(|m| !m.nested && m.id == "fabric-api");
        found.extend(at.filter(|_| !is_library).map(|at| (at, file)));
    }
    found.sort_by_key(|(at, _)| *at);
    Ok(found)
}
