//! Files that the player adds: from anywhere on the PC, or straight into the
//! folders of the pack.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde::Serialize;

use super::{
    Store,
    backups::only_looks,
    read_pack, resource_packs, schematics,
    switching::{Moves, switched},
    write_pack,
};
use crate::{
    Api, Error, Kind, Loader, Pack, PackFile, Result,
    archive::Archive,
    content::{list_rest, own_mod, recognise, unknown},
    paths::{safe_file_name, safe_relative},
};

#[derive(Debug, Serialize)]
pub struct AddedFiles {
    pub pack: Pack,
    /// Titles of what was added.
    pub added: Vec<String>,
    /// Why the other files weren't added.
    pub refused: Vec<String>,
    pub notes: Vec<String>,
}

/// What changed in a pack's folders, for [`Store::list_by_hand`].
#[derive(Debug)]
pub struct ByHand {
    before: Pack,
    after: Pack,
    found: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Listed {
    pub pack: Pack,
    /// Titles of files that weren't in the list before.
    pub found: Vec<String>,
}

impl Store {
    /// Copies files into the pack. What can't be used is refused, and the rest is
    /// still added.
    pub async fn add_files(&self, api: &Api, id: &str, files: &[PathBuf]) -> Result<AddedFiles> {
        let (plans, files): (Vec<_>, Vec<_>) =
            files.iter().partition(|f| schematics::is_schematic(f));
        // Schematics can also be added while the game runs.
        let folder = if files.is_empty() {
            self.free(id)?
        } else {
            // Which kinds these are is only known further on.
            self.ready_for(id, true)?
        };
        let mut pack = read_pack(&folder)?;
        let game = folder.join("files");
        let (mut added, mut refused, mut notes) = (Vec::new(), Vec::new(), Vec::new());
        for from in plans {
            let name = from.file_name().unwrap_or_default().to_string_lossy();
            match schematics::add(&game, &pack, from) {
                Ok(()) => added.push(name.into_owned()),
                Err(error) => refused.push(error.to_string()),
            }
        }
        if files.is_empty() {
            return Ok(AddedFiles {
                pack,
                added,
                refused,
                notes,
            });
        }

        let temp = self.temp()?;
        for from in files {
            let name = from.file_name().unwrap_or_default().to_string_lossy();
            let copied = place(from, &name, pack.loader).and_then(|kind| {
                let path = format!("{}/{}", kind.folder(), safe_file_name(&name)?);
                for path in [&path, &switched(&path, false)] {
                    if game.join(safe_relative(path)?).exists() {
                        return Err(Error::msg(format!("{name} is already in this pack")));
                    }
                }
                let to = temp.path.join(safe_relative(&path)?);
                fs::create_dir_all(temp.path.join(kind.folder()))?;
                fs::copy(from, to)?;
                Ok(())
            });
            if let Err(error) = copied {
                refused.push(error.to_string());
            }
        }

        let mut fresh = Vec::new();
        list_rest(api, &mut fresh, &temp.path, pack.loader).await?;
        // The game may have been started in the meantime.
        self.ready_for(id, only_looks(fresh.iter().map(|f| f.path.as_str())))?;
        let mut mods = Mods::of(&pack, &game, &fresh);
        let mut moves = Moves::default();
        let mut looks = Vec::new();
        for file in fresh {
            let from = temp.path.join(safe_relative(&file.path)?);
            if let Some(other) = mods.add(&file, &from) {
                refused.push(format!(
                    "{} is already in this pack. Remove it first to use another file.",
                    other
                ));
                continue;
            }
            if Kind::of(&file) == Some(Kind::Mod)
                && let Some(other) = other_loader(&from, pack.loader)
            {
                notes.push(format!(
                    "{} is made for {}, so it may not work in this pack.",
                    file.title,
                    other.name()
                ));
            }
            moves.make(from, game.join(safe_relative(&file.path)?))?;
            added.push(file.title.clone());
            if Kind::of(&file) == Some(Kind::ResourcePack) {
                looks.push(file.path.clone());
            }
            pack.files.push(file);
        }
        if !added.is_empty() {
            write_pack(&folder, &pack)?;
        }
        moves.keep();
        if !looks.is_empty() && resource_packs::set(&game, &pack, &looks, true).is_err() {
            notes.push("Switch resource packs on in the game under Options.".into());
        }
        Ok(AddedFiles {
            pack,
            added,
            refused,
            notes,
        })
    }

