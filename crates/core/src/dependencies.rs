//! The map of what a project needs, what those need in turn, and what it can work
//! together with.

use std::collections::{HashMap, HashSet};

use futures_util::{StreamExt, TryStreamExt, stream};
use serde::Serialize;

use crate::{
    Api, Dependency, DependencyKind, Kind, Pack, PackFile, Project, Result, Version,
    inside::FileAt,
    jar::Inside,
    resolve::{Wanted, pick, satisfies},
    store::SHADER_MODS,
};

/// Real mods need far less. This keeps a strange one from asking for ever.
const MAX_PROJECTS: usize = 80;
const PARALLEL: usize = 6;

/// The project itself is the first of `projects`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DependencyMap {
    pub projects: Vec<Related>,
    pub links: Vec<Link>,
    /// Names of files that it needs and that aren't on Modrinth.
    pub elsewhere: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Related {
    pub id: String,
    pub title: String,
    pub icon_url: Option<String>,
    /// Nothing for what can't be added to a pack, such as a data pack.
    pub kind: Option<Kind>,
    /// Whether there is a version for this pack. Only looked up for what is needed
    /// or optional.
    pub available: bool,
    /// Whether it has a page. A mod inside another one can be unknown on Modrinth.
    pub has_page: bool,
}

/// One project says something about another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Link {
    pub from: String,
    pub to: String,
    pub kind: DependencyKind,
}

impl Api {
    /// What a project needs in this pack. For what is in the pack already, that
    /// goes by the version it has there. Everything needed is followed all the way,
    /// also for what is optional for the project itself.
    pub async fn dependency_map(
        &self,
        pack: &Pack,
        project: &str,
        kind: Kind,
    ) -> Result<DependencyMap> {
        let mut found: Vec<String> = vec![project.to_owned()];
        let mut without = HashSet::new();
        let mut links: Vec<Link> = Vec::new();
        let mut elsewhere = Vec::new();
        let mut files = HashMap::new();
        let mut level = vec![Step {
            is_first: true,
            by: None,
            wanted: Wanted::new(kind, project),
        }];
        while !level.is_empty() {
            let looks = level.into_iter().map(|step| self.look(pack, step));
            let looks: Vec<Look> = stream::iter(looks).buffered(PARALLEL).try_collect().await?;
            level = Vec::new();
            for look in looks {
                let Some(id) = look.project else {
                    continue;
                };
                if let Some((from, kind)) = look.by {
                    // Two that point at each other would otherwise be drawn twice.
                    let link = Link {
                        from,
                        to: id.clone(),
                        kind,
                    };
                    if link.from != link.to && !links.contains(&link) {
                        links.push(link);
                    }
                    if found.contains(&id) {
                        continue;
                    }
                    if found.len() >= MAX_PROJECTS {
                        links.pop();
                        continue;
                    }
                    found.push(id.clone());
                }
                files.extend(look.file.map(|file| (id.clone(), file)));
                let Some(dependencies) = look.dependencies else {
                    without.insert(id);
                    continue;
                };
                for dep in dependencies {
                    let follow = dep.kind == DependencyKind::Required
                        || (look.is_first && dep.kind == DependencyKind::Optional);
                    if !follow && !look.is_first {
                        continue;
                    }
                    if dep.project_id.is_none() && dep.version_id.is_none() {
                        if dep.kind == DependencyKind::Required {
                            elsewhere.extend(dep.file_name);
                        }
                        continue;
                    }
                    level.push(Step {
                        is_first: false,
                        wanted: Wanted::needed(&dep, &id, look.kind),
                        by: Some((id.clone(), dep.kind)),
                    });
                }
            }
        }

        // What is inside something optional is only shown on its own page.
        let needed = reached(&links, &found[0], &[DependencyKind::Required]);
        let looks = needed.into_iter().filter_map(|id| {
            let file = files.remove(&id)?;
            Some(async move { (id, self.inside(file, pack.loader).await) })
        });
        let insides: Vec<_> = stream::iter(looks).buffered(PARALLEL).collect().await;
        let insides = insides
            .into_iter()
            .flat_map(|(id, all)| all.into_iter().map(move |inside| (id.clone(), inside)));
        let insides: Vec<(String, Inside)> = insides.collect();
        let hashes: Vec<String> = insides.iter().map(|(_, i)| i.sha512.clone()).collect();
        let known = if hashes.is_empty() {
            HashMap::new()
        } else {
            self.versions_by_hash(&hashes).await?
        };
        for version in known.values() {
            if !found.contains(&version.project_id) {
                found.push(version.project_id.clone());
            }
        }
        let projects = self.projects(&found).await?;
        let mut unknown: Vec<Related> = Vec::new();
        for (owner, inside) in insides {
            let to = match known.get(&inside.sha512) {
                Some(version) => version.project_id.clone(),
                None => match projects.values().find(|p| is_called(p, &inside)) {
                    Some(project) => project.id.clone(),
                    None => {
                        let new = without_page(&inside);
                        let id = new.id.clone();
                        if !unknown.contains(&new) {
                            unknown.push(new);
                        }
                        id
                    }
                },
            };
            if !is_part_of(&inside, &owner, &links, &projects) {
                embed(&mut links, owner, to);
            }
        }
        // Leaves out what only something optional needed that turned out to be inside.
        let follow = [DependencyKind::Required, DependencyKind::Optional];
        let used = reached(&links, &found[0], &follow);
        links.retain(|l| used.contains(&l.from));

        let related = |id: &String| {
            let known = projects.get(id);
            Related {
                id: id.clone(),
                available: known.is_some() && !without.contains(id),
                has_page: known.is_some(),
                kind: known.and_then(|p| Kind::from_project_type(&p.project_type)),
                icon_url: known.and_then(|p| p.icon_url.clone()),
                title: known.map_or("No longer on Modrinth".into(), |p| p.title.clone()),
            }
        };
        let mut projects: Vec<Related> = found.iter().map(related).collect();
        projects.extend(unknown);
        let is_drawn = |p: &Related| p.id == found[0] || links.iter().any(|l| l.to == p.id);
        projects.retain(is_drawn);
        Ok(DependencyMap {
            projects,
            links,
            elsewhere,
        })
    }

