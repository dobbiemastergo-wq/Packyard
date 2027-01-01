//! Finds community versions of a mod that has none for a pack, such as a port to
//! another mod loader or a continuation. One only counts if its file answers to
//! the same mod id as the original, so that the mods that need the original are
//! content with it. Nothing is used before the player chooses it.

use serde::Serialize;

use super::{Store, download_all, read_pack};
use crate::{
    Api, Error, Filter, Kind, Loader, Pack, PackFile, Result, Version,
    jar::{self, Mod},
    paths::safe_file_name,
    resolve::{self, Wanted},
};

/// Each one that is looked into has to be downloaded.
const MOST_LOOKED_INTO: usize = 8;
const MOST_OFFERED: usize = 3;
const LARGEST: u64 = 100 * 1024 * 1024;

/// Words that a port adds to the name of the original.
/// Some put the mod loader in their title, which a port to another one doesn't.
const LOADER_WORDS: &[&str] = &["fabric", "forge", "neoforge", "quilt"];
const PORT_WORDS: &[&str] = &[
    "community",
    "continuation",
    "continued",
    "edition",
    "fabric",
    "for",
    "forge",
    "neoforge",
    "port",
    "ported",
    "quilt",
    "reborn",
    "refabricated",
    "reforged",
    "renewed",
    "the",
    "unofficial",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MissingMod {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Port {
    pub id: String,
    pub title: String,
    pub author: String,
    pub description: String,
    pub downloads: u64,
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StandIns {
    pub missing: MissingMod,
    pub ports: Vec<Port>,
}

impl Store {
    /// What could take the place of the mod that kept `wanted` from being added.
    /// `error` is what adding it said. Nothing if that was about something else,
    /// or if there is no community version that does the job.
    pub async fn find_stand_ins(
        &self,
        api: &Api,
        id: &str,
        wanted: Wanted,
        error: &str,
    ) -> Result<Option<StandIns>> {
        let pack = read_pack(&self.folder(id)?)?;
        if pack.loader == Loader::Vanilla || wanted.kind != Some(Kind::Mod) {
            return Ok(None);
        }
        let own = wanted.project.clone();
        let missing = match resolve::plan(api, &pack, vec![wanted]).await {
            Ok(plan) => {
                let absent = plan.absent.into_iter().find(|a| a.why == error);
                absent.and_then(|a| a.project)
            }
            Err(Error::Message(why)) if why == error => own,
            Err(Error::Message(_)) => None,
            Err(other) => return Err(other),
        };
        let Some(missing) = missing else {
            return Ok(None);
        };
        let found = api.projects(std::slice::from_ref(&missing)).await?;
        let Some(original) = found.get(&missing) else {
            return Ok(None);
        };
        let title = original.title.clone();
        let ports = self.ports_of(api, &pack, &missing, &title).await?;
        if ports.is_empty() {
            return Ok(None);
        }
        let missing = MissingMod { id: missing, title };
        Ok(Some(StandIns { missing, ports }))
    }

    /// Community versions of `missing` for a Minecraft version and mod loader that
    /// the pack doesn't have yet.
    pub async fn find_ports(
        &self,
        api: &Api,
        id: &str,
        (minecraft, loader): (&str, Loader),
        missing: &str,
    ) -> Result<Vec<Port>> {
        let mut pack = read_pack(&self.folder(id)?)?;
        pack.minecraft = minecraft.to_owned();
        pack.loader = loader;
        let found = api.projects(&[missing.to_owned()]).await?;
        match found.get(missing) {
            Some(original) if loader != Loader::Vanilla => {
                self.ports_of(api, &pack, missing, &original.title).await
            }
            _ => Ok(Vec::new()),
        }
    }

    /// Remembers that the player wants `port` wherever this pack needs `missing`
    /// and that has no version.
    pub fn use_stand_in(&self, id: &str, missing: &str, port: &str) -> Result<()> {
        let folder = self.ready_for(id, true)?;
        let mut pack = read_pack(&folder)?;
        pack.stand_ins.insert(missing.to_owned(), port.to_owned());
        super::write_pack(&folder, &pack)
    }

    async fn ports_of(
        &self,
        api: &Api,
        pack: &Pack,
        original: &str,
        title: &str,
    ) -> Result<Vec<Port>> {
        let tags = pack.loader.accepted_tags();
        let filter = Filter::default();
        let on = (pack.minecraft.as_str(), pack.loader);
        let name = name_of(title);
        let text = name.join(" ");
        let page = api.search_with(Kind::Mod, &text, on, &filter, 0).await?;
        let mut candidates: Vec<_> = page
            .hits
            .into_iter()
            .filter(|h| h.project_id != original && extra_words(&h.title, &name).is_some())
            .collect();
        // Add-ons are named after the original too. Ports add little to the name.
        // A name of only loader words would match everything.
        candidates.retain(|_| !name.is_empty());
        candidates.sort_by_key(|h| {
            let extra = extra_words(&h.title, &name).unwrap_or_default();
            !extra.iter().all(|w| PORT_WORDS.contains(&w.as_str()))
        });
        candidates.truncate(MOST_LOOKED_INTO);
        if candidates.is_empty() {
            return Ok(Vec::new());
        }
        let Some(id) = self.mod_id(api, pack, original).await? else {
            return Ok(Vec::new());
        };
        let mut ports = Vec::new();
        for hit in candidates {
            let Some(version) = api
                .best_version(&hit.project_id, &pack.minecraft, tags)
                .await?
            else {
                continue;
            };
            // What needs the original is an add-on of it, not a port.
            let needs = &version.dependencies;
            if needs
                .iter()
                .any(|d| d.project_id.as_deref() == Some(original))
            {
                continue;
            }
            let Some(own) = self.own_mod(api, &version, pack.loader).await? else {
                continue;
            };
            let mut ids = std::iter::once(&own.id).chain(own.provides.iter().map(|p| &p.0));
            if !ids.any(|other| plain(other) == id) {
                continue;
            }
            ports.push(Port {
                id: hit.project_id,
                title: hit.title,
                author: hit.author,
                description: hit.description,
                downloads: hit.downloads,
                icon_url: hit.icon_url,
            });
            if ports.len() == MOST_OFFERED {
                break;
            }
        }
        Ok(ports)
    }

    /// The id that the original goes by in the game, read from its newest file,
    /// whatever that is for.
    async fn mod_id(&self, api: &Api, pack: &Pack, original: &str) -> Result<Option<String>> {
        let mut versions = api.all_versions(original).await?;
        versions.sort_by(|a, b| b.date_published.cmp(&a.date_published));
        // One for the same mod loader says it best.
        let tags = pack.loader.accepted_tags();
        versions.sort_by_key(|v| !v.loaders.iter().any(|l| tags.contains(&l.as_str())));
        for version in versions {
            let loader = [
                Loader::Fabric,
                Loader::NeoForge,
                Loader::Forge,
                Loader::Quilt,
            ]
            .into_iter()
            .find(|loader| {
                let own = loader.accepted_tags()[0];
                version.loaders.iter().any(|l| l == own)
            });
            let Some(loader) = loader else { continue };
            let own = self.own_mod(api, &version, loader).await?;
            return Ok(own.map(|m| plain(&m.id)));
        }
        Ok(None)
    }

    /// Downloads a version beside the pack to read what it says about itself.
    async fn own_mod(&self, api: &Api, version: &Version, loader: Loader) -> Result<Option<Mod>> {
        let Some(file) = version.main_file().filter(|f| f.size <= LARGEST) else {
            return Ok(None);
        };
        let temp = self.temp()?;
        let path = safe_file_name(&file.filename)?;
        let wanted = PackFile {
            path: path.to_owned(),
            title: path.to_owned(),
            version_number: None,
            project_id: None,
            version_id: None,
            icon_url: None,
            url: file.url.clone(),
            sha1: file.hashes.sha1.clone(),
            sha512: file.hashes.sha512.clone(),
            size: file.size,
            automatic: false,
            pinned: false,
            dependencies: Vec::new(),
        };
        download_all(api, &[wanted], &temp.path, &|_, _| {}).await?;
        // A file that can't be read says nothing.
        Ok(jar::read_own(&temp.path.join(path), loader).ok().flatten())
    }
}

/// `fabric_api` and `fabric-api` are the same.
fn plain(id: &str) -> String {
    let letters = id.chars().filter(char::is_ascii_alphanumeric);
    letters.collect::<String>().to_lowercase()
}

/// A name without its apostrophes and marks, word by word.
fn words(name: &str) -> Vec<String> {
    let name = name.to_lowercase().replace(['\'', '’'], "");
    let words = name.split(|c: char| !c.is_alphanumeric());
    words.filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

/// The words of a name, without the mod loaders in it.
fn name_of(title: &str) -> Vec<String> {
    let mut name = words(title);
    name.retain(|w| !LOADER_WORDS.contains(&w.as_str()));
    name
}

/// What a title says besides the name of the original. Nothing if it doesn't
/// have all of that name.
fn extra_words(title: &str, name: &[String]) -> Option<Vec<String>> {
    let mut left = words(title);
    // "The Twilight Forest" is also "Twilight Forest".
    for word in name.iter().filter(|w| *w != "the") {
        let at = left.iter().position(|other| other == word)?;
        left.remove(at);
    }
    Some(left)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_what_a_port_adds_to_a_name() {
        let extra = |title, name| extra_words(title, &words(name));
        assert_eq!(
            extra("Create Fabric", "Create"),
            Some(vec!["fabric".into()])
        );
        assert_eq!(
            extra("Farmer's Delight Refabricated", "Farmers Delight"),
            Some(vec!["refabricated".into()])
        );
        assert_eq!(
            extra("Twilight Forest", "The Twilight Forest"),
            Some(vec![])
        );
        assert_eq!(extra("Chef's Delight", "Farmer's Delight"), None);
        let name = name_of("Repurposed Structures - Neoforge/Forge");
        assert_eq!(
            extra_words("Repurposed Structures - Quilt/Fabric", &name),
            Some(vec!["quilt".into(), "fabric".into()])
        );
    }
}
