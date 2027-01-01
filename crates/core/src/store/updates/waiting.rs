//! How many updates a pack can get, for the library. That takes the same check as
//! the list of updates, so the answer is kept until something changes.

use std::{fs, path::PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};

use super::{CACHE, Risk, downloaded, find_newer};
use crate::{Api, Kind, Pack, PackFile, Result, Store, Version};

/// In the folder of the pack.
const COUNT: &str = "waiting.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Waiting {
    /// The number of a newer version of the whole modpack.
    pub modpack: Option<String>,
    /// How many updates can be installed now. Not counted for a modpack from
    /// Modrinth, because its maker chose those versions.
    pub files: usize,
}

/// An earlier answer.
#[derive(Serialize, Deserialize)]
struct Count {
    /// Changes when the pack does, or when there are other new versions.
    of: String,
    files: usize,
}

impl Store {
    pub async fn waiting_updates(&self, api: &Api, id: &str) -> Result<Waiting> {
        if let Some(newer) = self.newer_versions(api, id).await? {
            let best = newer
                .versions
                .into_iter()
                .find(|v| Some(&v.id) == newer.best.as_ref());
            return Ok(Waiting {
                modpack: best.map(|v| v.number),
                files: 0,
            });
        }
        let pack = self.get(id)?;
        let may = |f: &&PackFile| {
            f.is_on() && !f.pinned && f.project_id.is_some() && Kind::of(f).is_some()
        };
        let files: Vec<&PackFile> = pack.files.iter().filter(may).collect();
        let newer = find_newer(api, &pack, &files).await?;
        let newer: Vec<Version> = newer.into_iter().filter_map(|n| n.next).collect();
        if newer.is_empty() {
            return Ok(Waiting::default());
        }

        let place = self.folder(id)?.join(COUNT);
        let of = summary(&pack, &newer)?;
        let known = fs::read(&place).ok();
        let known = known.and_then(|text| serde_json::from_slice::<Count>(&text).ok());
        let files = match known {
            Some(count) if count.of == of => count.files,
            _ => {
                let files = self.count_updates(api, id).await?;
                // Without this it is only counted again the next time.
                let _ = fs::write(&place, serde_json::to_vec(&Count { of, files })?);
                files
            }
        };
        Ok(Waiting {
            modpack: None,
            files,
        })
    }

    async fn count_updates(&self, api: &Api, id: &str) -> Result<usize> {
        let kept = self.waiting_cache(id);
        let mut have = downloaded(&self.cache(id));
        have.extend(downloaded(&kept));
        // The player can look at the updates or change the pack in the meantime.
        let temp = self.temp()?;
        let api = api.with_local(have);
        let report = self
            .look_for_updates(&api, id, &temp.path, &|_, _| {})
            .await?;
        let _ = fs::remove_dir_all(&kept);
        let _ = fs::create_dir_all(self.root.join(CACHE));
        let _ = temp.keep_as(&kept);
        let usable = report.updates.iter().filter(|u| u.risk != Risk::WouldBreak);
        Ok(usable.count())
    }

    pub(super) fn waiting_cache(&self, id: &str) -> PathBuf {
        self.cache(&format!("{id}-waiting"))
    }
}

fn summary(pack: &Pack, newer: &[Version]) -> Result<String> {
    let newer: Vec<&String> = newer.iter().map(|v| &v.id).collect();
    // The app's version, because a newer one can judge differently.
    let all = serde_json::to_vec(&(pack, newer, env!("CARGO_PKG_VERSION")))?;
    Ok(hex::encode(Sha512::digest(all)))
}