    /// Looks for files that were put in the pack's folders, or switched on or off
    /// there. Changes nothing, and finds nothing if the list is still right.
    pub async fn find_by_hand(&self, api: &Api, id: &str) -> Result<Option<ByHand>> {
        let folder = self.folder(id)?;
        let before = read_pack(&folder)?;
        let game = folder.join("files");
        let mut after = before.clone();

        let listed: HashSet<String> = before.files.iter().map(|f| f.path.clone()).collect();
        for file in &mut after.files {
            let other = switched(&file.path, !file.is_on());
            if !game.join(safe_relative(&file.path)?).is_file()
                && !listed.contains(&other)
                && game.join(safe_relative(&other)?).is_file()
            {
                file.path = other;
            }
        }
        look_again(api, &mut after, &game).await?;
        let known = after.files.len();
        list_rest(api, &mut after.files, &game, before.loader).await?;
        let found = after.files[known..].iter().map(|f| f.title.clone());
        let found = found.collect();
        Ok((after != before).then_some(ByHand {
            before,
            after,
            found,
        }))
    }

    /// Puts what was found in the pack's list. Does nothing if the pack changed in
    /// the meantime or is being played. It is found again the next time.
    pub fn list_by_hand(&self, id: &str, by_hand: ByHand) -> Result<Option<Listed>> {
        let Ok(folder) = self.ready(id) else {
            return Ok(None);
        };
        if read_pack(&folder)? != by_hand.before {
            return Ok(None);
        }
        // A crash counts as long as the pack wasn't changed after it, which goes by
        // the time of `pack.json`. Listing what the game already had is no change.
        let saved = saved_at(&folder.join("pack.json"));
        let kept = saved.filter(|_| was_there_already(&folder.join("files"), &by_hand));
        write_pack(&folder, &by_hand.after)?;
        if let Some(saved) = kept {
            let file = fs::File::options()
                .write(true)
                .open(folder.join("pack.json"))?;
            file.set_modified(saved)?;
        }
        Ok(Some(Listed {
            pack: by_hand.after,
            found: by_hand.found,
        }))
    }
}

fn saved_at(file: &Path) -> Option<SystemTime> {
    fs::metadata(file).and_then(|m| m.modified()).ok()
}

/// Whether the last game ran with every file that was found. A copy keeps the time
/// of the original, so the time it was made counts too.
fn was_there_already(game: &Path, by_hand: &ByHand) -> bool {
    let Some(ran) = saved_at(&game.join("logs").join("latest.log")) else {
        return false;
    };
    let listed = |pack: &Pack, path: &str| pack.files.iter().any(|f| f.path == path);
    let gone = by_hand.before.files.iter();
    let mut new = by_hand.after.files.iter();
    gone.into_iter().all(|f| listed(&by_hand.after, &f.path))
        && new.all(|f| {
            by_hand
                .before
                .files
                .iter()
                .any(|b| b.path == f.path && b.sha512 == f.sha512)
                || fs::metadata(game.join(&f.path)).is_ok_and(|info| {
                    let times = [info.modified().ok(), info.created().ok()];
                    times
                        .into_iter()
                        .flatten()
                        .max()
                        .is_some_and(|at| at <= ran)
                })
        })
}

/// Files that were listed while there was no internet, or while they were still
/// being copied, get another chance to be recognised.
async fn look_again(api: &Api, pack: &mut Pack, game: &Path) -> Result<()> {
    let mut hashed = Vec::new();
    for file in &mut pack.files {
        if file.project_id.is_some() || !file.url.is_empty() {
            continue;
        }
        let on_disk = game.join(safe_relative(&file.path)?);
        let Ok(info) = fs::metadata(on_disk) else {
            continue;
        };
        if info.len() != file.size {
            *file = PackFile {
                automatic: file.automatic,
                pinned: file.pinned,
                ..unknown(game, &file.path, pack.loader)?
            };
        }
        hashed.push((file.path.clone(), file.sha512.clone()));
    }
    // Names and icons are nice to have. The list is right without them.
    let known = recognise(api, &hashed).await.unwrap_or_default();
    for (found, _) in known {
        if let Some(file) = pack.files.iter_mut().find(|f| f.path == found.path) {
            *file = PackFile {
                automatic: file.automatic,
                pinned: file.pinned,
                ..found
            };
        }
    }
    Ok(())
}

/// What is in the pack already, because the game doesn't start with a mod twice.
struct Mods {
    projects: Vec<(String, String)>,
    ids: Vec<(String, String)>,
    loader: Loader,
}

impl Mods {
    fn of(pack: &Pack, game: &Path, fresh: &[PackFile]) -> Self {
        let mut mods = Self {
            projects: Vec::new(),
            ids: Vec::new(),
            loader: pack.loader,
        };
        let adds_mods = fresh.iter().any(|f| Kind::of(f) == Some(Kind::Mod));
        for file in &pack.files {
            if let Some(project) = &file.project_id {
                mods.projects.push((project.clone(), file.title.clone()));
            }
            if adds_mods && Kind::of(file) == Some(Kind::Mod) {
                let id = own_mod(&game.join(&file.path), pack.loader).map(|m| m.id);
                mods.ids.extend(id.map(|id| (id, file.title.clone())));
            }
        }
        mods
    }

