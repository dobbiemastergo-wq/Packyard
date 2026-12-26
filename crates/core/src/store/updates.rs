//! Updating the mods, resource packs and shaders in a pack. The new files are downloaded beside the pack and
//! their rules checked against the rest of it before anything changes.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use serde::{Deserialize, Serialize};

use super::{
    Snapshot, Store,
    backups::{Change, Swap, clean_up, create, discard_snapshot, link},
    download_all, read_pack,
    switching::switched,
};
use crate::{
    Api, Error, Kind, Pack, PackFile, Progress, Result, Version,
    api::hash_file,
    jar::{self, Mod},
    paths::{safe_file_name, safe_relative},
    resolve::{self, Wanted, plan_all, required},
    rules::{Installed, LOADER_KEY, Problem, ProblemId, Setup},
    versions::is_newer,
};

mod faster;
mod older;
mod waiting;

pub use faster::{Faster, LeftOut, Suggestion};
use older::{Outcome, Passed};
pub use waiting::Waiting;

/// Downloaded updates that haven't been applied, in the folder with all packs.
pub(crate) const CACHE: &str = ".updates";
const PLAN: &str = "plan.json";
const MODS: &str = "mods";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    Safe,
    /// Should start, but something about it deserves attention.
    NeedsALook,
    /// The mods' own rules say the game won't start with it.
    WouldBreak,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Update {
    pub key: String,
    pub title: String,
    pub icon_url: Option<String>,
    pub from: Option<String>,
    pub to: String,
    pub risk: Risk,
    pub reasons: Vec<String>,
    /// Titles of what has to be added for it.
    pub also_adds: Vec<String>,
    /// The newest version, if `to` is an older one because this doesn't work.
    pub newer: Option<NewerVersion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewerVersion {
    pub version: String,
    /// Why it can't be used.
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Unchecked {
    pub title: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateReport {
    pub updates: Vec<Update>,
    pub held_back: Vec<HeldBack>,
    /// Broken rules in the pack as it is now, which no update is to blame for.
    pub already_broken: Vec<String>,
    /// Files that Packyard can't or shouldn't update.
    pub unchecked: Vec<Unchecked>,
}

/// Updates that work together, but not with one or more mods in the pack.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeldBack {
    /// Titles of the mods that hold them back, because they need a new version.
    pub by: Vec<String>,
    /// Titles of the mods to switch off. The clash is also gone without the other
    /// side of it, so these aren't always the ones in `by`.
    pub off: Vec<String>,
    pub icon_url: Option<String>,
    pub reasons: Vec<String>,
    /// What can be updated once those are switched off.
    pub updates: Vec<Update>,
    /// Whether Packyard can switch them off, which it can't for files that it
    /// didn't put there.
    pub can_switch_off: bool,
    /// Other mods that can be switched off instead.
    pub instead: Vec<Instead>,
}

/// The other side of a clash between two mods.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Instead {
    /// Its place in the list of groups, to apply it.
    pub group: usize,
    /// Titles of the mods to switch off.
    pub off: Vec<String>,
    /// What can be updated then.
    pub updates: Vec<Update>,
}

#[derive(Debug, Serialize)]
pub struct Applied {
    pub pack: Pack,
    /// Going back to this backup undoes the update.
    pub backup: Snapshot,
}

/// Something that can be updated: a file, or the mod loader if `file` is empty.
/// With no `loader_version` either, it only adds its `extras`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Candidate {
    key: String,
    file: Option<PackFile>,
    loader_version: Option<String>,
    /// Mods that aren't in the pack yet and that the new version needs.
    extras: Vec<PackFile>,
    /// Why it can't be used, if that is already certain.
    blocked: Option<String>,
    /// What Modrinth says it needs and what can't be found. The file itself has the
    /// last word on that.
    #[serde(default)]
    absent: Option<String>,
    /// It is a test version, and the current one isn't.
    pub(super) test_version: bool,
}

#[derive(Serialize, Deserialize)]
struct Plan {
    /// The pack as it was when it was checked.
    pack: Pack,
    candidates: Vec<Candidate>,
    #[serde(default)]
    groups: Vec<Group>,
}

/// Updates to apply together, while some files are switched off.
#[derive(Serialize, Deserialize)]
struct Group {
    off: Vec<String>,
    candidates: Vec<Candidate>,
}

