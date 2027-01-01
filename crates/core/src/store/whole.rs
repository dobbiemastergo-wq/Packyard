//! Updating a whole modpack, and matching a pack with a friend's.
//!
//! The other pack is first made in a work folder, as if it was installed. Then it
//! is compared with the player's pack and with the files that pack had when it
//! was installed. That tells the player's own changes, which stay, from the
//! pack's. Worlds are never touched.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

use serde::{Deserialize, Serialize};

use super::{
    LEFT_BEHIND, Origin, Snapshot, Source, Store, Unchecked,
    backups::{Change, Swap, clean_up, create_with, discard_snapshot, link},
    download_all,
    importing::unpack,
    merge::{Before, Item, Merge, Merged, PackChange, Target, bare},
    modpacks::fetch_pack_file,
    older::{forget_nan, goes_back},
    origin::Record,
    read_pack,
    settings::{forget_java, java_left_behind},
    share::unpack_code,
    updates::{CACHE, is_mod},
};
use crate::{
    Api, Error, Loader, Pack, PackFile, Progress, Result, Version,
    api::hash_file,
    archive::Archive,
    content::{hash_content, is_content, list_rest},
    jar,
    kind::OFF,
    modpacks::pack_file,
    mrpack::{INDEX, SHARED_FOLDERS},
    paths::{safe_file_name, safe_relative},
    share_code,
};

const PLAN: &str = "plan.json";
/// Never part of an update, whatever the pack has in them.
const PERSONAL: [&str; 3] = ["saves", "screenshots", "backups"];

/// Where the new version of a pack comes from.
#[derive(Debug, Clone)]
pub enum NewPack {
    /// The id of a version on Modrinth.
    Modrinth(String),
    Code(String),
    /// A `.mrpack` file.
    File(PathBuf),
}

/// A version of a modpack on Modrinth.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PackVersion {
    pub id: String,
    pub number: String,
    pub minecraft: Vec<String>,
    pub is_release: bool,
}

/// The versions on Modrinth that are newer than the player's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NewerVersions {
    /// Newest first.
    pub versions: Vec<PackVersion>,
    /// The id of the one that fits best.
    pub best: Option<String>,
}

/// The versions of a pack's basics before and after.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Basics {
    pub version: String,
    pub minecraft: String,
    pub loader: Loader,
    pub loader_version: String,
}

