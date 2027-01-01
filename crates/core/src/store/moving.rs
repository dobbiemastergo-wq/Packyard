//! Moving a pack to another Minecraft version or mod loader. Like with updates,
//! the new files are downloaded beside the pack and their rules are checked
//! before anything changes.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    Applied, Snapshot, Store,
    backups::{Change, Swap, WORLDS, clean_up, create, discard_snapshot, folders_in, link},
    bring_over::{LEFT_BEHIND, copy_game},
    download_all,
    mod_groups::MOD_GROUPS,
    origin,
    own_picture::LOOKED,
    read_pack, resource_packs,
    settings::{COVER, ICON, PICTURE, SETTINGS},
    switching::switched,
    updates::{CACHE, cached, installed, is_release},
    write_pack,
};
use crate::{
    Api, Dependency, Error, Loader, Pack, PackFile, Progress, Result, Version,
    api::hash_file,
    content::{hash_content, recognise, unknown},
    jar::{self, Mod},
    kind::{Kind, OFF},
    paths::{safe_file_name, safe_relative},
    resolve::{self, Wanted, plan_all, required},
    rules::{Installed, Problem, ProblemId, Setup},
    versions::is_newer,
};

use super::following::FOLLOWING;
use super::older::{forget_nan, goes_back};
use super::settings::{forget_java, java_left_behind};