    /// Finds out which project it is, and what the version for the pack says.
    async fn look(&self, pack: &Pack, step: Step) -> Result<Look> {
        let Step {
            is_first,
            by,
            wanted,
        } = step;
        let link = by.as_ref().map(|(_, kind)| kind);
        let look = |project, kind, dependencies| Look {
            is_first,
            by: by.clone(),
            project,
            kind,
            dependencies,
            file: None,
        };
        let same = |f: &&PackFile| {
            let ids = wanted.project.as_deref().zip(f.project_id.as_deref());
            ids.is_some_and(|(a, b)| satisfies(pack, b, a))
        };
        if let Some(file) = pack.files.iter().find(same)
            && file.version_id.is_some()
        {
            let kind = Kind::of(file).unwrap_or(Kind::Mod);
            let mut dependencies = file.dependencies.clone();
            if is_first && kind == Kind::Shader {
                dependencies.extend(self.shader_needs(pack).await?);
            }
            let at = FileAt {
                url: file.url.clone(),
                sha512: file.sha512.clone(),
                size: file.size,
            };
            return Ok(Look {
                file: (kind == Kind::Mod).then_some(at),
                ..look(file.project_id.clone(), kind, Some(dependencies))
            });
        }
        if matches!(
            link,
            Some(DependencyKind::Incompatible | DependencyKind::Embedded | DependencyKind::Unknown)
        ) {
            let project = match (&wanted.project, &wanted.version) {
                (None, Some(version)) => self.known_version(version).await?.map(|v| v.project_id),
                (project, _) => project.clone(),
            };
            return Ok(look(project, Kind::Mod, Some(Vec::new())));
        }
        match pick(self, pack, &wanted).await {
            Ok((Some(version), kind)) => {
                let at = version.main_file().map(|f| FileAt {
                    url: f.url.clone(),
                    sha512: f.hashes.sha512.clone(),
                    size: f.size,
                });
                let mut dependencies = version.dependencies;
                if is_first && kind == Kind::Shader {
                    dependencies.extend(self.shader_needs(pack).await?);
                }
                Ok(Look {
                    file: at.filter(|_| kind == Kind::Mod),
                    ..look(Some(version.project_id), kind, Some(dependencies))
                })
            }
            Ok((None, kind)) => Ok(look(wanted.project.clone(), kind, None)),
            Err(error) if error.is_not_found() => Ok(look(wanted.project.clone(), Kind::Mod, None)),
            Err(error) => Err(error),
        }
    }

    async fn known_version(&self, id: &str) -> Result<Option<Version>> {
        match self.version(id).await {
            Err(error) if error.is_not_found() => Ok(None),
            version => version.map(Some),
        }
    }

