//! Which files of a pack the player added, and which came with the modpack or the
//! friend's pack that it was made from.

use std::{
    collections::{BTreeSet, HashSet},
    fs,
    path::Path,
};

use super::{Store, merge::bare, origin::copied, read_pack, since::key};
use crate::{Api, PackFile, Result, content::is_content};

/// What the player downloaded by hand because the pack asked for it.
const ASKED_FOR: &str = "asked-for.json";

impl Store {
    /// The paths of the files that the player added. Nothing if the player made
    /// the pack, or if what it came with wasn't remembered.
    pub async fn added_by_you(&self, api: &Api, id: &str) -> Result<Option<Vec<String>>> {
        let folder = self.folder(id)?;
        let pack = read_pack(&folder)?;
        let Some(origin) = &pack.origin else {
            return Ok(None);
        };
        let Some(record) = origin.files(&folder) else {
            return Ok(None);
        };
        let names: HashSet<String> = record.keys().map(|path| bare(path)).collect();
        let hashes: HashSet<&str> = record.values().map(String::as_str).collect();
        let asked = read_set(&copied(&folder, ASKED_FOR));
        let mut yours: Vec<&PackFile> = pack
            .files
            .iter()
            .filter(|f| {
                !hashes.contains(f.sha512.to_lowercase().as_str())
                    && !names.contains(&bare(&f.path))
                    && !asked.contains(&key(f))
            })
            .collect();
        // A file that was updated has another name and content, but is still the
        // same project. The record doesn't say which, so Modrinth is asked once.
        if yours.iter().any(|f| f.project_id.is_some()) {
            let cache = copied(&folder, &format!("{}.projects.json", origin.record));
            let mut projects = read_set(&cache);
            if !cache.is_file() {
                let came = record.iter().filter(|(path, _)| is_content(path));
                let came: Vec<String> = came.map(|(_, hash)| hash.clone()).collect();
                if !came.is_empty() {
                    let found = api.versions_by_hash(&came).await?;
                    projects = found.into_values().map(|v| v.project_id).collect();
                }
                fs::write(&cache, serde_json::to_vec(&projects)?)?;
            }
            yours.retain(|f| f.project_id.as_ref().is_none_or(|p| !projects.contains(p)));
        }
        Ok(Some(yours.iter().map(|f| f.path.clone()).collect()))
    }
}

pub(super) fn note_asked_for<'a>(
    folder: &Path,
    files: impl Iterator<Item = &'a PackFile>,
) -> Result<()> {
    let path = copied(folder, ASKED_FOR);
    let mut all = read_set(&path);
    all.extend(files.map(key));
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, serde_json::to_vec(&all)?)?;
    Ok(())
}

fn read_set(path: &Path) -> BTreeSet<String> {
    let text = fs::read(path).ok();
    text.and_then(|t| serde_json::from_slice(&t).ok())
        .unwrap_or_default()
}