const PLAN: &str = "plan.json";
const MODS: &str = "mods";
const CONFIG: &str = "config";
/// What a copy takes along from beside the game folder: how the pack looks, how
/// it is started, the groups of its mods and the collection it follows.
pub(super) const BESIDE: [&str; 7] = [
    SETTINGS, PICTURE, ICON, COVER, LOOKED, MOD_GROUPS, FOLLOWING,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fate {
    Works,
    /// It comes along, but something about it deserves attention.
    NeedsALook,
    /// It can't be used after the move.
    LeftOut,
    /// Nothing that comes along needs it.
    NotNeeded,
}

#[derive(Debug, Clone, Serialize)]
pub struct MovedMod {
    pub title: String,
    pub icon_url: Option<String>,
    pub from: Option<String>,
    /// Nothing if it doesn't come along.
    pub to: Option<String>,
    pub fate: Fate,
    pub reasons: Vec<String>,
    /// The project that has no version, so that a community version can be
    /// looked for.
    pub missing: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MoveReport {
    pub minecraft: String,
    pub loader: Loader,
    pub loader_version: String,
    /// The new Minecraft version is older, which can break worlds.
    pub older: bool,
    pub worlds: Vec<String>,
    pub mods: Vec<MovedMod>,
    /// Titles of mods that have to be added for the others.
    pub also_adds: Vec<String>,
    /// The resource packs and shaders. They all come along.
    pub packs: Vec<MovedMod>,
    /// The version of the pack's own Java, if the move stops using it because it
    /// can't run the new Minecraft.
    pub old_java: Option<u32>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Plan {
    /// The pack as it was when it was checked, and what was in its mods folder.
    pub(super) before: Pack,
    folder: BTreeSet<String>,
    pub(super) after: Pack,
    /// Paths of the files that go away.
    remove: Vec<String>,
    add: Vec<PackFile>,
    changes: Vec<Change>,
    /// What a test start found: mods that have to be switched off, and settings
    /// files that have to start over, both by their path in the game folder.
    #[serde(default)]
    pub(super) off: Vec<String>,
    #[serde(default)]
    pub(super) reset: Vec<String>,
}

/// A mod that is in the pack now.
struct Mover {
    old: PackFile,
    /// Whether `pack.json` has it, or it was put in the folder by hand.
    listed: bool,
    /// The file it will have. It is the old one if that also works.
    new: Option<PackFile>,
    /// The file is in the mods folder already.
    keep: bool,
    /// Other mods that have to be added for it.
    extras: Vec<PackFile>,
    /// What deserves attention.
    doubts: Vec<String>,
    /// Why it can't come along.
    out: Option<String>,
    /// There is no version of it at all.
    no_version: bool,
}

impl Mover {
    fn is_on(&self) -> bool {
        !self.old.path.ends_with(OFF)
    }
}

type Rules = Option<Arc<Vec<Mod>>>;

impl Store {
    /// Finds out which mods can move along to another Minecraft version or mod
    /// loader. It downloads the new files to do so, but changes nothing.
    pub async fn check_move(
        &self,
        api: &Api,
        id: &str,
        (minecraft, loader): (&str, Loader),
        chosen: Option<&str>,
        // Community versions to use for mods without one: by the project they replace.
        stand_ins: BTreeMap<String, String>,
        progress: Progress<'_>,
    ) -> Result<MoveReport> {
        let folder = self.folder(id)?;
        let before = read_pack(&folder)?;
        let chosen = chosen.filter(|v| !v.is_empty());
        let same = before.minecraft == minecraft && before.loader == loader;
        let unchanged = || Error::msg("The pack already uses these");
        if same && chosen == Some(before.loader_version.as_str()) {
            return Err(unchanged());
        }
        if !self.missing(id)?.is_empty() {
            return Err(Error::msg(
                "This pack is still missing files. Add or skip those first.",
            ));
        }
        let mut loader_version = api.chosen_loader_version(loader, minecraft, chosen).await?;
        // The same Fabric Loader runs every Minecraft version, so it never has to go back.
        let newer = is_newer(&before.loader_version, &loader_version);
        if chosen.is_none() && loader == Loader::Fabric && before.loader == loader && newer {
            loader_version = before.loader_version.clone();
        }
        // The recommended one can be what the pack has.
        if same && loader_version == before.loader_version {
            return Err(unchanged());
        }
        let mut target = Pack {
            minecraft: minecraft.to_owned(),
            loader,
            loader_version,
            ..before.clone()
        };
        target.stand_ins.extend(stand_ins);
        let cache = self.move_cache(id);
        if cache.exists() {
            fs::remove_dir_all(&cache)?;
        }
        fs::create_dir_all(&cache)?;

        let game = folder.join("files");
        let seen = files_in(&game.join(MODS))?;
        let mut movers = find_versions(api, &before, &target, &game).await?;
        add_needed(api, &before, &mut target, &mut movers).await?;
        let packs = find_packs(api, &target, &before, &game).await?;
        let mut downloads = to_download(&movers);
        downloads.extend(
            packs
                .iter()
                .filter_map(|p| p.new.as_ref())
                .map(|f| PackFile {
                    path: cached(f),
                    ..f.clone()
                }),
        );
        download_all(api, &downloads, &cache, progress).await?;

        let check = Check::new(&before, &target, &game, &cache, &movers);
        let verdict = check.verdict(&movers);
        for (i, reason) in verdict.out {
            movers[i].out = Some(reason);
        }
        for (i, doubt) in verdict.doubts {
            movers[i].doubts.push(doubt);
        }
        let mut plan = plan(before, target, seen, &movers);
        for pack in &packs {
            plan.replace(pack);
        }
        fs::write(cache.join(PLAN), serde_json::to_vec(&plan)?)?;

        let mut mods: Vec<MovedMod> = movers.iter().map(outcome).collect();
        mods.sort_by_key(|m| m.title.to_lowercase());
        let extras = extras(movers.iter().filter(|m| m.out.is_none()));
        Ok(MoveReport {
            older: goes_back(&plan.before.minecraft, &plan.after.minecraft),
            worlds: folders_in(&game.join(WORLDS))?,
            mods,
            also_adds: extras.into_iter().map(|f| f.title.clone()).collect(),
            packs: packs.iter().map(OtherPack::outcome).collect(),
            old_java: java_left_behind(&folder, &plan.before.minecraft, minecraft)?,
            minecraft: plan.after.minecraft,
            loader,
            loader_version: plan.after.loader_version,
        })
    }

    /// Changes the pack in the way that was found by the last check, after making a
    /// backup. Either all of it is done or nothing changes.
    pub fn move_pack(
        &self,
        id: &str,
        minecraft: &str,
        loader: Loader,
        fixes: bool,
    ) -> Result<Applied> {
        let folder = self.ready(id)?;
        let (mut plan, cache) = self.move_plan(id, &folder, minecraft, loader)?;
        if !fixes {
            plan.off.clear();
            plan.reset.clear();
        }
        let game = folder.join("files");
        let mut swap = Swap::begin(&folder)?;
        let mut staged = PathBuf::new();
        for name in plan.folders() {
            let target = swap.stage(name)?;
            if game.join(name).is_dir() {
                link(&game.join(name), &target)?;
            }
            staged = target.with_file_name("");
        }
        let config = game.join(CONFIG);
        let older = goes_back(&plan.before.minecraft, &plan.after.minecraft);
        if (older || !plan.reset.is_empty()) && config.is_dir() {
            let target = swap.stage(CONFIG)?;
            link(&config, &target)?;
            if older {
                forget_nan(&target)?;
            }
        }
        change_files(&plan, &cache, &staged)?;
        plan.fix(&staged)?;
        let reason = format!("Before changing to {}", target_name(&plan.after));
        let backup: Snapshot = create(&folder, &reason, false, plan.changes)?;
        let (from, to) = (&plan.before.minecraft, &plan.after.minecraft);
        let old_java = java_left_behind(&folder, from, to)?;
        if let Err(error) = swap.finish(&plan.after) {
            discard_snapshot(&folder, &backup);
            return Err(error);
        }
        if old_java.is_some() {
            forget_java(&folder)?;
        }
        clean_up(&folder, self.kept_backups());
        let _ = fs::remove_dir_all(cache);
        Ok(Applied {
            pack: plan.after,
            backup,
        })
    }

    /// Makes a new pack in the way that was found by the last check, with the same
    /// settings, and with copies of the worlds if asked. The pack itself stays.
    pub async fn move_copy(
        &self,
        id: &str,
        (minecraft, loader): (&str, Loader),
        name: &str,
        worlds: bool,
        fixes: bool,
        progress: Progress<'_>,
    ) -> Result<Pack> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::msg("Give the copy a name"));
        }
        let folder = self.ready(id)?;
        let (mut plan, cache) = self.move_plan(id, &folder, minecraft, loader)?;
        if !fixes {
            plan.off.clear();
            plan.reset.clear();
        }
        let temp = self.temp()?;
        let game = temp.path.join("files");
        self.make_changed(&folder, &mut plan, &cache, &game, worlds, progress)
            .await?;
        let pack = Pack {
            id: Uuid::new_v4().to_string(),
            name: name.to_owned(),
            ..plan.after.clone()
        };
        for name in BESIDE {
            if folder.join(name).is_file() {
                fs::copy(folder.join(name), temp.path.join(name))?;
            }
        }
        if java_left_behind(&folder, &plan.before.minecraft, minecraft)?.is_some() {
            forget_java(&temp.path)?;
        }
        origin::copy_records(&folder, &temp.path)?;
        write_pack(&temp.path, &pack)?;
        // Without this, the player has to switch resource packs on again.
        let _ = resource_packs::follow(&game, &plan.before, &pack);
        temp.keep_as(&self.root.join(&pack.id))?;
        let _ = fs::remove_dir_all(cache);
        Ok(pack)
    }

    /// Writes the game folder that the pack would have to `game`, which doesn't
    /// exist yet.
    pub(super) async fn make_changed(
        &self,
        folder: &Path,
        plan: &mut Plan,
        cache: &Path,
        game: &Path,
        worlds: bool,
        progress: Progress<'_>,
    ) -> Result<()> {
        let mut skip = LEFT_BEHIND.to_vec();
        if !worlds {
            skip.push(WORLDS);
        }
        copy_game(&folder.join("files"), game, &skip, progress).await?;
        fs::create_dir_all(game.join(MODS))?;
        change_files(plan, cache, game)?;
        if goes_back(&plan.before.minecraft, &plan.after.minecraft) {
            forget_nan(&game.join(CONFIG))?;
        }
        plan.fix(game)
    }

    fn move_cache(&self, id: &str) -> PathBuf {
        self.root.join(CACHE).join(format!("{id}-move"))
    }

    /// What the last check found, if that is still right and was for this target.
    pub(super) fn move_plan(
        &self,
        id: &str,
        folder: &Path,
        minecraft: &str,
        loader: Loader,
    ) -> Result<(Plan, PathBuf)> {
        let cache = self.move_cache(id);
        let again = || Error::msg("The pack has changed since the check. Check it again.");
        let plan = fs::read(cache.join(PLAN)).map_err(|_| again())?;
        let plan: Plan = serde_json::from_slice(&plan)?;
        let now = files_in(&folder.join("files").join(MODS))?;
        let asked = plan.after.minecraft == minecraft && plan.after.loader == loader;
        if !asked || plan.before != read_pack(folder)? || plan.folder != now {
            return Err(again());
        }
        Ok((plan, cache))
    }

    /// Keeps what a test start found with the last check.
    pub(super) fn keep_fixes(&self, cache: &Path, plan: &Plan) -> Result<()> {
        fs::write(cache.join(PLAN), serde_json::to_vec(plan)?)?;
        Ok(())
    }
}