/// What an update of the whole pack would do.
#[derive(Debug, Serialize)]
pub struct WholeReport {
    /// What the other pack is called.
    pub name: String,
    pub from: Basics,
    pub to: Basics,
    pub changes: Vec<PackChange>,
    pub yours: Vec<String>,
    pub stays_out: Vec<String>,
    pub left_out: Vec<Unchecked>,
    pub unknown: Vec<String>,
    pub warnings: Vec<String>,
    /// How many settings files change.
    pub settings: usize,
    /// How many both the player, or the game, and the pack changed.
    pub settings_kept: usize,
    /// How many files of the code are no longer on Modrinth.
    pub missing: usize,
    /// The version of the pack's own Java, if the update stops using it because it
    /// can't run the new Minecraft.
    pub old_java: Option<u32>,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct WholeChoices {
    /// When matching, keep the mods the friend doesn't have.
    pub keep_extra: bool,
    /// Use the pack's settings where the player has others.
    pub pack_settings: bool,
}

#[derive(Debug, Serialize)]
pub struct WholeApplied {
    pub pack: Pack,
    /// Going back to this backup undoes it.
    pub backup: Snapshot,
    pub left_out: Vec<Unchecked>,
}

#[derive(Serialize, Deserialize)]
struct Plan {
    /// The pack as it was when it was checked.
    pack: Pack,
    /// Its content as it really is in the folder.
    ours: Vec<PackFile>,
    next: Pack,
    theirs: Vec<PackFile>,
    before: Vec<Before>,
    /// When each version came out, by the hash of its file.
    dates: HashMap<String, String>,
    adapted: HashMap<String, Option<PackFile>>,
    is_code: bool,
    gone: HashSet<String>,
    matching: bool,
}

/// The ids of the modpack that a pack was made from, and of its version.
pub(super) async fn on_modrinth(api: &Api, pack: &Pack) -> Result<Option<(String, String)>> {
    Ok(match pack.origin.as_ref().map(|o| &o.source) {
        Some(Source::Modrinth { project, version }) => Some((project.clone(), version.clone())),
        // The file can still be one that was downloaded from there.
        Some(Source::File { sha512, .. }) => {
            let found = api.versions_by_hash(std::slice::from_ref(sha512)).await?;
            found.into_values().next().map(|v| (v.project_id, v.id))
        }
        _ => None,
    })
}

impl Store {
    /// Nothing if the pack didn't come from Modrinth.
    pub async fn newer_versions(&self, api: &Api, id: &str) -> Result<Option<NewerVersions>> {
        let pack = self.get(id)?;
        let Some((project, version)) = on_modrinth(api, &pack).await? else {
            return Ok(None);
        };
        let url = api.modrinth(&format!("/project/{project}/version"));
        let mut all: Vec<Version> = match api.get(url, &[]).await {
            Ok(all) => all,
            // The modpack was taken down.
            Err(error) if error.is_not_found() => return Ok(None),
            Err(error) => return Err(error),
        };
        all.retain(|v| pack_file(v).is_some());
        let current = all.iter().find(|v| v.id == version).cloned();
        // Dates are ISO 8601 in UTC, so they sort correctly as text.
        all.retain(|v| {
            v.id != version
                && current
                    .as_ref()
                    .is_none_or(|c| v.date_published > c.date_published)
        });
        all.sort_by(|a, b| b.date_published.cmp(&a.date_published));
        let is_release = |v: &Version| v.version_type == "release";
        let wants_tests = current.is_some_and(|c| !is_release(&c));
        let best = all
            .iter()
            .filter(|v| is_release(v) || wants_tests)
            .max_by_key(|v| (v.game_versions.contains(&pack.minecraft), &v.date_published));
        Ok(Some(NewerVersions {
            best: best.map(|v| v.id.clone()),
            versions: all
                .iter()
                .map(|v| PackVersion {
                    id: v.id.clone(),
                    number: v.version_number.clone(),
                    minecraft: v.game_versions.clone(),
                    is_release: is_release(v),
                })
                .collect(),
        }))
    }

    /// The modpack's own version for another Minecraft, if it has one. Its mods
    /// and settings were put together for that, which is more than can be said
    /// for the pack's mods moved one by one.
    pub async fn own_edition(
        &self,
        api: &Api,
        id: &str,
        (minecraft, loader): (&str, Loader),
    ) -> Result<Option<PackVersion>> {
        let pack = self.get(id)?;
        if pack.minecraft == minecraft {
            return Ok(None);
        }
        let Some((project, _)) = on_modrinth(api, &pack).await? else {
            return Ok(None);
        };
        let url = api.modrinth(&format!("/project/{project}/version"));
        let all: Vec<Version> = match api.get(url, &[]).await {
            Ok(all) => all,
            Err(error) if error.is_not_found() => return Ok(None),
            Err(error) => return Err(error),
        };
        let fits = |v: &&Version| {
            v.game_versions.iter().any(|g| g == minecraft)
                && v.loaders
                    .iter()
                    .any(|l| l.eq_ignore_ascii_case(loader.name()))
                && pack_file(v).is_some()
        };
        let best = all
            .iter()
            .filter(fits)
            .max_by_key(|v| (v.version_type == "release", &v.date_published));
        Ok(best.map(|v| PackVersion {
            id: v.id.clone(),
            number: v.version_number.clone(),
            minecraft: v.game_versions.clone(),
            is_release: v.version_type == "release",
        }))
    }

    /// Says what updating to this pack would do. It downloads the pack to do so,
    /// but changes nothing.
    pub async fn check_whole(
        &self,
        api: &Api,
        id: &str,
        new: NewPack,
        progress: Progress<'_>,
    ) -> Result<WholeReport> {
        self.prepare(api, id, new, false, progress).await
    }