/// What to apply of a plan.
#[derive(Clone, Copy)]
pub(super) enum Pick<'a> {
    /// The candidates with these keys.
    Keys(&'a [String]),
    /// A whole group, by its place in the list.
    Group(usize),
}

type Selection = BTreeSet<usize>;

impl Store {
    /// Looks for updates and says what each would do to the pack. It downloads the
    /// new files to do so, but changes nothing.
    pub async fn check_updates(
        &self,
        api: &Api,
        id: &str,
        progress: Progress<'_>,
    ) -> Result<UpdateReport> {
        // What was downloaded to count them doesn't have to be downloaded again.
        let api = api.with_local(downloaded(&self.waiting_cache(id)));
        self.look_for_updates(&api, id, &self.cache(id), progress)
            .await
    }

    async fn look_for_updates(
        &self,
        api: &Api,
        id: &str,
        cache: &Path,
        progress: Progress<'_>,
    ) -> Result<UpdateReport> {
        let folder = self.folder(id)?;
        let pack = read_pack(&folder)?;
        let game = folder.join("files");
        let (files, mut unchecked) = updatable(&pack, &game)?;
        let found = find_candidates(api, &pack, &files, &mut unchecked).await?;
        let (candidates, sources) = found.into_iter().unzip();
        let check = prepare(api, pack.clone(), candidates, &game, cache, progress).await?;
        let Outcome {
            check,
            chosen,
            mut passed,
            held_back,
        } = older::choose(api, check, sources, cache, progress).await?;
        let mut report = finish(&check, &chosen, cache)?;
        // Those are explained together.
        report.updates.retain(|u| {
            let is_held =
                |g: &Group| g.off.contains(&u.key) || g.candidates.iter().any(|c| c.key == u.key);
            u.risk != Risk::WouldBreak || !check.plan.groups.iter().any(is_held)
        });
        report.held_back = held_back;
        for update in &mut report.updates {
            match passed.remove(&update.key) {
                Some(Passed::For(newer)) => update.newer = Some(newer),
                Some(Passed::Tried(1)) => update
                    .reasons
                    .push("The version before it doesn't work either.".into()),
                Some(Passed::Tried(n)) if n > 1 => update
                    .reasons
                    .push(format!("The {n} versions before it don't work either.")),
                _ => {}
            }
        }
        unchecked.append(&mut report.unchecked);
        report.unchecked = unchecked;
        Ok(report)
    }

    /// Applies some of the updates that were found by the last check, after making
    /// a backup. Either all of them are applied or nothing changes.
    pub fn apply_updates(&self, id: &str, keys: &[String]) -> Result<Applied> {
        let again = "The pack has changed since the check. Check for updates again.";
        self.apply(id, Pick::Keys(keys), &self.cache(id), "updating", again)
    }

    /// Switches off what holds back some updates, and applies those. `group` is the
    /// place in the list that the last check gave.
    pub fn apply_held_back(&self, id: &str, group: usize) -> Result<Applied> {
        let again = "The pack has changed since the check. Check for updates again.";
        self.apply(id, Pick::Group(group), &self.cache(id), "updating", again)
    }