fn target_name(pack: &Pack) -> String {
    format!("{} {}", pack.loader.name(), pack.minecraft)
}

fn files_in(folder: &Path) -> Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    if folder.is_dir() {
        for entry in fs::read_dir(folder)? {
            names.insert(entry?.file_name().to_string_lossy().into_owned());
        }
    }
    Ok(names)
}

impl Plan {
    /// The folders of the game whose files change.
    fn folders(&self) -> BTreeSet<&'static str> {
        let paths = self.add.iter().map(|f| f.path.as_str());
        let paths = paths.chain(self.remove.iter().map(String::as_str));
        let mut folders: BTreeSet<&str> = [MODS].into();
        folders.extend(paths.filter_map(|p| {
            let (first, _) = p.split_once('/')?;
            Kind::ALL
                .into_iter()
                .map(Kind::folder)
                .find(|f| *f == first)
        }));
        folders
    }

    /// A newer resource pack or shader takes the place of the old one.
    fn replace(&mut self, pack: &OtherPack) {
        let Some(new) = &pack.new else { return };
        for file in self
            .after
            .files
            .iter_mut()
            .filter(|f| f.path == pack.old.path)
        {
            *file = new.clone();
        }
        self.changes.push(Change {
            path: Some(new.path.clone()),
            title: new.title.clone(),
            from: Some(pack.old.version_number.clone().unwrap_or_default()),
            to: new.version_number.clone().unwrap_or_default(),
        });
        self.remove.push(pack.old.path.clone());
        self.add.push(new.clone());
    }

    /// Does to the game folder at `game` what a test start found.
    fn fix(&mut self, game: &Path) -> Result<()> {
        for path in &self.off {
            let to = switched(path, false);
            let from = game.join(safe_relative(path)?);
            if from.is_file() {
                fs::rename(from, game.join(safe_relative(&to)?))?;
            }
            for file in self.after.files.iter_mut().filter(|f| f.path == *path) {
                file.path = to.clone();
            }
        }
        for path in &self.reset {
            let file = game.join(safe_relative(path)?);
            if path.starts_with("config/") && file.is_file() {
                fs::remove_file(file)?;
            }
        }
        Ok(())
    }
}