    /// Says how a pack's mods differ from those in a friend's code.
    pub async fn compare(
        &self,
        api: &Api,
        id: &str,
        code: &str,
        progress: Progress<'_>,
    ) -> Result<WholeReport> {
        let code = NewPack::Code(code.to_owned());
        self.prepare(api, id, code, true, progress).await
    }

    async fn prepare(
        &self,
        api: &Api,
        id: &str,
        new: NewPack,
        matching: bool,
        progress: Progress<'_>,
    ) -> Result<WholeReport> {
        let folder = self.folder(id)?;
        let pack = read_pack(&folder)?;
        let game = folder.join("files");
        let work = self.work(id);
        if work.exists() {
            fs::remove_dir_all(&work)?;
        }
        let made = work.join("new");
        fs::create_dir_all(&made)?;

        // Most files are usually the same, so they aren't downloaded again.
        let ours = hashes(&game).await?;
        let local = ours
            .iter()
            .map(|(path, hash)| (hash.clone(), game.join(path)));
        let near = api.with_local(local.collect());
        let mut gone = HashSet::new();
        let is_code = matches!(new, NewPack::Code(_));
        let next = match new {
            NewPack::Modrinth(version) => {
                let version = api.version(&version).await?;
                let source = Source::Modrinth {
                    project: version.project_id.clone(),
                    version: version.id.clone(),
                };
                let file = fetch_pack_file(api, &version, &work).await?;
                unpack(&near, &file, &made, source, progress).await?.pack
            }
            NewPack::File(file) => {
                if Archive::open(&file)?.folder_with(INDEX).is_none() {
                    return Err(Error::msg("Choose a Modrinth pack (.mrpack) file"));
                }
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                let source = Source::File {
                    name: name.into_owned(),
                    sha512: hash_file(&file)?.1,
                };
                unpack(&near, &file, &made, source, progress).await?.pack
            }
            NewPack::Code(code) => {
                let next = unpack_code(&near, &code, &made, progress).await?;
                let there: HashSet<_> = next
                    .files
                    .iter()
                    .filter_map(|f| f.version_id.clone())
                    .collect();
                let all = share_code::read(&code)?.files.into_iter();
                gone.extend(all.map(|e| e.version_id).filter(|v| !there.contains(v)));
                next
            }
        };

        let theirs = hashes(&made.join("files")).await?;
        let record = pack.origin.as_ref().and_then(|o| o.files(&folder));
        let before = record.unwrap_or_default();
        let before = before.iter().filter(|(path, _)| is_content(path));
        let all = ours.iter().chain(&theirs).map(|(_, hash)| hash.clone());
        let all: HashSet<String> = all.chain(before.clone().map(|(_, h)| h.clone())).collect();
        let mut known = HashMap::new();
        if !all.is_empty() {
            known = api
                .versions_by_hash(&all.into_iter().collect::<Vec<_>>())
                .await?;
        }
        let mut plan = Plan {
            ours: content_of(api, &pack, &game, &ours).await?,
            theirs: content_of(api, &next, &made.join("files"), &theirs).await?,
            before: before
                .map(|(path, hash)| Before {
                    path: path.clone(),
                    sha512: hash.clone(),
                    project_id: known.get(hash).map(|v| v.project_id.clone()),
                })
                .collect(),
            dates: known
                .iter()
                .map(|(hash, v)| (hash.clone(), v.date_published.clone()))
                .collect(),
            pack,
            next,
            adapted: HashMap::new(),
            is_code,
            gone,
            matching,
        };
        plan.adapted = adapt(api, &plan, &known, &folder, &work).await?;
        let files: Vec<PackFile> = plan.adapted.values().flatten().map(stored).collect();
        if !files.is_empty() {
            download_all(api, &files, &work.join("adapted"), progress).await?;
        }
        fs::write(work.join(PLAN), serde_json::to_vec(&plan)?)?;

        let merged = plan.merge(&folder, &work, WholeChoices::default());
        let settings = plan.settings(&folder, &work, false)?;
        let basics = |pack: &Pack| Basics {
            version: pack.version.clone(),
            minecraft: pack.minecraft.clone(),
            loader: pack.loader,
            loader_version: pack.loader_version.clone(),
        };
        let old_java = java_left_behind(&folder, &plan.pack.minecraft, &plan.next.minecraft)?;
        Ok(WholeReport {
            old_java,
            name: plan.next.name.clone(),
            from: basics(&plan.pack),
            to: Basics {
                loader_version: merged.loader_version,
                ..basics(&plan.next)
            },
            changes: merged.changes,
            yours: merged.yours,
            stays_out: merged.stays_out,
            left_out: merged.left_out,
            unknown: merged.unknown,
            warnings: merged.warnings,
            settings: settings.changed(),
            settings_kept: settings.kept,
            missing: plan.gone.len(),
        })
    }