    /// `doing` says in the name of the backup what is done to a single file, and
    /// `again` what to tell the player when the plan in `cache` is out of date.
    pub(super) fn apply(
        &self,
        id: &str,
        pick: Pick<'_>,
        cache: &Path,
        doing: &str,
        again: &str,
    ) -> Result<Applied> {
        let folder = self.ready(id)?;
        let game = folder.join("files");
        let again = || Error::msg(again);
        let plan = fs::read(cache.join(PLAN)).map_err(|_| again())?;
        let mut plan: Plan = serde_json::from_slice(&plan)?;
        if plan.pack != read_pack(&folder)? {
            return Err(again());
        }
        let mut off = Vec::new();
        let chosen: Option<Selection> = match pick {
            Pick::Keys(keys) => {
                let position = |key: &String| plan.candidates.iter().position(|c| c.key == *key);
                keys.iter().map(position).collect()
            }
            Pick::Group(i) if i < plan.groups.len() => {
                let group = plan.groups.swap_remove(i);
                off = group.off;
                plan.candidates = group.candidates;
                Some((0..plan.candidates.len()).collect())
            }
            Pick::Group(_) => None,
        };
        let chosen = chosen.filter(|c| !c.is_empty()).ok_or_else(again)?;

        let mut check = Check::new(plan, &game, cache)?;
        check.off = off.iter().cloned().collect();
        if let Some(reason) = check.refusal(&chosen) {
            return Err(Error::msg(format!(
                "Nothing was changed, because the pack wouldn't start. {reason}"
            )));
        }

        let (mut pack, changes, added) = check.outcome(&chosen);
        let updated: Vec<&Change> = changes.iter().filter(|c| c.from.is_some()).collect();
        let reason = match &updated[..] {
            [] => "Before making it faster".into(),
            [only] => format!("Before {doing} {}", only.title),
            all => format!("Before {} updates", all.len()),
        };
        let mut swap = Swap::begin(&folder)?;
        let old = check
            .plan
            .pack
            .files
            .iter()
            .filter(|f| !pack.files.contains(f));
        let old: Vec<&PackFile> = old.collect();
        let goes_off = |f: &&PackFile| off.contains(&f.path);
        let switched_off: Vec<PackFile> = pack.files.iter().filter(goes_off).cloned().collect();
        if switched_off.len() < off.len() {
            return Err(again());
        }
        let mut staged = BTreeMap::new();
        let touched = old.iter().copied().chain(&added).chain(&switched_off);
        for kind in touched.filter_map(Kind::of) {
            if !staged.contains_key(kind.folder()) {
                let target = swap.stage(kind.folder())?;
                link(&game.join(kind.folder()), &target)?;
                staged.insert(kind.folder(), target);
            }
        }
        for file in old {
            fs::remove_file(inside(&staged, file)?)?;
        }
        for file in &added {
            let source = cache.join(cached(file));
            if hash_file(&source)?.1 != file.sha512.to_lowercase() {
                return Err(again());
            }
            let target = inside(&staged, file)?;
            if target.exists() {
                return Err(Error::msg(format!(
                    "Nothing was changed, because there is already another file called {}",
                    file.path
                )));
            }
            fs::copy(source, target)?;
        }
        for file in &switched_off {
            let path = switched(&file.path, false);
            let to = PackFile {
                path: path.clone(),
                ..file.clone()
            };
            let target = inside(&staged, &to)?;
            if target.exists() {
                return Err(Error::msg(format!(
                    "Nothing was changed, because there is already another file called {path}"
                )));
            }
            fs::rename(inside(&staged, file)?, target)?;
            for listed in pack.files.iter_mut().filter(|f| f.path == file.path) {
                listed.path = path.clone();
            }
        }
        let backup = create(&folder, &reason, false, changes)?;
        if let Err(error) = swap.finish(&pack) {
            discard_snapshot(&folder, &backup);
            return Err(error);
        }
        clean_up(&folder, self.kept_backups());
        let _ = fs::remove_dir_all(cache);
        Ok(Applied { pack, backup })
    }

    pub(super) fn cache(&self, id: &str) -> PathBuf {
        self.root.join(CACHE).join(id)
    }
}

/// Downloads the new files and says what each candidate would do to the pack.
/// Files in the mods folder that the pack doesn't know end up in `unchecked`.
pub(super) async fn examine(
    api: &Api,
    pack: Pack,
    candidates: Vec<Candidate>,
    game: &Path,
    cache: &Path,
    progress: Progress<'_>,
) -> Result<UpdateReport> {
    let check = prepare(api, pack, candidates, game, cache, progress).await?;
    finish(&check, &check.best(), cache)
}

/// Downloads the new files to an empty `cache`, to try them out.
async fn prepare(
    api: &Api,
    pack: Pack,
    candidates: Vec<Candidate>,
    game: &Path,
    cache: &Path,
    progress: Progress<'_>,
) -> Result<Check> {
    if cache.exists() {
        fs::remove_dir_all(cache)?;
    }
    fs::create_dir_all(cache)?;
    download_all(api, &to_download(&candidates), cache, progress).await?;
    let plan = Plan {
        pack,
        candidates,
        groups: Vec::new(),
    };
    Check::new(plan, game, cache)
}

/// Saves the plan, so that it can be applied, and reports on it.
fn finish(check: &Check, chosen: &Selection, cache: &Path) -> Result<UpdateReport> {
    fs::write(cache.join(PLAN), serde_json::to_vec(&check.plan)?)?;
    let mut report = check.report(chosen);
    report.unchecked = check.strangers().collect();
    Ok(report)
}