    /// Returns the title of the one that is there already.
    fn add(&mut self, file: &PackFile, on_disk: &Path) -> Option<String> {
        let id = match Kind::of(file) {
            Some(Kind::Mod) => own_mod(on_disk, self.loader).map(|m| m.id),
            _ => None,
        };
        let find = |all: &[(String, String)], key: &Option<String>| {
            let found = all.iter().find(|(k, _)| Some(k) == key.as_ref());
            found.map(|(_, title)| title.clone())
        };
        let twice = find(&self.projects, &file.project_id).or_else(|| find(&self.ids, &id));
        if twice.is_none() {
            let title = || file.title.clone();
            let project = file.project_id.clone();
            self.projects.extend(project.map(|p| (p, title())));
            self.ids.extend(id.map(|id| (id, title())));
        }
        twice
    }
}

/// Where a file belongs, going by what is in it.
fn place(file: &Path, name: &str, loader: Loader) -> Result<Kind> {
    let no = |why: &str| Err(Error::msg(format!("{name} {why}")));
    let ending = file.extension().unwrap_or_default().to_string_lossy();
    let ending = ending.to_lowercase();
    if ending == "mrpack" {
        return no("is a whole pack. Use Import a pack for it.");
    }
    if ending == "rar" || ending == "7z" {
        return no("can't be opened here. Unpack it first, and drag what was in it.");
    }
    if ending != "jar" && ending != "zip" {
        return no("isn't a mod, resource pack or shader");
    }
    let Ok(zip) = Archive::open(file) else {
        return no("is damaged, or not completely downloaded");
    };
    if ending == "jar" {
        if loader == Loader::Vanilla {
            return no("can't be added, because this pack has no mod loader");
        }
        return Ok(Kind::Mod);
    }
    let has = |start: &str| zip.names().iter().any(|n| n.starts_with(start));
    let one_down = |n: &String| n.split('/').nth(1) == Some("shaders") && !has("pack.mcmeta");
    if has("shaders/") || zip.names().iter().any(one_down) {
        return Ok(Kind::Shader);
    }
    if has("pack.mcmeta") {
        if has("data/") && !has("assets/") {
            return no("is a data pack. Those go in a world, not in a pack.");
        }
        return Ok(Kind::ResourcePack);
    }
    no("isn't a mod, resource pack or shader")
}

/// The loader a mod is for, if it is clearly for another one.
fn other_loader(file: &Path, loader: Loader) -> Option<Loader> {
    if own_mod(file, loader).is_some() {
        return None;
    }
    // Quilt also reads Fabric's file and NeoForge also reads Forge's, so those two
    // come after them.
    [
        Loader::Fabric,
        Loader::Quilt,
        Loader::Forge,
        Loader::NeoForge,
    ]
    .into_iter()
    .find(|other| own_mod(file, *other).is_some())
}
