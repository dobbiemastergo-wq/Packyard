//! Mods on trial. After playing with one, the player keeps it or undoes it, which
//! also removes what it brought along.

use std::{
    fs,
    path::Path,
    time::{Duration, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use super::{
    AddOutcome, Adding, RunState, Store,
    culprit::is_searching,
    last_run::{changed_since, how_it_ended, newest, read_text},
    read_pack,
    since::key,
};
use crate::{
    Api, Error, Kind, Pack, PackFile, Progress, Result, crash::Ending, game::playing,
    resolve::Wanted,
};

const TRIALS: &str = "trials.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Record {
    project: String,
    /// Seconds since 1970.
    started: i64,
    /// Keys of what was added for it, and of what was switched on for it.
    brought: Vec<String>,
    switched_on: Vec<String>,
}

/// A mod that the player is trying out.
#[derive(Debug, Serialize)]
pub struct Trial {
    /// The id of the pack.
    pub pack: String,
    pub project: String,
    pub path: String,
    pub title: String,
    pub icon_url: Option<String>,
    /// How the last game since it was added went.
    pub state: RunState,
}

impl Store {
    /// Adds a mod from Modrinth, like [`Store::add`], but on trial.
    pub async fn try_mod(
        &self,
        api: &Api,
        id: &str,
        project: &str,
        progress: Progress<'_>,
    ) -> Result<AddOutcome> {
        let wanted = Wanted::new(Kind::Mod, project);
        let adding = self
            .prepare_add(api, id, wanted, false, None, progress)
            .await?;
        self.finish_try(&adding)?
            .ok_or_else(|| Error::msg("The pack was changed in the meantime. Try again."))
    }

    /// Like [`Store::finish_add`], and puts the mod on trial.
    pub fn finish_try(&self, adding: &Adding) -> Result<Option<AddOutcome>> {
        let Some(added) = self.finish_add(adding)? else {
            return Ok(None);
        };
        let (before, project) = (&adding.before, &adding.project);
        let had = |file: &&PackFile| before.files.iter().find(|f| key(f) == key(file));
        let now = || added.pack.files.iter();
        let folder = self.folder(&before.id)?;
        let mut records = read(&folder);
        records.retain(|r| r.project != *project);
        records.push(Record {
            project: project.clone(),
            started: OffsetDateTime::now_utc().unix_timestamp(),
            brought: now()
                .filter(|f| had(f).is_none() && f.project_id.as_ref() != Some(project))
                .map(key)
                .collect(),
            switched_on: now()
                .filter(|f| f.is_on() && had(f).is_some_and(|old| !old.is_on()))
                .map(key)
                .collect(),
        });
        write(&folder, &records)?;
        Ok(Some(added))
    }

    /// The mods on trial in all packs.
    pub fn trials(&self) -> Result<Vec<Trial>> {
        let mut found = Vec::new();
        for pack in self.list()?.packs {
            let folder = self.folder(&pack.id)?;
            // Those games are played to find another mod, and nothing can go now.
            if is_searching(&folder) {
                continue;
            }
            let records = current(&folder, &pack)?;
            found.extend(records.into_iter().map(|record| (pack.clone(), record)));
        }
        if found.is_empty() {
            return Ok(Vec::new());
        }
        let playing = playing();
        let mut trials = Vec::new();
        for (pack, record) in found {
            let is_it = |f: &&PackFile| f.project_id.as_ref() == Some(&record.project);
            let Some(file) = pack.files.iter().find(is_it) else {
                continue;
            };
            let state = if playing.contains(&pack.id) {
                RunState::Playing
            } else {
                last_game(&self.game_folder(&pack.id)?, record.started)?
            };
            trials.push(Trial {
                project: record.project,
                path: file.path.clone(),
                title: file.title.clone(),
                icon_url: file.icon_url.clone(),
                state,
                pack: pack.id,
            });
        }
        Ok(trials)
    }

    /// Ends a trial. The mod stays.
    pub fn keep_mod(&self, id: &str, project: &str) -> Result<()> {
        let folder = self.folder(id)?;
        let mut records = read(&folder);
        records.retain(|r| r.project != project);
        write(&folder, &records)
    }

    /// Keys of what came with a file, if it is on trial.
    pub(super) fn brought(&self, id: &str, file: &PackFile) -> Result<Option<Vec<String>>> {
        let folder = self.folder(id)?;
        let records = current(&folder, &read_pack(&folder)?)?;
        let record = records
            .into_iter()
            .find(|r| Some(&r.project) == file.project_id.as_ref());
        Ok(record.map(|r| r.brought))
    }

    /// Ends the trials of files that were removed. Returns the keys of what was
    /// switched on for them.
    pub(super) fn end_trials(&self, id: &str, removed: &[&PackFile]) -> Result<Vec<String>> {
        let folder = self.folder(id)?;
        let is_gone = |r: &Record| {
            let mut projects = removed.iter().filter_map(|f| f.project_id.as_ref());
            projects.any(|p| *p == r.project)
        };
        let (gone, stay): (Vec<_>, Vec<_>) = read(&folder).into_iter().partition(is_gone);
        if !gone.is_empty() {
            write(&folder, &stay)?;
        }
        Ok(gone.into_iter().flat_map(|r| r.switched_on).collect())
    }
}

/// The trials of mods that are still in the pack. The others are over, so that a
/// mod isn't on trial when it is added again later.
fn current(folder: &Path, pack: &Pack) -> Result<Vec<Record>> {
    let mut records = read(folder);
    let count = records.len();
    let is_there = |project: &String| {
        let mut projects = pack.files.iter().filter_map(|f| f.project_id.as_ref());
        projects.any(|p| p == project)
    };
    records.retain(|r| is_there(&r.project));
    if records.len() != count {
        write(folder, &records)?;
    }
    Ok(records)
}

fn read(folder: &Path) -> Vec<Record> {
    let text = fs::read(folder.join(TRIALS)).ok();
    text.and_then(|t| serde_json::from_slice(&t).ok())
        .unwrap_or_default()
}

fn write(folder: &Path, records: &[Record]) -> Result<()> {
    let temp = folder.join("trials.json.tmp");
    fs::write(&temp, serde_json::to_vec_pretty(records)?)?;
    Ok(fs::rename(temp, folder.join(TRIALS))?)
}

/// How the last game since this moment went, now that none is running.
fn last_game(game: &Path, since: i64) -> Result<RunState> {
    let since = UNIX_EPOCH + Duration::from_secs(since.try_into().unwrap_or(0));
    if newest(game, "hs_err_pid", ".log", since).is_some() {
        return Ok(RunState::Crashed);
    }
    let log = game.join("logs").join("latest.log");
    if !changed_since(&log, since) {
        return Ok(RunState::NotPlayed);
    }
    Ok(match how_it_ended(game, &read_text(&log)?) {
        Ending::Crashed => RunState::Crashed,
        Ending::Started => RunState::Fine,
        Ending::Unclear => RunState::Unclear,
    })
}