    /// Does what the last check said, after making a backup. Either all of it
    /// happens or nothing.
    pub fn apply_whole(&self, id: &str, choices: WholeChoices) -> Result<WholeApplied> {
        let folder = self.ready(id)?;
        let game = folder.join("files");
        let work = self.work(id);
        let again = || Error::msg("The pack has changed since the check. Check again.");
        let plan = fs::read(work.join(PLAN)).map_err(|_| again())?;
        let plan: Plan = serde_json::from_slice(&plan)?;
        let same = |f: &&PackFile| game.join(&f.path).is_file();
        if plan.pack != read_pack(&folder)? || !plan.ours.iter().all(|f| same(&f)) {
            return Err(again());
        }
        let merged = plan.merge(&folder, &work, choices);
        let settings = plan.settings(&folder, &work, choices.pack_settings)?;

        // What leaves and what comes, as paths in the game folder.
        let mut delete = settings.delete.clone();
        let mut put = settings.put.clone();
        let stays = |f: &PackFile| {
            let same =
                |(new, _): &&(PackFile, PathBuf)| new.path == f.path && new.sha512 == f.sha512;
            merged.files.iter().find(same).is_some()
        };
        delete.extend(
            plan.ours
                .iter()
                .filter(|f| !stays(f))
                .map(|f| f.path.clone()),
        );
        let had = |f: &PackFile| {
            plan.ours
                .iter()
                .any(|o| o.path == f.path && o.sha512 == f.sha512)
        };
        let new = merged.files.iter().filter(|(f, _)| !had(f));
        put.extend(new.map(|(f, from)| (from.clone(), f.path.clone())));

        let pack = plan.outcome(&merged, &settings, &folder, &work)?;
        let changes = plan.changes(&merged, &pack);
        let touched = delete.iter().chain(put.iter().map(|(_, to)| to));
        let mut touched: BTreeSet<&str> =
            touched.filter_map(|p| Some(p.split_once('/')?.0)).collect();
        // Settings that the game wrote stay, and an older mod may not read them.
        let older = goes_back(&plan.pack.minecraft, &pack.minecraft);
        if older && game.join("config").is_dir() {
            touched.insert("config");
        }
        let mut swap = Swap::begin(&folder)?;
        let mut staged = BTreeMap::new();
        for name in &touched {
            let target = swap.stage(name)?;
            link(&game.join(name), &target)?;
            staged.insert(*name, target);
        }
        let inside = |path: &str| -> Result<PathBuf> {
            safe_relative(path)?;
            let place = path.split_once('/');
            let place = place.and_then(|(top, rest)| Some(staged.get(top)?.join(rest)));
            place.ok_or_else(|| Error::msg(format!("This update can't change {path}")))
        };
        for path in &delete {
            let target = inside(path)?;
            if target.is_file() {
                fs::remove_file(target)?;
            }
        }
        for (from, path) in &put {
            let target = inside(path)?;
            if target.exists() {
                return Err(Error::msg(format!(
                    "Nothing was changed, because there is already another file called {path}"
                )));
            }
            fs::create_dir_all(target.parent().unwrap_or(&game))?;
            fs::copy(from, target)?;
        }
        if let Some(config) = staged.get("config").filter(|_| older) {
            forget_nan(config)?;
        }

        let reason = if plan.matching {
            "Before matching with a friend".to_owned()
        } else {
            format!("Before updating {}", plan.pack.name)
        };
        let more = touched.iter().filter(|n| !SHARED_FOLDERS.contains(n));
        let more: Vec<String> = more.map(|n| (*n).to_owned()).collect();
        let backup = create_with(&folder, &reason, false, changes, &more)?;
        let old_java = java_left_behind(&folder, &plan.pack.minecraft, &pack.minecraft)?;
        if let Err(error) = swap.finish(&pack) {
            discard_snapshot(&folder, &backup);
            return Err(error);
        }
        if old_java.is_some() {
            forget_java(&folder)?;
        }
        clean_up(&folder, self.kept_backups());
        let _ = fs::remove_dir_all(work);
        Ok(WholeApplied {
            pack,
            backup,
            left_out: merged.left_out,
        })
    }