/// Where a file belongs in the copies of the folders that change.
fn inside(staged: &BTreeMap<&str, PathBuf>, file: &PackFile) -> Result<PathBuf> {
    safe_relative(&file.path)?;
    let place = file.path.split_once('/');
    let place = place.and_then(|(folder, name)| Some(staged.get(folder)?.join(name)));
    place.ok_or_else(|| Error::msg(format!("Packyard can't update {}", file.title)))
}

pub(super) fn cached(file: &PackFile) -> String {
    format!("{}.jar", file.sha512.to_lowercase())
}

/// The files in a cache, by their hash.
fn downloaded(cache: &Path) -> HashMap<String, PathBuf> {
    let entries = fs::read_dir(cache).into_iter().flatten().flatten();
    entries
        .filter_map(|e| Some((e.path().file_stem()?.to_str()?.to_owned(), e.path())))
        .collect()
}

pub(super) fn is_mod(file: &PackFile) -> bool {
    Kind::of(file) == Some(Kind::Mod)
}

/// The files that are exactly as Packyard put them there and may be updated.
fn updatable<'a>(pack: &'a Pack, game: &Path) -> Result<(Vec<&'a PackFile>, Vec<Unchecked>)> {
    let (mut files, mut unchecked) = (Vec::new(), Vec::new());
    for file in pack.files.iter().filter(|f| Kind::of(f).is_some()) {
        let reason = if file.pinned {
            Some("You chose not to update it")
        } else {
            why_not(file, game)?
        };
        let Some(reason) = reason else {
            files.push(file);
            continue;
        };
        unchecked.push(Unchecked {
            title: file.title.clone(),
            reason: reason.into(),
        });
    }
    Ok((files, unchecked))
}

/// Why a file can't be replaced, or nothing if it is as Packyard put it there.
pub(super) fn why_not(file: &PackFile, game: &Path) -> Result<Option<&'static str>> {
    let path = game.join(safe_relative(&file.path)?);
    Ok(if !file.is_on() {
        Some("It is switched off")
    } else if !path.is_file() {
        Some("Its file is missing from the pack's folder")
    } else if hash_file(&path)?.1 != file.sha512.to_lowercase() {
        Some("Its file was changed by hand")
    } else {
        None
    })
}

/// A file with its version on Modrinth, if it is there, and a newer one.
struct Newer<'a> {
    file: &'a PackFile,
    kind: Kind,
    now: Option<Version>,
    next: Option<Version>,
}

async fn find_newer<'a>(api: &Api, pack: &Pack, files: &[&'a PackFile]) -> Result<Vec<Newer<'a>>> {
    let hashes: Vec<String> = files.iter().map(|f| f.sha512.to_lowercase()).collect();
    let mut current = HashMap::new();
    if !hashes.is_empty() {
        current = api.versions_by_hash(&hashes).await?;
    }
    let (mut releases, mut any) = (HashMap::new(), HashMap::new());
    for kind in Kind::ALL {
        let all = files.iter().zip(&hashes);
        let all = all.filter(|(f, _)| Kind::of(f) == Some(kind));
        let all: Vec<String> = all.map(|(_, hash)| hash.clone()).collect();
        // Someone who uses a test version gets newer ones offered too.
        let is_test = |h: &&String| current.get(*h).is_some_and(|v| !is_release(v));
        let tests: Vec<String> = all.iter().filter(is_test).cloned().collect();
        let tags = kind.accepted_tags(pack.loader);
        for (hashes, only_releases, found) in [(all, true, &mut releases), (tests, false, &mut any)]
        {
            if !hashes.is_empty() {
                let newest = api.newest_versions(&hashes, &pack.minecraft, tags, only_releases);
                found.extend(newest.await?);
            }
        }
    }

    let mut all = Vec::new();
    for (file, hash) in files.iter().zip(&hashes) {
        let Some(kind) = Kind::of(file) else {
            continue;
        };
        let now = current.get(hash).cloned();
        // Dates are ISO 8601 in UTC, so they sort correctly as text.
        let newer = |v: &&Version| {
            now.as_ref()
                .is_some_and(|now| v.id != now.id && v.date_published > now.date_published)
                && v.fits(&pack.minecraft, kind.accepted_tags(pack.loader))
                && v.main_file()
                    .is_some_and(|f| !f.hashes.sha512.eq_ignore_ascii_case(hash))
        };
        let next = releases.get(hash).filter(newer);
        let next = next.or_else(|| any.get(hash).filter(newer)).cloned();
        all.push(Newer {
            file,
            kind,
            now,
            next,
        });
    }
    Ok(all)
}

