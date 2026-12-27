//! Lists of projects on Modrinth: the collections that players make there, and
//! which projects in such a list work with a Minecraft version and mod loader.

use std::collections::{HashMap, HashSet};

use reqwest::Url;
use serde::{Deserialize, Serialize};

use crate::{Api, Error, Kind, Loader, Result, api::IDS_PER_REQUEST, versions::is_newer};

/// A project on Modrinth, with enough to show it in a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub project_id: String,
    pub kind: Kind,
    pub title: String,
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Collection {
    /// As in the address of its page.
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon_url: Option<String>,
    /// Mods first, and then by title.
    pub items: Vec<Item>,
    /// How many projects can't be in a pack by themselves, such as modpacks.
    pub others: usize,
    /// The newest Minecraft version and the mod loader that most of it is for.
    pub suggested: Option<(String, Loader)>,
}

#[derive(Deserialize)]
struct Listed {
    id: String,
    title: String,
    project_type: String,
    icon_url: Option<String>,
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    loaders: Vec<String>,
}

impl Api {
    /// Looks up a public collection by the address of its page.
    pub async fn collection(&self, link: &str) -> Result<Collection> {
        #[derive(Deserialize)]
        struct Reply {
            name: String,
            description: Option<String>,
            icon_url: Option<String>,
            projects: Vec<String>,
        }
        let id = collection_id(link).ok_or_else(|| {
            Error::msg("That isn't a link to a collection. It looks like modrinth.com/collection/…")
        })?;
        let url = format!("{}/collection/{id}", self.endpoints.modrinth_v3);
        let found: Reply = match self.get(url, &[]).await {
            Err(error) if error.is_not_found() => {
                return Err(Error::msg(
                    "This collection doesn't exist, or it is private. Only its owner can make it public, on Modrinth.",
                ));
            }
            found => found?,
        };
        let mut all = Vec::new();
        for chunk in found.projects.chunks(IDS_PER_REQUEST) {
            let query = [("ids", serde_json::to_string(chunk)?)];
            let page: Vec<Listed> = self.get(self.modrinth("/projects"), &query).await?;
            all.extend(page);
        }
        let total = all.len();
        let mut all: Vec<(Kind, Listed)> = all
            .into_iter()
            .filter_map(|p| Some((Kind::from_project_type(&p.project_type)?, p)))
            .collect();
        all.sort_by_key(|(kind, p)| (*kind as u8, p.title.to_lowercase()));
        Ok(Collection {
            id,
            name: found.name,
            description: found.description.unwrap_or_default(),
            icon_url: found.icon_url,
            others: total - all.len(),
            suggested: suggest(&all),
            items: all
                .into_iter()
                .map(|(kind, p)| Item {
                    project_id: p.id,
                    kind,
                    title: p.title,
                    icon_url: p.icon_url,
                })
                .collect(),
        })
    }

    /// The ids of the projects that have a version for this Minecraft and loader.
    pub async fn which_fit(
        &self,
        items: &[Item],
        minecraft: &str,
        loader: Loader,
    ) -> Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Page {
            hits: Vec<Hit>,
        }
        #[derive(Deserialize)]
        struct Hit {
            project_id: String,
        }
        let mut fit = Vec::new();
        for kind in Kind::ALL {
            let tags = kind.accepted_tags(loader);
            // Without a mod loader, only resource packs do something.
            if tags.is_empty() || (loader == Loader::Vanilla && kind == Kind::Shader) {
                continue;
            }
            let ids: Vec<String> = items
                .iter()
                .filter(|i| i.kind == kind)
                .map(|i| format!("project_id:{}", i.project_id))
                .collect();
            // The search looks at each version by itself. What a project says about
            // itself mixes all of them, so its Fabric and its 1.21.1 can be two versions.
            for chunk in ids.chunks(IDS_PER_REQUEST) {
                let facets = serde_json::to_string(&[
                    chunk.to_vec(),
                    vec![format!("versions:{minecraft}")],
                    tags.iter().map(|t| format!("categories:{t}")).collect(),
                ])?;
                let query = [("facets", facets), ("limit", IDS_PER_REQUEST.to_string())];
                let page: Page = self.get(self.modrinth("/search"), &query).await?;
                fit.extend(page.hits.into_iter().map(|h| h.project_id));
            }
        }
        Ok(fit)
    }
}