    fn work(&self, id: &str) -> PathBuf {
        self.root.join(CACHE).join(format!("{id}-whole"))
    }
}

async fn hashes(game: &Path) -> Result<Vec<(String, String)>> {
    let game = game.to_owned();
    let found = tokio::task::spawn_blocking(move || hash_content(&game)).await;
    found.map_err(io::Error::from)?
}

/// Everything in the content folders as it is now, also what the pack doesn't
/// list or what was changed by hand.
async fn content_of(
    api: &Api,
    pack: &Pack,
    game: &Path,
    hashed: &[(String, String)],
) -> Result<Vec<PackFile>> {
    let mut files = pack.files.clone();
    list_rest(api, &mut files, game, pack.loader).await?;
    let hashes: HashMap<&str, &str> = hashed
        .iter()
        .map(|(p, h)| (p.as_str(), h.as_str()))
        .collect();
    Ok(files
        .into_iter()
        .filter_map(|mut file| {
            let hash = *hashes.get(file.path.as_str())?;
            if !file.sha512.eq_ignore_ascii_case(hash) {
                (file.version_number, file.version_id) = (None, None);
                file.url = String::new();
                file.sha1 = hash_file(&game.join(&file.path)).ok()?.0;
            }
            file.sha512 = hash.to_owned();
            Some(file)
        })
        .collect())
}

/// Finds versions of the player's own mods for the pack's new Minecraft or loader.
async fn adapt(
    api: &Api,
    plan: &Plan,
    known: &HashMap<String, Version>,
    folder: &Path,
    work: &Path,
) -> Result<HashMap<String, Option<PackFile>>> {
    let mut found = HashMap::new();
    let (now, next) = (&plan.pack, &plan.next);
    if (&now.minecraft, now.loader) == (&next.minecraft, next.loader) {
        return Ok(found);
    }
    let items = plan.items(folder, work);
    let own = plan.as_merge(&items, WholeChoices::default());
    let own = own.added_by_player().into_iter();
    for file in own.map(|i| &i.file).filter(|f| is_mod(f)) {
        let tags = next.loader.accepted_tags();
        let version = known.get(&file.sha512);
        if version.is_some_and(|v| v.fits(&next.minecraft, tags)) {
            continue;
        }
        let Some(version) = version else {
            // Only the file itself can tell.
            let mods = jar::read(&folder.join("files").join(&file.path), next.loader);
            if now.loader != next.loader && mods.unwrap_or_default().is_empty() {
                found.insert(file.path.clone(), None);
            }
            continue;
        };
        let best = api
            .best_version(&version.project_id, &next.minecraft, tags)
            .await?;
        let other = best.as_ref().and_then(|v| Some((v, v.main_file()?)));
        let other = other.map(|(version, new)| {
            let off = if file.is_on() { "" } else { OFF };
            Ok::<_, Error>(PackFile {
                path: format!("mods/{}{off}", safe_file_name(&new.filename)?),
                version_number: Some(version.version_number.clone()),
                project_id: Some(version.project_id.clone()),
                version_id: Some(version.id.clone()),
                url: new.url.clone(),
                sha1: new.hashes.sha1.clone(),
                sha512: new.hashes.sha512.to_lowercase(),
                size: new.size,
                dependencies: version.dependencies.clone(),
                ..file.clone()
            })
        });
        found.insert(file.path.clone(), other.transpose()?);
    }
    Ok(found)
}

/// The same file, under the name it has in the work folder.
fn stored(file: &PackFile) -> PackFile {
    PackFile {
        path: format!("{}.jar", file.sha512),
        ..file.clone()
    }
}

struct Items {
    ours: Vec<Item>,
    theirs: Vec<Item>,
    adapted: HashMap<String, Option<Item>>,
}

/// What happens with the files that aren't content.
#[derive(Default)]
struct Settings {
    /// Where to get each file, and its path in the game folder.
    put: Vec<(PathBuf, String)>,
    delete: Vec<String>,
    kept: usize,
}

impl Settings {
    fn changed(&self) -> usize {
        let put = self.put.iter().map(|(_, to)| to);
        let all = put.chain(&self.delete).map(|path| path.to_lowercase());
        all.collect::<HashSet<_>>().len()
    }
}

impl Plan {
    fn items(&self, folder: &Path, work: &Path) -> Items {
        let item = |file: &PackFile, at: PathBuf, loader| Item {
            date: self.dates.get(&file.sha512).cloned(),
            mods: is_mod(file)
                .then(|| jar::read(&at, loader).ok().map(Arc::new))
                .flatten(),
            file: file.clone(),
            at,
        };
        // The player's own mods are read the way the new loader would.
        let loader = self.next.loader;
        let (game, new) = (folder.join("files"), work.join("new").join("files"));
        let ours = self.ours.iter();
        let theirs = self.theirs.iter();
        let adapted = self.adapted.iter().map(|(path, file)| {
            let at = |f: &PackFile| work.join("adapted").join(stored(f).path);
            let new = file.as_ref().map(|f| item(f, at(f), loader));
            (path.clone(), new)
        });
        Items {
            ours: ours.map(|f| item(f, game.join(&f.path), loader)).collect(),
            theirs: theirs.map(|f| item(f, new.join(&f.path), loader)).collect(),
            adapted: adapted.collect(),
        }
    }