/// Everything that has a newer version, with where it came from. That is nothing
/// for the mod loader.
async fn find_candidates<'a>(
    api: &Api,
    pack: &Pack,
    files: &[&'a PackFile],
    unchecked: &mut Vec<Unchecked>,
) -> Result<Vec<(Candidate, Option<Newer<'a>>)>> {
    let mut candidates = Vec::new();
    for newer in find_newer(api, pack, files).await? {
        let Newer { file, kind, .. } = newer;
        let Some(now) = &newer.now else {
            unchecked.push(Unchecked {
                title: file.title.clone(),
                reason: "It isn't on Modrinth".into(),
            });
            continue;
        };
        if let Some(next) = &newer.next {
            let candidate = candidate(api, pack, file, kind, now, next).await?;
            candidates.push((candidate, Some(newer)));
        }
    }

    // Forge and Quilt have no list of versions to look at yet.
    match api.loader_version(pack.loader, &pack.minecraft).await {
        Ok(version) if is_newer(&version, &pack.loader_version) => {
            let candidate = Candidate {
                key: LOADER_KEY.into(),
                file: None,
                test_version: version.contains('-') && !pack.loader_version.contains('-'),
                loader_version: Some(version),
                extras: Vec::new(),
                blocked: None,
                absent: None,
            };
            candidates.push((candidate, None));
        }
        Ok(_) | Err(Error::Message(_)) => {}
        Err(error) => return Err(error),
    }
    Ok(candidates)
}

pub(super) fn is_release(version: &Version) -> bool {
    version.version_type == "release"
}

pub(super) async fn candidate(
    api: &Api,
    pack: &Pack,
    file: &PackFile,
    kind: Kind,
    now: &Version,
    next: &Version,
) -> Result<Candidate> {
    let new_file = next
        .main_file()
        .ok_or_else(|| Error::msg(format!("{} has no file to download", file.title)))?;
    // Only what the new version needs on top of the current one. If something else
    // is missing, the player left it out or uses a replacement.
    let known = |d: &&crate::Dependency| {
        required(&now.dependencies).any(|old| match &d.project_id {
            Some(project) => old.project_id.as_ref() == Some(project),
            None => old.version_id == d.version_id,
        })
    };
    let wanted: Vec<Wanted> = required(&next.dependencies)
        .filter(|d| !known(d) && (d.project_id.is_some() || d.version_id.is_some()))
        .map(|d| Wanted::needed(d, &next.project_id, kind))
        .collect();
    let (mut extras, mut blocked, mut absent) = (Vec::new(), None, None);
    if !wanted.is_empty() {
        match resolve::plan(api, pack, wanted).await {
            Ok(plan) => {
                extras = plan.files;
                absent = plan.absent.first().map(|a| format!("{}.", a.why));
            }
            Err(Error::Message(reason)) => blocked = Some(format!("{reason}.")),
            Err(Error::Network(e)) if e.status().is_some_and(|s| s.as_u16() == 404) => {
                blocked = Some("It needs something that is no longer on Modrinth.".into());
            }
            Err(error) => return Err(error),
        }
    }
    let path = match kind {
        Kind::Mod => format!("{MODS}/{}", safe_file_name(&new_file.filename)?),
        // The game remembers these by file name. With a new name it would switch
        // them off, and forget what the player set for a shader.
        Kind::ResourcePack | Kind::Shader => file.path.clone(),
    };
    Ok(Candidate {
        key: file.path.clone(),
        file: Some(PackFile {
            path,
            version_number: Some(next.version_number.clone()),
            project_id: Some(next.project_id.clone()),
            version_id: Some(next.id.clone()),
            url: new_file.url.clone(),
            sha1: new_file.hashes.sha1.clone(),
            sha512: new_file.hashes.sha512.clone(),
            size: new_file.size,
            dependencies: next.dependencies.clone(),
            ..file.clone()
        }),
        loader_version: None,
        extras,
        blocked,
        absent,
        test_version: !is_release(next) && is_release(now),
    })
}

/// Every new file once, under the name it has in the cache.
fn to_download(candidates: &[Candidate]) -> Vec<PackFile> {
    let mut seen = HashSet::new();
    let usable = candidates.iter().filter(|c| c.blocked.is_none());
    usable
        .flat_map(|c| c.file.iter().chain(&c.extras))
        .filter(|f| seen.insert(f.sha512.to_lowercase()))
        .map(|f| PackFile {
            path: cached(f),
            ..f.clone()
        })
        .collect()
}