/// Only takes links to Modrinth itself, with or without `https://`.
fn collection_id(link: &str) -> Option<String> {
    let link = link.trim();
    let url = Url::parse(link)
        .ok()
        .filter(Url::has_host)
        .or_else(|| Url::parse(&format!("https://{link}")).ok())?;
    if !matches!(url.host_str()?, "modrinth.com" | "www.modrinth.com") {
        return None;
    }
    let mut parts = url.path_segments()?;
    let id = parts
        .next()
        .filter(|p| *p == "collection")
        .and(parts.next())?;
    let is_id = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric());
    is_id.then(|| id.to_owned())
}

fn suggest(all: &[(Kind, Listed)]) -> Option<(String, Loader)> {
    // Quilt also runs Fabric mods, so it would win from Fabric more often than
    // players want it.
    const LOADERS: [Loader; 3] = [Loader::Fabric, Loader::NeoForge, Loader::Forge];
    let mut counts: HashMap<(&str, usize), usize> = HashMap::new();
    for (kind, project) in all {
        let versions: HashSet<&str> = project.game_versions.iter().map(String::as_str).collect();
        let releases = versions
            .into_iter()
            .filter(|v| v.chars().all(|c| c.is_ascii_digit() || c == '.'));
        for version in releases {
            for (i, loader) in LOADERS.iter().enumerate() {
                let tags = loader.accepted_tags();
                if *kind != Kind::Mod || project.loaders.iter().any(|l| tags.contains(&l.as_str()))
                {
                    *counts.entry((version, i)).or_default() += 1;
                }
            }
        }
    }
    let best = counts.into_iter().reduce(|a, b| {
        let ((version, loader), count) = a;
        let ((other, other_loader), other_count) = b;
        let better = other_count > count
            || other_count == count
                && (is_newer(other, version) || other == version && other_loader < loader);
        if better { b } else { a }
    });
    best.map(|((version, loader), _)| (version.to_owned(), LOADERS[loader]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_reads_links_to_collections_on_modrinth() {
        for good in [
            "https://modrinth.com/collection/JSXAlxBY",
            " modrinth.com/collection/JSXAlxBY/ ",
            "https://www.modrinth.com/collection/JSXAlxBY?sort=newest#top",
        ] {
            assert_eq!(collection_id(good).as_deref(), Some("JSXAlxBY"), "{good}");
        }
        for bad in [
            "",
            "JSXAlxBY",
            "https://modrinth.com/mod/sodium",
            "https://modrinth.com/collection/",
            "https://modrinth.com/collection/..%2Fuser",
            "https://modrinth.com.example/collection/JSXAlxBY",
        ] {
            assert_eq!(collection_id(bad), None, "{bad}");
        }
    }

    #[test]
    fn suggests_what_most_of_it_is_for() {
        let project = |kind, versions: &[&str], loaders: &[&str]| {
            let owned = |all: &[&str]| all.iter().map(|s| s.to_string()).collect();
            let listed = Listed {
                id: String::new(),
                title: String::new(),
                project_type: String::new(),
                icon_url: None,
                game_versions: owned(versions),
                loaders: owned(loaders),
            };
            (kind, listed)
        };
        let all = [
            project(Kind::Mod, &["1.20.1", "1.21.1", "1.21.10"], &["fabric"]),
            project(Kind::Mod, &["1.20.1", "1.21.10"], &["neoforge", "fabric"]),
            project(Kind::Mod, &["1.20.1", "26w01a"], &["forge"]),
            project(Kind::ResourcePack, &["1.21.10", "26w01a"], &["minecraft"]),
        ];
        assert_eq!(suggest(&all), Some(("1.21.10".into(), Loader::Fabric)));
        assert_eq!(suggest(&all[2..3]), Some(("1.20.1".into(), Loader::Forge)));
        assert_eq!(suggest(&[]), None);
    }
}
