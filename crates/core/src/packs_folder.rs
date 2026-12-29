//! Where the packs are kept. The player can choose another folder, such as one on
//! a larger drive. Everything else that Packyard keeps stays where it was.
//!
//! The PC can go off at any moment of a move, so a small file says how far it is.
//! Packs are only deleted from the old folder once all of them are in the new one.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, DirEntry, File},
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde::{Deserialize, Serialize};
use sysinfo::Disks;
use uuid::Uuid;
use walkdir::WalkDir;

use crate::{
    Error, Launcher, Progress, Result, Store,
    file_id::{FileId, identify},
    halt,
    home::{is_busy, rename},
    store::{CACHE, can_be_shared, played_after, save_elsewhere},
};

/// Says where the packs are, if that isn't the usual place.
pub(crate) const PLACE: &str = "packs-folder.json";
const USUAL: &str = "packs";
/// The folder that is made in the one that the player chose.
const NAME: &str = "Packyard packs";
/// How often what changed during the copying is copied again.
const ROUNDS: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Place {
    packs: PathBuf,
    /// Where they came from, until nothing of them is left there.
    #[serde(default)]
    from: Option<PathBuf>,
    /// They were all in the new folder at some point. If it isn't there now, its
    /// drive isn't either.
    #[serde(default)]
    arrived: bool,
    /// When the move began, or what was played in the old folder after that was saved.
    #[serde(default)]
    since: Option<SystemTime>,
}

/// What choosing a folder would do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NewPlace {
    pub folder: PathBuf,
    /// The packs that are in there already. Then those are used.
    pub packs: usize,
}

#[derive(Clone)]
pub struct PacksFolder {
    /// Packyard's own folder.
    data: PathBuf,
}

impl PacksFolder {
    pub fn new(data: &Path) -> Self {
        Self {
            data: data.to_owned(),
        }
    }

    /// Finds the packs. If a move was interrupted, it is finished or undone.
    pub fn open(&self) -> Result<Store> {
        self.open_with(Launcher::find().ok().as_ref(), &is_busy)
    }

    fn open_with(&self, launcher: Option<&Launcher>, busy: &dyn Fn() -> bool) -> Result<Store> {
        self.settle(launcher, busy);
        let folder = self.folder();
        if folder == self.usual() {
            Store::open(folder)
        } else {
            Store::open_in(self.data.clone(), folder)
        }
    }

    /// Packyard's own folder.
    pub fn data(&self) -> &Path {
        &self.data
    }

    /// Where the packs are now.
    pub fn folder(&self) -> PathBuf {
        let Some(place) = self.place() else {
            return self.usual();
        };
        match place.from {
            Some(from) if !place.arrived && !place.packs.is_dir() && from.is_dir() => from,
            _ => place.packs,
        }
    }

    pub fn is_usual(&self) -> bool {
        self.folder() == self.usual()
    }

    fn usual(&self) -> PathBuf {
        self.data.join(USUAL)
    }

    fn place(&self) -> Option<Place> {
        serde_json::from_slice(&fs::read(self.data.join(PLACE)).ok()?).ok()
    }

    fn save(&self, place: &Place) -> Result<()> {
        let file = self.data.join(PLACE);
        if place.from.is_none() && place.packs == self.usual() {
            if file.exists() {
                fs::remove_file(file)?;
            }
            return Ok(());
        }
        let temp = self.data.join(format!("{PLACE}.tmp"));
        fs::write(&temp, serde_json::to_vec_pretty(place)?)?;
        File::options().write(true).open(&temp)?.sync_all()?;
        Ok(fs::rename(temp, file)?)
    }

    /// Finishes what an interrupted move left. What fails is tried again the next time.
    fn settle(&self, launcher: Option<&Launcher>, busy: &dyn Fn() -> bool) {
        let Some(mut place) = self.place() else {
            return;
        };
        let Some(from) = place.from.clone() else {
            return;
        };
        let _ = remove(&part(&place.packs));
        if !place.packs.is_dir() {
            // Either they are all still in the old folder, or the drive isn't there.
            if !place.arrived && from.is_dir() {
                place.packs = from;
                place.from = None;
                let _ = self.save(&place);
            }
            return;
        }
        if !place.arrived {
            place.arrived = true;
            if self.save(&place).is_err() {
                return;
            }
        }
        // Until the launcher knows the new folder, it starts games in the old one.
        if let Some(since) = place.since {
            let Ok(played) = played_after(&from, since) else {
                return;
            };
            if !played.is_empty() {
                if busy() || save_elsewhere(&from, &place.packs, &played).is_err() {
                    return;
                }
                place.since = Some(SystemTime::now());
                if self.save(&place).is_err() {
                    return;
                }
            }
        }
        if let Some(launcher) = launcher
            && launcher.points_into(&from, &place.packs)
            && (busy() || launcher.follow_move(&from, &place.packs).is_err())
        {
            return;
        }
        self.clear(place);
    }