    fn as_merge<'a>(&'a self, items: &'a Items, choices: WholeChoices) -> Merge<'a> {
        fn target(pack: &Pack) -> Target<'_> {
            Target {
                minecraft: &pack.minecraft,
                loader: pack.loader,
                loader_version: &pack.loader_version,
            }
        }
        Merge {
            now: target(&self.pack),
            next: target(&self.next),
            ours: &items.ours,
            theirs: &items.theirs,
            before: &self.before,
            adapted: &items.adapted,
            is_code: self.is_code,
            gone: &self.gone,
            matching: self.matching,
            keep_extra: choices.keep_extra,
        }
    }

    fn merge(&self, folder: &Path, work: &Path, choices: WholeChoices) -> Merged {
        let mut items = self.items(folder, work);
        let mut rest = Vec::new();
        if self.matching {
            // Resource packs and shaders don't keep anyone from joining.
            let (mods, other) = items.ours.into_iter().partition(|i| is_mod(&i.file));
            (items.ours, rest) = (mods, other);
            items.theirs.retain(|i| is_mod(&i.file));
        }
        let mut merged = self.as_merge(&items, choices).run();
        merged
            .files
            .extend(rest.into_iter().map(|i| (i.file, i.at)));
        merged
    }

    /// Settings, scripts and the like. The pack's changes are taken over, except
    /// in files that the player or the game changed too.
    fn settings(&self, folder: &Path, work: &Path, pack_settings: bool) -> Result<Settings> {
        let mut found = Settings::default();
        if self.is_code {
            // A code says nothing about them.
            return Ok(found);
        }
        let game = folder.join("files");
        // Windows doesn't tell capitals apart, so neither does this.
        let by_name = |origin: Option<&Origin>, folder: &Path| {
            let files = origin.and_then(|o| o.files(folder)).unwrap_or_default();
            let files = files.into_iter().filter(|(path, _)| is_setting(path));
            files
                .map(|(path, hash)| (path.to_lowercase(), (path, hash)))
                .collect::<BTreeMap<_, _>>()
        };
        let before = by_name(self.pack.origin.as_ref(), folder);
        let made = work.join("new");
        let next = by_name(self.next.origin.as_ref(), &made);
        let names: BTreeSet<&String> = before.keys().chain(next.keys()).collect();
        for name in names {
            let (old, new) = (before.get(name), next.get(name));
            let hash = |side: Option<&(String, String)>| side.map(|(_, hash)| hash.clone());
            let Some((path, _)) = new.or(old) else {
                continue;
            };
            let at = game.join(safe_relative(path)?);
            let mine = at.is_file().then(|| hash_file(&at)).transpose()?;
            let mine = mine.map(|(_, sha512)| sha512);
            if mine == hash(new) || (mine.is_some() && hash(old) == hash(new)) {
                continue;
            }
            let changed = mine.is_some() && mine != hash(old);
            if changed && !(pack_settings && new.is_some()) {
                found.kept += usize::from(new.is_some());
                continue;
            }
            // Someone who deletes a settings file wants the pack's again.
            if mine.is_some() {
                found.delete.push(path.clone());
            }
            if new.is_some() {
                let from = made.join("files").join(safe_relative(path)?);
                found.put.push((from, path.clone()));
            }
        }
        Ok(found)
    }