/// Changes a copy of the game folder, or of the folders of it that change.
fn change_files(plan: &Plan, cache: &Path, game: &Path) -> Result<()> {
    let place = |path: &str| -> Result<PathBuf> {
        let path = safe_relative(path)?;
        let known = Kind::ALL.into_iter().any(|k| path.starts_with(k.folder()));
        if !known {
            return Err(Error::msg("That file isn't a mod"));
        }
        Ok(game.join(path))
    };
    for path in &plan.remove {
        let old = place(path)?;
        if old.is_file() {
            fs::remove_file(old)?;
        }
    }
    for file in &plan.add {
        let source = cache.join(cached(file));
        if !source.is_file() || hash_file(&source)?.1 != file.sha512.to_lowercase() {
            return Err(Error::msg(
                "The downloaded mods are gone or damaged. Check the pack again.",
            ));
        }
        let target = place(&file.path)?;
        if target.exists() {
            return Err(Error::msg(format!(
                "Nothing was changed, because there is already another file called {}",
                file.path
            )));
        }
        fs::copy(source, target)?;
    }
    Ok(())
}

/// A resource pack or shader, and a newer file for the target if there is one.
struct OtherPack {
    old: PackFile,
    new: Option<PackFile>,
    /// What deserves attention.
    doubt: Option<String>,
}

impl OtherPack {
    fn outcome(&self) -> MovedMod {
        let new = self.new.as_ref().unwrap_or(&self.old);
        MovedMod {
            title: self.old.title.clone(),
            icon_url: self.old.icon_url.clone(),
            missing: None,
            from: self.old.version_number.clone(),
            to: Some(new.version_number.clone().unwrap_or_default()),
            fate: match self.doubt {
                Some(_) => Fate::NeedsALook,
                None => Fate::Works,
            },
            reasons: self.doubt.clone().into_iter().collect(),
        }
    }
}

/// Looks for the resource packs and shaders of the pack on Modrinth.
async fn find_packs(
    api: &Api,
    target: &Pack,
    before: &Pack,
    game: &Path,
) -> Result<Vec<OtherPack>> {
    let mut found = Vec::new();
    for kind in [Kind::ResourcePack, Kind::Shader] {
        let listed = before.files.iter().filter(|f| Kind::of(f) == Some(kind));
        let mut files = Vec::new();
        for file in listed {
            let path = game.join(safe_relative(&file.path)?);
            if path.is_file() {
                files.push((file.clone(), hash_file(&path)?.1));
            }
        }
        if files.is_empty() {
            continue;
        }
        let tags = kind.accepted_tags(target.loader);
        let hashes: Vec<String> = files.iter().map(|(_, hash)| hash.clone()).collect();
        let current = api.versions_by_hash(&hashes).await?;
        let newest = api
            .newest_versions(&hashes, &target.minecraft, tags, false)
            .await?;
        for (old, hash) in files {
            let fits = |v: &&Version| v.fits(&target.minecraft, tags) && v.main_file().is_some();
            let now = current.get(&hash);
            // What fits already stays, unless there is something newer for it.
            let next = newest.get(&hash).filter(fits).filter(|next| {
                !now.filter(fits)
                    .is_some_and(|now| now.date_published >= next.date_published)
            });
            let mut doubt = None;
            let new = match next {
                Some(next) => Some(PackFile {
                    path: old.path.clone(),
                    ..new_file(&old, next)?
                }),
                None => {
                    if now.is_none() {
                        doubt = Some("It isn't on Modrinth, so it wasn't checked.".into());
                    } else if !now.is_some_and(|n| fits(&n)) {
                        let (name, target) = (kind.name(), &target.minecraft);
                        doubt = Some(format!(
                            "It has no version for Minecraft {target}. The {name} comes along as it is."
                        ));
                    }
                    None
                }
            };
            found.push(OtherPack { old, new, doubt });
        }
    }
    Ok(found)
}

