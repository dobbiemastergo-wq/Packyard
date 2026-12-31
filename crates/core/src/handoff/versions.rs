//! Cleaning up the loader versions that Packyard put in `.minecraft/versions`.
//!
//! Other installers and launchers use that folder too, so only versions with a
//! mark that says Packyard made them can go, and only if nothing uses them.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use serde::Serialize;
use serde_json::Value;

use super::{JOIN_KEY, Launcher, PROFILE_FILES, is_running};
use crate::{
    Error, Loader, Pack, PackList, Result,
    api::FIRST_NEOFORGE,
    game,
    loaders::forge,
    store::{discard, folder_size},
};

/// In the folder of a version that wasn't there before Packyard installed it.
/// Versions from before this mark existed are never offered.
const MADE: &str = "packyard-made";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnusedVersion {
    /// The launcher's name for it, such as `fabric-loader-0.16.14-1.21.1`.
    pub id: String,
    pub size: u64,
}

/// Makes the folder for a version, and marks it if it wasn't there yet.
pub fn make_folder(folder: &Path) -> Result<()> {
    if !folder.exists() {
        fs::create_dir_all(folder)?;
        mark(folder)?;
    }
    Ok(())
}

pub fn mark(folder: &Path) -> Result<()> {
    Ok(fs::write(folder.join(MADE), "")?)
}

impl Launcher {
    /// The versions that Packyard installed and nothing uses any more.
    pub fn unused_versions(&self, packs: &PackList) -> Result<Vec<UnusedVersion>> {
        let lists = self.lists();
        // Without a list there is no telling what is in use.
        if lists.is_empty() {
            return Ok(Vec::new());
        }
        let mut used = HashSet::new();
        for list in lists {
            used.extend(played(&list, packs)?);
        }
        used.extend(packs.packs.iter().filter_map(|pack| self.version_of(pack)));

        let versions = folders(&self.folder.join("versions"));
        for (id, folder) in &versions {
            // Another version can be built on top of one of these.
            let text = fs::read(folder.join(format!("{id}.json"))).unwrap_or_default();
            let version: Value = serde_json::from_slice(&text).unwrap_or_default();
            used.extend(version["inheritsFrom"].as_str().map(str::to_owned));
        }
        let elsewhere = self.other_lists();
        let unused = versions.into_iter().filter(|(id, folder)| {
            folder.join(MADE).is_file()
                && !used.contains(id)
                && !elsewhere.iter().any(|text| text.contains(id.as_str()))
        });
        let mut unused: Vec<_> = unused
            .map(|(id, folder)| UnusedVersion {
                id,
                size: folder_size(&folder),
            })
            .collect();
        unused.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(unused)
    }

    /// Moves versions to the Recycle Bin, if they are still unused.
    pub fn delete_versions(&self, packs: &PackList, ids: &[String]) -> Result<()> {
        if is_running() || game::any_running() {
            return Err(Error::msg(
                "Close Minecraft and the Minecraft Launcher first. They may be using these files.",
            ));
        }
        let unused = self.unused_versions(packs)?;
        if !ids.iter().all(|id| unused.iter().any(|v| v.id == *id)) {
            return Err(Error::msg(
                "Something uses one of these versions now, so nothing was deleted.",
            ));
        }
        for id in ids {
            discard(&self.folder.join("versions").join(id))?;
        }
        Ok(())
    }

    /// The version a pack would be played with now, if that can be told.
    fn version_of(&self, pack: &Pack) -> Option<String> {
        let (loader, minecraft) = (&pack.loader_version, &pack.minecraft);
        match pack.loader {
            Loader::Fabric => Some(format!("fabric-loader-{loader}-{minecraft}")),
            Loader::Quilt => Some(format!("quilt-loader-{loader}-{minecraft}")),
            Loader::NeoForge if minecraft != FIRST_NEOFORGE => Some(format!("neoforge-{loader}")),
            Loader::NeoForge | Loader::Forge => forge::find(&self.folder, pack).ok()?,
            // Played from here, it isn't in the launcher's list.
            Loader::Vanilla => Some(minecraft.clone()),
        }
    }

    /// Some other launchers share this folder and have lists of their own. Any
    /// that mentions a version may be using it.
    fn other_lists(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        entries
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|e| e == "json"))
            .filter(|path| !PROFILE_FILES.iter().any(|name| path.ends_with(name)))
            .filter_map(|path| Some(String::from_utf8_lossy(&fs::read(path).ok()?).into_owned()))
            .collect()
    }
}

/// The versions in one of the launcher's lists, except those of deleted packs.
fn played(list: &Path, packs: &PackList) -> Result<Vec<String>> {
    let odd = || Error::msg("The Minecraft Launcher's list of installations couldn't be read");
    let root: Value = serde_json::from_slice(&fs::read(list)?).map_err(|_| odd())?;
    let Some(profiles) = root.get("profiles") else {
        return Ok(Vec::new());
    };
    let profiles = profiles.as_object().ok_or_else(odd)?;
    let deleted = |key: &str| {
        let id = key.strip_prefix("modwright-").filter(|_| key != JOIN_KEY);
        id.is_some_and(|id| {
            !packs.packs.iter().any(|p| p.id == id) && !packs.unreadable.iter().any(|p| p == id)
        })
    };
    let kept = profiles.iter().filter(|(key, _)| !deleted(key));
    Ok(kept
        .filter_map(|(_, profile)| profile["lastVersionId"].as_str().map(str::to_owned))
        .collect())
}

fn folders(parent: &Path) -> Vec<(String, PathBuf)> {
    let entries = fs::read_dir(parent).into_iter().flatten().flatten();
    entries
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .collect()
}