    /// Deletes what is left in the old folder.
    fn clear(&self, mut place: Place) {
        let Some(from) = &place.from else {
            return;
        };
        // Under another name first, because that only works if nothing uses it.
        let old = old(from);
        if from.exists() && !old.exists() {
            let _ = rename(from, &old);
        }
        let _ = remove(&old);
        if !from.exists() && !old.exists() {
            place.from = None;
            let _ = self.save(&place);
        }
    }

    /// What it would mean to keep the packs in this folder.
    pub fn check(&self, chosen: &Path) -> Result<NewPlace> {
        let is_ours = chosen.file_name().is_some_and(|name| name == NAME);
        let has_packs = count_packs(chosen) > 0;
        let folder = if is_ours || has_packs {
            chosen.to_owned()
        } else {
            chosen.join(NAME)
        };
        self.check_folder(folder)
    }

    /// The same for going back to the usual place.
    pub fn check_usual(&self) -> Result<NewPlace> {
        self.check_folder(self.usual())
    }

    fn check_folder(&self, folder: PathBuf) -> Result<NewPlace> {
        let now = self.folder();
        let shown = folder.display();
        if folder == now {
            return Err(Error::msg("Your packs are already there."));
        }
        if folder.starts_with(&now) || now.starts_with(&folder) {
            return Err(Error::msg(
                "Choose a folder that isn't inside the one your packs are in now.",
            ));
        }
        if folder != self.usual() && folder.starts_with(&self.data) {
            return Err(Error::msg(
                "Packyard uses that folder for other things. Choose another one.",
            ));
        }
        let text = folder.to_string_lossy();
        if text.starts_with(r"\\") {
            return Err(Error::msg("Choose a folder on a drive of this PC."));
        }
        // Java can't load mods from such a folder.
        if text.contains('!') && folder != self.usual() {
            return Err(Error::msg(
                "Mods don't work in a folder with an exclamation mark in its name. Choose another one.",
            ));
        }
        let packs = count_packs(&folder);
        let have = count_packs(&now);
        if packs > 0 && have > 0 {
            return Err(Error::msg(format!(
                "There are other packs in {shown} already. Choose another folder."
            )));
        }
        if packs == 0 && !is_empty(&folder)? {
            return Err(Error::msg(format!(
                "There is something else in {shown} already. Choose another folder."
            )));
        }
        if packs == 0 && !now.is_dir() && folder != self.usual() {
            return Err(Error::msg(format!(
                "There are no packs in {}. Choose the folder that your packs are in now.",
                folder.parent().unwrap_or(&folder).display()
            )));
        }
        Ok(NewPlace { folder, packs })
    }

    /// Moves every pack. Either all of them move or nothing changes. `store` has to
    /// be a claim on all of them. After this they have to be opened again.
    pub fn move_to(&self, store: &Store, folder: &Path, progress: Progress<'_>) -> Result<()> {
        if !store.has_all() {
            return Err(Error::msg("Something can still change the packs"));
        }
        let launcher = Launcher::find().ok();
        self.move_with(folder, launcher.as_ref(), &is_busy, progress)
    }