/// A plan with the rules of all files involved, to try out selections with.
struct Check {
    plan: Plan,
    /// The mods folder as it is now, including files Packyard didn't put there.
    now: Vec<Installed>,
    /// Rules of new files by their hash.
    new: HashMap<String, Option<Arc<Vec<Mod>>>>,
    known: HashSet<ProblemId>,
    /// Keys of files to leave out, as if they were switched off.
    off: HashSet<String>,
}

impl Check {
    fn new(plan: Plan, game: &Path, cache: &Path) -> Result<Self> {
        let now = mods_in(&plan.pack, game)?;
        let Plan {
            pack, candidates, ..
        } = plan;
        let mut check = Self {
            plan: Plan {
                pack,
                candidates: Vec::new(),
                groups: Vec::new(),
            },
            now,
            new: HashMap::new(),
            known: HashSet::new(),
            off: HashSet::new(),
        };
        for candidate in candidates {
            check.add(candidate, cache);
        }
        let before = check.problems(&Selection::new());
        check.known = before.into_iter().map(|p| p.id).collect();
        Ok(check)
    }

    /// Adds a candidate whose files are in `cache`, and returns its place.
    fn add(&mut self, mut candidate: Candidate, cache: &Path) -> usize {
        if candidate.blocked.is_none() {
            let files = candidate.file.iter().chain(&candidate.extras);
            for file in files.filter(|f| is_mod(f)) {
                if !self.new.contains_key(&file.sha512) {
                    let rules = jar::read(&cache.join(cached(file)), self.plan.pack.loader);
                    self.new
                        .insert(file.sha512.clone(), rules.ok().map(Arc::new));
                }
            }
            // Authors sometimes list what their mod needs for another mod loader.
            let mut files = candidate.file.iter().chain(&candidate.extras);
            if candidate.absent.is_some() && files.any(|f| !is_mod(f) || self.has_no_rules(f)) {
                candidate.blocked = candidate.absent.take();
            }
        }
        self.plan.candidates.push(candidate);
        self.plan.candidates.len() - 1
    }

    /// Files in the mods folder that the pack doesn't know about.
    fn strangers(&self) -> impl Iterator<Item = Unchecked> {
        let listed = |key: &str| self.plan.pack.files.iter().any(|f| f.path == key);
        self.now
            .iter()
            .filter(move |i| !listed(&i.key))
            .map(|i| Unchecked {
                title: i.title.clone(),
                reason: "It was put in the mods folder by hand".into(),
            })
    }

    /// The problems with a selection of updates that the pack doesn't have now.
    fn problems(&self, chosen: &Selection) -> Vec<Problem> {
        let pack = &self.plan.pack;
        let picked: Vec<&Candidate> = chosen.iter().map(|i| &self.plan.candidates[*i]).collect();
        let rules = |file: &PackFile| self.new.get(file.sha512.as_str()).cloned().flatten();
        let mut all = Vec::new();
        for old in self.now.iter().filter(|o| !self.off.contains(&o.key)) {
            let update = picked.iter().find(|c| c.key == old.key);
            all.push(match update.and_then(|c| c.file.as_ref()) {
                Some(file) => installed(&old.key, file, rules(file)),
                None => old.clone(),
            });
        }
        for file in extras(&picked).into_iter().filter(|f| is_mod(f)) {
            all.push(installed(&file.path, file, rules(file)));
        }
        let loader_version = picked.iter().find_map(|c| c.loader_version.as_deref());
        let setup = Setup {
            minecraft: &pack.minecraft,
            loader: pack.loader,
            loader_version: loader_version.unwrap_or(&pack.loader_version),
            installed: all,
        };
        let mut problems = setup.problems();
        problems.retain(|p| !self.known.contains(&p.id));
        problems
    }

    fn fatal(&self, chosen: &Selection) -> Vec<Problem> {
        let mut problems = self.problems(chosen);
        problems.retain(|p| p.fatal);
        problems
    }