    /// The pack afterwards.
    fn outcome(
        &self,
        merged: &Merged,
        settings: &Settings,
        folder: &Path,
        work: &Path,
    ) -> Result<Pack> {
        let mut files: Vec<PackFile> = merged.files.iter().map(|(f, _)| f.clone()).collect();
        let mut names: HashSet<String> = files.iter().map(|f| bare(&f.path)).collect();
        let came = |f: &&PackFile| settings.put.iter().any(|(_, to)| *to == f.path);
        let left = |f: &&PackFile| {
            settings.delete.contains(&f.path) || !folder.join("files").join(&f.path).is_file()
        };
        let other = |f: &&PackFile| !is_content(&f.path);
        let new = self.next.files.iter().filter(other).filter(came);
        let old = self.pack.files.iter().filter(other).filter(|f| !left(f));
        for file in new.chain(old) {
            if names.insert(bare(&file.path)) {
                files.push(file.clone());
            }
        }

        let mut pack = Pack {
            minecraft: self.next.minecraft.clone(),
            loader: self.next.loader,
            loader_version: merged.loader_version.clone(),
            files,
            ..self.pack.clone()
        };
        if self.matching {
            return Ok(pack);
        }
        let Some(origin) = &self.next.origin else {
            return Ok(pack);
        };
        let mut record: Record = origin.files(&work.join("new")).unwrap_or_default();
        if self.is_code {
            // Remember the settings from the last source that had any.
            let old = self.pack.origin.as_ref().and_then(|o| o.files(folder));
            let old = old.unwrap_or_default().into_iter();
            record.extend(old.filter(|(path, _)| !is_content(path)));
        } else {
            pack.version = self.next.version.clone();
        }
        pack.origin = Some(Origin::save_files(folder, origin.source.clone(), &record)?);
        Ok(pack)
    }

    /// What the backup says about this update.
    fn changes(&self, merged: &Merged, pack: &Pack) -> Vec<Change> {
        let mut changes = Vec::new();
        let old = &self.pack;
        for (title, from, to) in [
            ("Minecraft", &old.minecraft, &pack.minecraft),
            (
                pack.loader.name(),
                &old.loader_version,
                &pack.loader_version,
            ),
            (old.name.as_str(), &old.version, &pack.version),
        ] {
            if from != to {
                changes.push(Change {
                    path: None,
                    title: title.to_owned(),
                    from: Some(from.clone()),
                    to: to.clone(),
                });
            }
        }
        changes.extend(merged.changes.iter().map(|c| Change {
            path: c.path.clone(),
            title: c.title.clone(),
            from: c.from.clone(),
            to: c.to.clone().unwrap_or_default(),
        }));
        changes
    }
}

/// Files that an update may change besides content. Loose files in the game folder
/// are the player's: controls, video settings and the list of servers.
fn is_setting(path: &str) -> bool {
    let Some((top, _)) = path.split_once('/') else {
        return false;
    };
    let is = |name: &&str| name.eq_ignore_ascii_case(top);
    !is_content(path) && !PERSONAL.iter().chain(&LEFT_BEHIND).any(is)
}