    fn move_with(
        &self,
        folder: &Path,
        launcher: Option<&Launcher>,
        busy: &dyn Fn() -> bool,
        progress: Progress<'_>,
    ) -> Result<()> {
        let still = || {
            if busy() {
                return Err(Error::msg(
                    "Close Minecraft and the Minecraft Launcher first. They use your packs.",
                ));
            }
            Ok(())
        };
        still()?;
        self.settle(launcher, busy);
        let new = self.check_folder(folder.to_owned())?;
        let now = self.place();
        if now.as_ref().is_some_and(|place| place.from.is_some()) {
            return Err(Error::msg(
                "Something still uses the folder your packs were in before. Restart your PC, and try again.",
            ));
        }
        let from = self.folder();
        let mut place = Place {
            packs: folder.to_owned(),
            from: Some(from.clone()),
            arrived: false,
            since: Some(SystemTime::now()),
        };
        let back = Place {
            packs: from.clone(),
            from: None,
            arrived: false,
            since: None,
        };

        if new.packs > 0 || !from.is_dir() {
            // These packs are used from now on, and there is nothing to move.
            fs::create_dir_all(folder)?;
            place.from = None;
            self.save(&place)?;
            if let Some(launcher) = launcher
                && let Err(error) = launcher.follow_move(&from, folder)
            {
                let _ = launcher.follow_move(folder, &from);
                self.save(&back)?;
                return Err(error);
            }
            // Only if nothing else is in there.
            let _ = remove(&from.join(CACHE));
            let _ = fs::remove_dir(from);
            return Ok(());
        }

        if let Some(parent) = folder.parent() {
            fs::create_dir_all(parent).map_err(|e| cant_use(folder, &e))?;
        }
        if folder.is_dir() {
            fs::remove_dir(folder)?; // It is empty.
        }
        self.save(&place)?;
        if let Err(error) = bring(&from, folder, &still, progress) {
            let _ = remove(&part(folder));
            self.save(&back)?;
            return Err(error);
        }
        // The launcher would start new, empty games for the packs it can't find.
        if let Some(launcher) = launcher
            && let Err(error) = launcher.follow_move(&from, folder)
        {
            let _ = launcher.follow_move(folder, &from);
            if from.is_dir() {
                self.save(&back)?;
                let _ = remove(folder); // Only a copy.
            } else {
                rename(folder, &from)?;
                self.save(&back)?;
            }
            return Err(error);
        }
        place.arrived = true;
        self.save(&place)?;
        self.clear(place);
        Ok(())
    }
}

/// Gives the folder its new place. On another drive that is a copy, and then the old
/// one is still there.
fn bring(
    from: &Path,
    to: &Path,
    still: &dyn Fn() -> Result<()>,
    progress: Progress<'_>,
) -> Result<()> {
    match to_same_drive(from, to) {
        Ok(()) => return Ok(()),
        Err(error) if error.kind() == ErrorKind::CrossesDevices => {}
        Err(error) => {
            return Err(Error::msg(format!(
                "The packs couldn't be moved. Close other programs that use them, such as a folder window or a game. ({error})"
            )));
        }
    }
    let part = part(to);
    remove(&part)?;
    copy_all(from, &part, progress)?;
    still()?;
    halt::check()?;
    Ok(rename(&part, to)?)
}

fn to_same_drive(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(test)]
    if tests::OTHER_DRIVE.get() {
        return Err(ErrorKind::CrossesDevices.into());
    }
    rename(from, to)
}

/// Something that was copied, and how it was at that moment.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Found {
    Folder,
    File { size: u64, changed: SystemTime },
}

fn copy_all(from: &Path, to: &Path, progress: Progress<'_>) -> Result<()> {
    let first = look(from)?;
    check_room(from, to, &first)?;
    fs::create_dir_all(to).map_err(|e| cant_use(to, &e))?;
    let total = first.len();
    let mut have = BTreeMap::new();
    let mut linked = HashMap::new();
    let mut wanted = first;
    // Until nothing changed during the last round.
    for _ in 0..ROUNDS {
        for gone in have.keys().filter(|path| !wanted.contains_key(*path)) {
            let gone = to.join(gone);
            // A folder also takes along what is in it.
            if gone.is_dir() {
                fs::remove_dir_all(gone)?;
            } else if gone.exists() {
                fs::remove_file(gone)?;
            }
        }
        for (path, found) in &wanted {
            halt::check()?;
            if have.get(path) != Some(found) {
                copy_one(&from.join(path), &to.join(path), found, &mut linked)?;
            }
            have.insert(path.clone(), found.clone());
            progress(have.len().min(total), total);
        }
        have.retain(|path, _| wanted.contains_key(path));
        wanted = look(from)?;
        if wanted == have {
            return write_out(to, &have);
        }
    }
    Err(Error::msg(
        "Something keeps changing files in your packs, so they weren't moved. Close other programs and try again.",
    ))
}

fn copy_one(
    from: &Path,
    to: &Path,
    found: &Found,
    linked: &mut HashMap<FileId, PathBuf>,
) -> Result<()> {
    if *found == Found::Folder {
        return Ok(fs::create_dir_all(to)?);
    }
    if to.exists() {
        fs::remove_file(to)?;
    }
    // Backups can have the same file, and it stays one.
    if let Some(id) = shared(from) {
        if let Some(same) = linked.get(&id)
            && fs::hard_link(same, to).is_ok()
        {
            return Ok(());
        }
        linked.insert(id, to.to_owned());
    }
    fs::copy(from, to).map_err(|error| match error.kind() {
        ErrorKind::StorageFull => Error::msg("That drive is full, so your packs weren't moved."),
        _ => Error::msg(format!("{} couldn't be copied: {error}", from.display())),
    })?;
    Ok(())
}