/// Lists the mods of the pack, each with the version it would have.
async fn find_versions(api: &Api, before: &Pack, target: &Pack, game: &Path) -> Result<Vec<Mover>> {
    let from = game.to_owned();
    let on_disk = tokio::task::spawn_blocking(move || hash_content(&from))
        .await
        .map_err(io::Error::from)??;
    let mut on_disk: HashMap<String, String> = on_disk
        .into_iter()
        .filter(|(path, _)| path.starts_with("mods/"))
        .collect();

    // What is in the folder counts, whatever the pack says about it.
    let mut files = Vec::new();
    for file in before.files.iter().filter(|f| f.path.starts_with("mods/")) {
        let path = game.join(safe_relative(&file.path)?);
        let hash = match on_disk.remove(&file.path) {
            Some(hash) => Some(hash),
            None if path.is_file() => Some(hash_file(&path)?.1),
            None => None,
        };
        files.push((file.clone(), true, hash));
    }
    let mut strangers: Vec<(String, String)> = on_disk.into_iter().collect();
    strangers.sort();
    let known = recognise(api, &strangers).await?;
    for (path, hash) in strangers {
        let file = match known.iter().find(|(f, _)| f.path == path) {
            Some((file, _)) => file.clone(),
            None => unknown(game, &path, before.loader)?,
        };
        files.push((file, false, Some(hash)));
    }

    let hashes: Vec<String> = files
        .iter()
        .map(|(file, _, hash)| hash.clone().unwrap_or(file.sha512.to_lowercase()))
        .collect();
    let (mut current, mut releases, mut any) = Default::default();
    if !hashes.is_empty() {
        current = api.versions_by_hash(&hashes).await?;
        let newest = |only_releases| {
            api.newest_versions(
                &hashes,
                &target.minecraft,
                target.loader.accepted_tags(),
                only_releases,
            )
        };
        releases = newest(true).await?;
        any = newest(false).await?;
    }

    let mut movers: Vec<Mover> = Vec::new();
    for ((old, listed, hash), key) in files.into_iter().zip(hashes) {
        let fits = |v: &&Version| {
            v.fits(&target.minecraft, target.loader.accepted_tags()) && v.main_file().is_some()
        };
        let now: Option<&Version> = current.get(&key);
        let release: Option<&Version> = releases.get(&key).filter(fits);
        // Dates are ISO 8601 in UTC, so they sort correctly as text.
        let release = release.filter(|r| {
            !now.filter(fits)
                .is_some_and(|n| n.date_published >= r.date_published)
        });
        let mut next = release
            .or(now.filter(fits))
            .or(any.get(&key).filter(fits))
            .cloned();
        let mut doubts = Vec::new();
        if let (None, Some(project)) = (now, &old.project_id) {
            // The player changed the file, or the author took this version down.
            let best = api.best_version(project, &target.minecraft, target.loader.accepted_tags());
            next = match best.await {
                Err(error) if error.is_not_found() => None,
                best => best?.filter(|v| v.main_file().is_some()),
            };
            if hash
                .as_ref()
                .is_some_and(|h| *h != old.sha512.to_lowercase())
            {
                doubts.push("Its file was changed by hand. The new one doesn't have that.".into());
            }
        }

        // A community version that the player chose takes the place of one
        // that has nothing for the target.
        let mut port = None;
        let chosen = old.project_id.as_ref();
        if next.is_none()
            && let Some(project) = chosen.and_then(|p| target.stand_ins.get(p))
        {
            let tags = target.loader.accepted_tags();
            let found = api.best_version(project, &target.minecraft, tags).await?;
            if let Some(version) = found.filter(|v| v.main_file().is_some()) {
                let listed = api.projects(std::slice::from_ref(project)).await?;
                port = listed
                    .get(project)
                    .map(|p| (p.title.clone(), p.icon_url.clone()));
                doubts.push("A community version takes its place.".into());
                next = Some(version);
            }
        }

        let mut mover = Mover {
            new: None,
            keep: false,
            extras: Vec::new(),
            doubts,
            out: None,
            no_version: false,
            listed,
            old,
        };
        if let Some(next) = next {
            let same = now.is_some_and(|n| n.id == next.id);
            let twice = movers.iter().any(|m| {
                let other = m.new.as_ref().and_then(|f| f.project_id.as_deref());
                other.is_some_and(|p| p == next.project_id)
            });
            if twice {
                mover.out = Some("The pack has it twice.".into());
            } else {
                if !is_release(&next) && !now.is_some_and(|n| !is_release(n)) {
                    let text = "It only has a test version for this, not a full release.";
                    mover.doubts.push(text.into());
                }
                mover.keep = same && hash.is_some();
                let mut new = if same {
                    PackFile {
                        dependencies: next.dependencies.clone(),
                        ..mover.old.clone()
                    }
                } else {
                    new_file(&mover.old, &next)?
                };
                if let Some((title, icon_url)) = port {
                    (new.title, new.icon_url) = (title, icon_url);
                }
                mover.new = Some(new);
            }
        } else if mover.old.project_id.is_none() && now.is_none() && hash.is_some() {
            // Only the file itself can tell whether it works.
            mover.keep = true;
            mover.new = Some(mover.old.clone());
            let text = "It isn't on Modrinth, so Packyard only went by what the file says.";
            mover.doubts.push(text.into());
        } else {
            mover.no_version = true;
            mover.out = Some(format!("It has no version for {}.", target_name(target)));
        }
        movers.push(mover);
    }
    Ok(movers)
}