    /// Shaders don't say that they need a shader mod.
    async fn shader_needs(&self, pack: &Pack) -> Result<Option<Dependency>> {
        let needs = |project: &str| Dependency {
            project_id: Some(project.to_owned()),
            version_id: None,
            file_name: None,
            kind: DependencyKind::Required,
        };
        let is_there = |id: &str| {
            let mut ids = pack.files.iter().filter_map(|f| f.project_id.as_deref());
            ids.any(|other| other == id)
        };
        if let Some((id, _)) = SHADER_MODS.iter().find(|(id, _)| is_there(id)) {
            return Ok(Some(needs(id)));
        }
        let tags = Kind::Mod.accepted_tags(pack.loader);
        for (id, _) in SHADER_MODS {
            if self
                .best_version(id, &pack.minecraft, tags)
                .await?
                .is_some()
            {
                return Ok(Some(needs(id)));
            }
        }
        Ok(None)
    }

    /// The project that a web address on Modrinth is about, if it can be added to a
    /// pack. `name` is the last part of the address.
    pub async fn find_project(&self, name: &str) -> Result<Option<Related>> {
        let found: HashMap<_, _> = self.projects(&[name.to_owned()]).await?;
        let found = found.into_values().next();
        Ok(found.and_then(|p| {
            let kind = Kind::from_project_type(&p.project_type)?;
            Some(Related {
                id: p.id,
                title: p.title,
                icon_url: p.icon_url,
                kind: Some(kind),
                available: true,
                has_page: true,
            })
        }))
    }
}

struct Step {
    is_first: bool,
    by: Option<(String, DependencyKind)>,
    wanted: Wanted,
}

struct Look {
    is_first: bool,
    by: Option<(String, DependencyKind)>,
    project: Option<String>,
    kind: Kind,
    /// Nothing when there is no version for the pack.
    dependencies: Option<Vec<Dependency>>,
    /// The mod itself, to look inside.
    file: Option<FileAt>,
}

/// Only what is the same for every way to write a name.
fn letters(name: &str) -> String {
    let kept = name.chars().filter(|c| c.is_alphanumeric());
    kept.flat_map(char::to_lowercase).collect()
}

/// Mods often carry a build of another mod that isn't on Modrinth itself.
fn is_called(project: &Project, inside: &Inside) -> bool {
    let names = [&inside.id, &inside.name].map(|n| letters(n));
    let slug = project.slug.as_deref().unwrap_or_default();
    [slug, &project.title]
        .iter()
        .any(|n| names.contains(&letters(n)))
}

fn is_fabric_api(project: &Project) -> bool {
    letters(&project.title).contains("fabricapi")
}

/// Whether it is only a piece of the mod that it is in, or of the Fabric API which that
/// one needs anyway.
fn is_part_of(
    inside: &Inside,
    owner: &str,
    links: &[Link],
    projects: &HashMap<String, Project>,
) -> bool {
    let Some(project) = projects.get(owner) else {
        return false;
    };
    if !inside.is_fabric_api {
        return letters(&project.title).starts_with(&letters(&inside.name));
    }
    let mut needs = links
        .iter()
        .filter(|l| l.from == owner && l.kind == DependencyKind::Required);
    is_fabric_api(project) || needs.any(|l| projects.get(&l.to).is_some_and(is_fabric_api))
}

fn without_page(inside: &Inside) -> Related {
    let (id, title) = if inside.is_fabric_api {
        ("fabric-api", "Parts of Fabric API")
    } else {
        (inside.id.as_str(), inside.name.as_str())
    };
    Related {
        // No id on Modrinth has a colon.
        id: format!("inside:{id}"),
        title: title.to_owned(),
        icon_url: None,
        kind: None,
        available: true,
        has_page: false,
    }
}

/// Packyard still adds what is needed as a file of its own. What was optional is
/// already there.
fn embed(links: &mut Vec<Link>, from: String, to: String) {
    if from == to {
        return;
    }
    match links.iter_mut().find(|l| l.from == from && l.to == to) {
        Some(link) if link.kind == DependencyKind::Optional => link.kind = DependencyKind::Embedded,
        Some(_) => {}
        None => links.push(Link {
            from,
            to,
            kind: DependencyKind::Embedded,
        }),
    }
}

/// The start and all that links of these kinds lead to from there.
fn reached(links: &[Link], start: &str, kinds: &[DependencyKind]) -> Vec<String> {
    let mut found = vec![start.to_owned()];
    let mut at = 0;
    while let Some(id) = found.get(at).cloned() {
        for link in links.iter().filter(|l| l.from == id) {
            if kinds.contains(&link.kind) && !found.contains(&link.to) {
                found.push(link.to.clone());
            }
        }
        at += 1;
    }
    found
}