/// For a file that has more names, so it is only there once.
fn shared(file: &Path) -> Option<FileId> {
    let (id, names) = can_be_shared(file).then(|| identify(file).ok())??;
    (names > 1).then_some(id)
}

/// Makes sure that everything is really on the drive, because the old files are
/// deleted after this.
fn write_out(to: &Path, have: &BTreeMap<PathBuf, Found>) -> Result<()> {
    for (path, found) in have {
        halt::check()?;
        let Found::File { size, .. } = found else {
            continue;
        };
        let file = to.join(path);
        if fs::metadata(&file)?.len() != *size {
            return Err(Error::msg(format!(
                "{} didn't arrive in one piece, so your packs weren't moved.",
                file.display()
            )));
        }
        // Not possible for a file that can't be changed.
        if let Ok(file) = File::options().write(true).open(file) {
            file.sync_all()?;
        }
    }
    Ok(())
}

/// Everything in the folder that matters, with folders before what is in them.
fn look(folder: &Path) -> Result<BTreeMap<PathBuf, Found>> {
    let mut all = BTreeMap::new();
    let entries = WalkDir::new(folder).min_depth(1).into_iter();
    // What was downloaded for a check can be downloaded again.
    for entry in entries.filter_entry(|e| e.depth() != 1 || e.file_name() != CACHE) {
        halt::check()?;
        let entry = entry.map_err(io::Error::from)?;
        let kind = entry.file_type();
        let found = if kind.is_dir() {
            Found::Folder
        } else if kind.is_file() {
            let info = entry.metadata().map_err(io::Error::from)?;
            Found::File {
                size: info.len(),
                changed: info.modified()?,
            }
        } else {
            return Err(Error::msg(format!(
                "{} is a link to another folder, and Packyard can't move that to another drive.",
                entry.path().display()
            )));
        };
        if let Ok(path) = entry.path().strip_prefix(folder) {
            all.insert(path.to_owned(), found);
        }
    }
    Ok(all)
}

/// In bytes, on the drive that a folder is on or will be on.
pub(crate) fn free_space(folder: &Path) -> Option<u64> {
    let disks = Disks::new_with_refreshed_list().ok()?;
    let disk = disks.iter().filter(|d| folder.starts_with(d.mount_point()));
    let disk = disk.max_by_key(|d| d.mount_point().as_os_str().len())?;
    Some(disk.available_space())
}

fn check_room(from: &Path, to: &Path, all: &BTreeMap<PathBuf, Found>) -> Result<()> {
    let Some(free) = free_space(to) else {
        return Ok(()); // Then the copying says it.
    };
    let mut seen = HashSet::new();
    let mut needed = 0;
    for (path, found) in all {
        if let Found::File { size, .. } = found
            && shared(&from.join(path)).is_none_or(|id| seen.insert(id))
        {
            needed += size;
        }
    }
    if needed > free {
        let gb = |bytes: u64| format!("{:.1} GB", bytes as f64 / 1e9);
        return Err(Error::msg(format!(
            "There isn't enough room on that drive. Your packs need {}, and {} is free.",
            gb(needed),
            gb(free)
        )));
    }
    Ok(())
}

fn cant_use(folder: &Path, error: &io::Error) -> Error {
    Error::msg(format!(
        "Packyard can't make a folder in {}. Choose another one. ({error})",
        folder.parent().unwrap_or(folder).display()
    ))
}

/// Folders with a pack in them.
fn count_packs(folder: &Path) -> usize {
    let all = fs::read_dir(folder).into_iter().flatten().flatten();
    let has_id = |e: &DirEntry| Uuid::try_parse(&e.file_name().to_string_lossy()).is_ok();
    all.filter(|e| has_id(e) && e.path().join("pack.json").is_file())
        .count()
}

fn is_empty(folder: &Path) -> Result<bool> {
    if !folder.exists() {
        return Ok(true);
    }
    let mut all = fs::read_dir(folder).map_err(|e| cant_use(folder, &e))?;
    Ok(all.next().is_none())
}

/// Where the packs are copied to before all of them are there.
fn part(folder: &Path) -> PathBuf {
    beside(folder, "packyard-part")
}

/// What the old folder is called while it is deleted.
fn old(folder: &Path) -> PathBuf {
    beside(folder, "packyard-old")
}

/// Whatever has this name gets deleted, so nobody else may use such an ending.
fn beside(folder: &Path, ending: &str) -> PathBuf {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    folder.with_file_name(format!("{name}.{ending}"))
}

fn remove(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests;