/// The file of a version, in the place of an old one. A mod gets its new name.
fn new_file(old: &PackFile, version: &Version) -> Result<PackFile> {
    let file = version
        .main_file()
        .ok_or_else(|| Error::msg(format!("{} has no file to download", old.title)))?;
    let off = if old.path.ends_with(OFF) { OFF } else { "" };
    Ok(PackFile {
        path: format!("{MODS}/{}{off}", safe_file_name(&file.filename)?),
        version_number: Some(version.version_number.clone()),
        project_id: Some(version.project_id.clone()),
        version_id: Some(version.id.clone()),
        url: file.url.clone(),
        sha1: file.hashes.sha1.clone(),
        sha512: file.hashes.sha512.clone(),
        size: file.size,
        dependencies: version.dependencies.clone(),
        ..old.clone()
    })
}

/// Adds what the new versions need on top of what comes along. Mods that need
/// something without a version for the target are left out.
async fn add_needed(
    api: &Api,
    before: &Pack,
    target: &mut Pack,
    movers: &mut [Mover],
) -> Result<()> {
    let has = |pack: &Pack, dep: &Dependency| match (&dep.project_id, &dep.version_id) {
        (Some(project), _) => resolve::installed(pack, project),
        (None, version) => pack.files.iter().any(|f| f.version_id == *version),
    };
    loop {
        let staying = movers.iter().filter(|m| m.out.is_none());
        target.files = staying.filter_map(|m| m.new.clone()).collect();
        let mut lost_one = false;
        for mover in movers.iter_mut().filter(|m| m.out.is_none()) {
            let Some(new) = &mover.new else { continue };
            // What was missing before is something the player left out on purpose.
            let left_out = |d: &Dependency| {
                let same = |o: &&Dependency| match &d.project_id {
                    Some(project) => o.project_id.as_ref() == Some(project),
                    None => o.version_id == d.version_id,
                };
                required(&mover.old.dependencies).any(|o| same(&o)) && !has(before, d)
            };
            let wanted: Vec<Wanted> = required(&new.dependencies)
                .filter(|d| d.project_id.is_some() || d.version_id.is_some())
                .filter(|d| !has(target, d) && !left_out(d))
                .map(|d| Wanted {
                    kind: Some(Kind::Mod),
                    project: d.project_id.clone(),
                    version: d.version_id.clone(),
                    needed_by: new.project_id.clone(),
                })
                .collect();
            mover.extras.clear();
            if wanted.is_empty() || !mover.is_on() {
                continue;
            }
            match plan_all(api, target, wanted).await {
                Ok(plan) => mover.extras = plan.files,
                Err(Error::Message(reason)) => mover.out = Some(format!("{reason}.")),
                Err(error) if error.is_not_found() => {
                    mover.out = Some("It needs a mod that is no longer on Modrinth.".into());
                }
                Err(error) => return Err(error),
            }
            lost_one |= mover.out.is_some();
        }
        if !lost_one {
            return Ok(());
        }
    }
}