    /// The updates that work together, leaving out as few as it can find.
    fn best(&self) -> Selection {
        let usable = |i: &usize| self.plan.candidates[*i].blocked.is_none();
        let all: Selection = (0..self.plan.candidates.len()).filter(usable).collect();
        let mut chosen = all.clone();
        while let Some(problem) = self.fatal(&chosen).into_iter().next() {
            let mut suspects: Vec<usize> = chosen
                .iter()
                .copied()
                .filter(|i| self.is_involved(*i, &problem))
                .collect();
            if suspects.is_empty() {
                suspects = chosen.iter().copied().collect();
            }
            let without = |i: &usize| {
                let mut fewer = chosen.clone();
                fewer.remove(i);
                self.fatal(&fewer).len()
            };
            match suspects.into_iter().min_by_key(without) {
                Some(worst) => chosen.remove(&worst),
                None => break,
            };
        }
        // Something may have been left out for a problem that is gone by now.
        loop {
            let back = all.difference(&chosen).copied().find(|i| {
                let more = chosen.iter().copied().chain([*i]).collect();
                self.fatal(&more).is_empty()
            });
            match back {
                Some(i) => chosen.insert(i),
                None => return chosen,
            };
        }
    }

    fn is_involved(&self, i: usize, problem: &Problem) -> bool {
        let c = &self.plan.candidates[i];
        let extra = |f: &PackFile| problem.involved.contains(&f.path);
        // The old version may have had the mod that is missing now.
        let target = &problem.id.target;
        let old = self.now.iter().find(|n| n.key == c.key);
        let mods = old.and_then(|o| o.mods.as_ref());
        problem.involved.contains(&c.key)
            || c.extras.iter().any(extra)
            || mods.is_some_and(|mods| mods.iter().any(|m| m.answers_to(target)))
    }

    /// Says what each candidate would do, next to the `best` selection.
    fn report(&self, best: &Selection) -> UpdateReport {
        let doubts = self.problems(best);
        let mut updates = Vec::new();
        for (i, c) in self.plan.candidates.iter().enumerate() {
            let mut reasons = Vec::new();
            let risk = if best.contains(&i) {
                let about = doubts.iter().filter(|p| self.is_involved(i, p));
                reasons.extend(about.map(|p| p.text.clone()));
                if c.test_version {
                    reasons.push("It is a test version, not a full release.".into());
                }
                if c.file.as_ref().is_some_and(|f| self.has_no_rules(f)) {
                    reasons.push(
                        "It doesn't say what it needs in a way Packyard can read, so it wasn't checked."
                            .into(),
                    );
                }
                if reasons.is_empty() {
                    Risk::Safe
                } else {
                    Risk::NeedsALook
                }
            } else {
                match &c.blocked {
                    Some(reason) => reasons.push(reason.clone()),
                    None => {
                        let with = best.iter().copied().chain([i]).collect();
                        reasons.extend(self.fatal(&with).into_iter().map(|p| p.text));
                    }
                }
                Risk::WouldBreak
            };
            updates.push(self.update(c, risk, reasons));
        }
        // The safe ones have to be safe without the others too.
        loop {
            let is_safe = |i: &usize| updates[*i].risk == Risk::Safe;
            let safe: Selection = (0..updates.len()).filter(is_safe).collect();
            let problems = self.fatal(&safe);
            let tied = problems.iter().find_map(|p| {
                let mut involved = safe.iter().filter(|i| self.is_involved(**i, p));
                Some((*involved.next()?, &p.text))
            });
            let Some((i, text)) = tied else {
                break;
            };
            updates[i].risk = Risk::NeedsALook;
            updates[i].reasons.push(format!(
                "It has to be updated together with another mod. On its own: {text}"
            ));
        }
        updates.sort_by_key(|u| u.title.to_lowercase());
        let setup = Setup {
            minecraft: &self.plan.pack.minecraft,
            loader: self.plan.pack.loader,
            loader_version: &self.plan.pack.loader_version,
            installed: self.now.clone(),
        };
        let broken = setup.problems().into_iter().filter(|p| p.fatal);
        UpdateReport {
            updates,
            held_back: Vec::new(),
            already_broken: broken.map(|p| p.text).collect(),
            unchecked: Vec::new(),
        }
    }

    fn update(&self, c: &Candidate, risk: Risk, reasons: Vec<String>) -> Update {
        Update {
            key: c.key.clone(),
            title: self.title(c),
            icon_url: c.file.as_ref().and_then(|f| f.icon_url.clone()),
            from: self.old_version(c),
            to: new_version(c),
            risk,
            reasons,
            also_adds: c.extras.iter().map(|f| f.title.clone()).collect(),
            newer: None,
        }
    }