/// The mods that have to be added for these, each once.
fn extras<'a>(movers: impl Iterator<Item = &'a Mover>) -> Vec<&'a PackFile> {
    let mut seen = HashSet::new();
    let all = movers.flat_map(|m| &m.extras);
    all.filter(|f| seen.insert(&f.project_id)).collect()
}

/// Every new file once, under the name it has in the cache.
fn to_download(movers: &[Mover]) -> Vec<PackFile> {
    let staying = || movers.iter().filter(|m| m.out.is_none());
    let new = staying().filter(|m| !m.keep).filter_map(|m| m.new.as_ref());
    let mut seen = HashSet::new();
    new.chain(extras(staying()))
        .filter(|f| seen.insert(f.sha512.to_lowercase()))
        .map(|f| PackFile {
            path: cached(f),
            ..f.clone()
        })
        .collect()
}

/// The rules of all files involved, to find out what works together.
struct Check<'a> {
    target: &'a Pack,
    /// Rules of the new file of each mod, in the same order.
    rules: Vec<Rules>,
    /// Rules of the mods that are added, by the hash of their file.
    added: HashMap<String, Rules>,
    /// Trouble the pack already has, which the move isn't to blame for.
    known: HashSet<ProblemId>,
}

struct Verdict {
    out: Vec<(usize, String)>,
    doubts: Vec<(usize, String)>,
}

impl<'a> Check<'a> {
    fn new(before: &Pack, target: &'a Pack, game: &Path, cache: &Path, movers: &[Mover]) -> Self {
        let read = |path: PathBuf, loader| jar::read(&path, loader).ok().map(Arc::new);
        let rules = movers.iter().map(|m| match &m.new {
            _ if m.out.is_some() => None,
            Some(_) if m.keep => read(game.join(&m.old.path), target.loader),
            Some(file) => read(cache.join(cached(file)), target.loader),
            None => None,
        });
        let added = extras(movers.iter().filter(|m| m.out.is_none()));
        let added = added.into_iter().map(|f| {
            let rules = read(cache.join(cached(f)), target.loader);
            (f.sha512.clone(), rules)
        });
        let old = movers.iter().filter(|m| m.is_on()).map(|m| {
            let rules = read(game.join(&m.old.path), before.loader);
            installed(&m.old.path, &m.old, rules)
        });
        Self {
            target,
            rules: rules.collect(),
            added: added.collect(),
            known: problems(before, old.collect())
                .into_iter()
                .map(|p| p.id)
                .collect(),
        }
    }

    /// The problems the pack would have with only these mods.
    fn problems(&self, movers: &[Mover], chosen: &BTreeSet<usize>) -> Vec<Problem> {
        let mut all: Vec<Installed> = Vec::new();
        for i in chosen {
            if let Some(file) = &movers[*i].new {
                all.push(installed(
                    &movers[*i].old.path,
                    file,
                    self.rules[*i].clone(),
                ));
            }
        }
        for file in extras(chosen.iter().map(|i| &movers[*i])) {
            let rules = self.added.get(&file.sha512).cloned().flatten();
            all.push(installed(&extra_key(file), file, rules));
        }
        let mut found = problems(self.target, all);
        found.retain(|p| !self.known.contains(&p.id));
        found
    }

    fn fatal(&self, movers: &[Mover], chosen: &BTreeSet<usize>) -> Vec<Problem> {
        let mut found = self.problems(movers, chosen);
        found.retain(|p| p.fatal);
        found
    }

    /// Leaves out as few mods as it can find, until the game should start.
    fn verdict(&self, movers: &[Mover]) -> Verdict {
        let mut out: HashMap<usize, String> = HashMap::new();
        let mut doubts = Vec::new();
        let mut all = BTreeSet::new();
        for (i, mover) in movers.iter().enumerate() {
            if mover.out.is_some() {
                continue;
            }
            // Such as every mod for Forge on Minecraft 1.12.2 and older.
            let silent = self.rules[i].as_ref().is_none_or(|m| m.is_empty());
            let on_modrinth = mover.new.as_ref().is_some_and(|f| f.project_id.is_some());
            if silent && !on_modrinth {
                let target = target_name(self.target);
                let text = format!(
                    "It isn't on Modrinth, and its file doesn't say that it works with {target}."
                );
                out.insert(i, text);
                continue;
            }
            if silent {
                let text = "It doesn't say what it needs in a way Packyard can read, so it wasn't checked.";
                doubts.push((i, text.to_owned()));
            }
            // Files that are switched off can't cause trouble.
            if mover.is_on() {
                all.insert(i);
            }
        }

        let involved = |i: usize, p: &Problem| {
            p.involved.contains(&movers[i].old.path)
                || movers[i]
                    .extras
                    .iter()
                    .any(|f| p.involved.contains(&extra_key(f)))
        };
        let mut chosen = all.clone();
        while let Some(problem) = self.fatal(movers, &chosen).into_iter().next() {
            let suspects = chosen.iter().copied().filter(|i| involved(*i, &problem));
            let worst = suspects.min_by_key(|i| {
                let mut fewer = chosen.clone();
                fewer.remove(i);
                self.fatal(movers, &fewer).len()
            });
            let Some(worst) = worst else { break };
            chosen.remove(&worst);
            out.insert(worst, problem.text);
        }
        // Something may have been left out for a problem that is gone by now.
        while let Some(back) = all.difference(&chosen).copied().find(|i| {
            let more = chosen.iter().copied().chain([*i]).collect();
            self.fatal(movers, &more).is_empty()
        }) {
            chosen.insert(back);
            out.remove(&back);
        }

        for problem in self.problems(movers, &chosen) {
            for i in chosen.iter().filter(|i| involved(**i, &problem)) {
                doubts.push((*i, problem.text.clone()));
            }
        }
        Verdict {
            out: out.into_iter().collect(),
            doubts,
        }
    }
}

/// Mods that are added aren't in the pack yet, so no old problem can be theirs.
fn extra_key(file: &PackFile) -> String {
    format!("new/{}", file.path)
}

fn problems(pack: &Pack, installed: Vec<Installed>) -> Vec<Problem> {
    let setup = Setup {
        minecraft: &pack.minecraft,
        loader: pack.loader,
        loader_version: &pack.loader_version,
        installed,
    };
    setup.problems()
}

fn outcome(mover: &Mover) -> MovedMod {
    let old = &mover.old;
    let staying = mover.new.as_ref().filter(|_| mover.out.is_none());
    let fate = match &mover.out {
        Some(_) if mover.no_version && old.automatic => Fate::NotNeeded,
        Some(_) => Fate::LeftOut,
        None if mover.doubts.is_empty() => Fate::Works,
        None => Fate::NeedsALook,
    };
    MovedMod {
        title: old.title.clone(),
        icon_url: old.icon_url.clone(),
        missing: old.project_id.clone().filter(|_| mover.no_version),
        from: old.version_number.clone(),
        to: staying.map(|f| f.version_number.clone().unwrap_or_default()),
        fate,
        reasons: match &mover.out {
            Some(reason) => vec![reason.clone()],
            None => mover.doubts.clone(),
        },
    }
}

fn plan(before: Pack, target: Pack, folder: BTreeSet<String>, movers: &[Mover]) -> Plan {
    let change = |path: Option<&PackFile>, title: &str, from: Option<&str>, to: &str| Change {
        path: path.map(|f| f.path.clone()),
        title: title.to_owned(),
        from: from.map(str::to_owned),
        to: to.to_owned(),
    };
    let mut changes = Vec::new();
    if before.minecraft != target.minecraft {
        let from = Some(before.minecraft.as_str());
        changes.push(change(None, "Minecraft", from, &target.minecraft));
    }
    let from = (before.loader == target.loader).then_some(before.loader_version.as_str());
    if target.loader != Loader::Vanilla && from != Some(&target.loader_version) {
        let name = target.loader.name();
        changes.push(change(None, name, from, &target.loader_version));
    }

    // Resource packs, shaders and the like come along as they are.
    let others = before.files.iter().filter(|f| !f.path.starts_with("mods/"));
    let mut files: Vec<PackFile> = others.cloned().collect();
    let (mut remove, mut add) = (Vec::new(), Vec::new());
    for mover in movers {
        let staying = mover.new.as_ref().filter(|_| mover.out.is_none());
        if !mover.keep || staying.is_none() {
            remove.push(mover.old.path.clone());
        }
        let Some(new) = staying else { continue };
        if !mover.keep {
            let from = Some(mover.old.version_number.as_deref().unwrap_or_default());
            let to = new.version_number.as_deref().unwrap_or_default();
            changes.push(change(Some(new), &new.title, from, to));
            add.push(new.clone());
        }
        if mover.listed || !mover.keep {
            files.push(new.clone());
        }
    }
    for file in extras(movers.iter().filter(|m| m.out.is_none())) {
        let to = file.version_number.as_deref().unwrap_or_default();
        changes.push(change(Some(file), &file.title, None, to));
        files.push(file.clone());
        add.push(file.clone());
    }
    Plan {
        after: Pack { files, ..target },
        before,
        folder,
        remove,
        add,
        changes,
        off: Vec::new(),
        reset: Vec::new(),
    }
}