    /// Such as every mod for Forge on Minecraft 1.12.2 and older.
    fn has_no_rules(&self, file: &PackFile) -> bool {
        let mods = self.new.get(file.sha512.as_str()).and_then(|m| m.as_ref());
        is_mod(file) && mods.is_none_or(|m| m.is_empty())
    }

    fn title(&self, c: &Candidate) -> String {
        let loader = || self.plan.pack.loader.name().to_owned();
        c.file.as_ref().map_or_else(loader, |f| f.title.clone())
    }

    fn old_version(&self, c: &Candidate) -> Option<String> {
        let pack = &self.plan.pack;
        if c.file.is_none() {
            return Some(pack.loader_version.clone());
        }
        let old = pack.files.iter().find(|f| f.path == c.key)?;
        old.version_number.clone()
    }

    fn refusal(&self, chosen: &Selection) -> Option<String> {
        let mut blocked = chosen.iter().map(|i| &self.plan.candidates[*i].blocked);
        if let Some(reason) = blocked.find_map(|b| b.clone()) {
            return Some(reason);
        }
        self.fatal(chosen).into_iter().next().map(|p| p.text)
    }

    /// The pack after these updates, what changed, and the files that are new.
    fn outcome(&self, chosen: &Selection) -> (Pack, Vec<Change>, Vec<PackFile>) {
        let mut pack = self.plan.pack.clone();
        let picked: Vec<&Candidate> = chosen.iter().map(|i| &self.plan.candidates[*i]).collect();
        let (mut changes, mut added) = (Vec::new(), Vec::new());
        for c in &picked {
            if c.file.is_none() && c.loader_version.is_none() {
                continue;
            }
            changes.push(Change {
                path: c.file.as_ref().map(|f| f.path.clone()),
                title: self.title(c),
                from: self.old_version(c).or_else(|| Some(String::new())),
                to: new_version(c),
            });
            if let Some(version) = &c.loader_version {
                pack.loader_version = version.clone();
            }
            if let Some(file) = &c.file {
                for old in pack.files.iter_mut().filter(|f| f.path == c.key) {
                    *old = file.clone();
                }
                added.push(file.clone());
            }
        }
        for file in extras(&picked) {
            changes.push(Change {
                path: Some(file.path.clone()),
                title: file.title.clone(),
                from: None,
                to: file.version_number.clone().unwrap_or_default(),
            });
            pack.files.push(file.clone());
            added.push(file.clone());
        }
        (pack, changes, added)
    }
}

/// The mods folder as it is now, including files Packyard didn't put there.
pub(super) fn mods_in(pack: &Pack, game: &Path) -> Result<Vec<Installed>> {
    let read = |path: &Path| jar::read(path, pack.loader).ok().map(Arc::new);
    let mut now = Vec::new();
    for file in pack.files.iter().filter(|f| f.is_active_mod()) {
        let path = game.join(safe_relative(&file.path)?);
        if path.is_file() {
            now.push(installed(&file.path, file, read(&path)));
        }
    }
    let folder = game.join(MODS);
    let entries = folder.is_dir().then(|| fs::read_dir(folder)).transpose()?;
    for entry in entries.into_iter().flatten() {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let key = format!("{MODS}/{name}");
        let listed = pack.files.iter().any(|f| f.path == key);
        if listed || !name.to_lowercase().ends_with(".jar") {
            continue;
        }
        let mods = read(&entry.path());
        let own = mods.iter().flat_map(|m| m.iter()).find(|m| !m.nested);
        now.push(Installed {
            title: own.map_or(name, |m| m.name.clone()),
            key,
            project_id: None,
            version_id: None,
            dependencies: Vec::new(),
            mods,
        });
    }
    Ok(now)
}

pub(super) fn installed(key: &str, file: &PackFile, mods: Option<Arc<Vec<Mod>>>) -> Installed {
    Installed {
        key: key.to_owned(),
        title: file.title.clone(),
        project_id: file.project_id.clone(),
        version_id: file.version_id.clone(),
        dependencies: file.dependencies.clone(),
        mods,
    }
}

fn new_version(c: &Candidate) -> String {
    let file = c.file.as_ref().and_then(|f| f.version_number.clone());
    file.or(c.loader_version.clone()).unwrap_or_default()
}

/// The mods that these updates add, each once.
fn extras<'a>(picked: &[&'a Candidate]) -> Vec<&'a PackFile> {
    let mut seen = HashSet::new();
    let all = picked.iter().flat_map(|c| &c.extras);
    all.filter(|f| seen.insert(&f.project_id)).collect()
}
