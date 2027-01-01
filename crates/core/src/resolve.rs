use std::collections::VecDeque;

use crate::{
    Api, Dependency, DependencyKind, Error, Kind, Pack, PackFile, Result, Version, loaders::quilt,
    paths::safe_file_name,
};

pub struct Plan {
    pub files: Vec<PackFile>,
    pub notes: Vec<String>,
    pub absent: Vec<Absent>,
}

/// Something a file is said to need and that can't be found. Authors sometimes
/// list the needs of their Fabric version for every mod loader, so the file itself
/// has the last word.
pub struct Absent {
    /// The project that is said to need it.
    pub by: String,
    /// The one that can't be found, if it is known.
    pub project: Option<String>,
    pub why: String,
}

#[derive(Clone)]
pub struct Wanted {
    /// Nothing if it has to be looked up.
    pub kind: Option<Kind>,
    pub project: Option<String>,
    pub version: Option<String>,
    pub needed_by: Option<String>,
}

impl Wanted {
    /// Something the player asked for.
    pub fn new(kind: Kind, project: &str) -> Self {
        Self {
            kind: Some(kind),
            project: Some(project.to_owned()),
            version: None,
            needed_by: None,
        }
    }

    /// Something that a file of this kind says it needs.
    pub fn needed(dep: &Dependency, by: &str, kind: Kind) -> Self {
        Self {
            // Mods need other mods. Resource packs and shaders can need either.
            kind: (kind == Kind::Mod).then_some(Kind::Mod),
            project: dep.project_id.clone(),
            version: dep.version_id.clone(),
            needed_by: Some(by.to_owned()),
        }
    }
}

/// At the end of what `plan_add` says about a clash.
pub const NOTHING_ADDED: &str = ", so nothing was added";

/// Works out everything that has to be downloaded to add these to a pack,
/// including what they need. Fails if the result would contain files that say
/// they don't work together.
pub async fn plan_add(api: &Api, pack: &Pack, wanted: Vec<Wanted>) -> Result<Plan> {
    let plan = plan(api, pack, wanted).await?;
    if let Some((a, b)) = find_clash(&pack.files, &plan.files) {
        return Err(Error::msg(format!(
            "{a} says it doesn't work with {b}{NOTHING_ADDED}"
        )));
    }
    Ok(plan)
}

/// Like `plan_add`, but it doesn't look for clashes, and fails if something that is
/// needed can't be found.
pub async fn plan_all(api: &Api, pack: &Pack, wanted: Vec<Wanted>) -> Result<Plan> {
    let mut plan = plan(api, pack, wanted).await?;
    match plan.absent.pop() {
        Some(absent) => Err(Error::Message(absent.why)),
        None => Ok(plan),
    }
}

/// Picks a file for each wanted project that isn't in the pack yet, and for
/// everything those need in turn.
pub async fn plan(api: &Api, pack: &Pack, wanted: Vec<Wanted>) -> Result<Plan> {
    let mut queue = VecDeque::from(wanted);
    let mut chosen: Vec<(Version, Kind, bool)> = Vec::new();
    let mut notes = Vec::new();
    let mut absent = Vec::new();

    while let Some(wanted) = queue.pop_front() {
        let have = |id: &str| {
            let stand_in = pack.stand_ins.get(id);
            let mut all = chosen.iter().map(|(v, ..)| v.project_id.as_str());
            installed(pack, id)
                || all.any(|other| {
                    quilt::same_mod(pack.loader, id, other)
                        || stand_in.is_some_and(|port| port == other)
                })
        };
        if wanted.project.as_deref().is_some_and(have) {
            continue;
        }
        let picked = match pick(api, pack, &wanted).await {
            Err(error) if error.is_not_found() && wanted.needed_by.is_some() => None,
            picked => Some(picked?),
        };
        let (version, kind) = match (picked, &wanted.needed_by) {
            (Some((Some(version), kind)), _) => (version, kind),
            (Some((None, kind)), None) => return Err(no_version(api, pack, &wanted, kind).await),
            (Some((None, kind)), Some(by)) => {
                let why = no_version(api, pack, &wanted, kind).await.to_string();
                absent.push(Absent {
                    by: by.clone(),
                    project: wanted.project.clone(),
                    why,
                });
                continue;
            }
            (None, by) => {
                absent.push(Absent {
                    by: by.clone().unwrap_or_default(),
                    project: wanted.project.clone(),
                    why: "It needs something that is no longer on Modrinth".into(),
                });
                continue;
            }
        };
        if have(&version.project_id) {
            continue;
        }
        for dep in required(&version.dependencies) {
            if dep.project_id.is_none() && dep.version_id.is_none() {
                let what = dep.file_name.as_deref().unwrap_or("another file");
                notes.push(format!("It also needs {what}, which isn't on Modrinth."));
                continue;
            }
            queue.push_back(Wanted::needed(dep, &version.project_id, kind));
        }
        chosen.push((version, kind, wanted.needed_by.is_some()));
    }

    let ids: Vec<String> = chosen.iter().map(|(v, ..)| v.project_id.clone()).collect();
    let projects = api.projects(&ids).await?;
    let mut files = Vec::new();
    for (version, kind, automatic) in chosen {
        let project = projects.get(&version.project_id);
        let title = project.map_or(version.project_id.clone(), |p| p.title.clone());
        let file = version
            .main_file()
            .ok_or_else(|| Error::msg(format!("{title} has no file to download")))?;
        files.push(PackFile {
            path: format!("{}/{}", kind.folder(), safe_file_name(&file.filename)?),
            title,
            version_number: Some(version.version_number.clone()),
            project_id: Some(version.project_id.clone()),
            version_id: Some(version.id.clone()),
            icon_url: project.and_then(|p| p.icon_url.clone()),
            url: file.url.clone(),
            sha1: file.hashes.sha1.clone(),
            sha512: file.hashes.sha512.clone(),
            size: file.size,
            automatic,
            pinned: false,
            dependencies: version.dependencies.clone(),
        });
    }
    Ok(Plan {
        files,
        notes,
        absent,
    })
}

pub fn installed(pack: &Pack, project: &str) -> bool {
    pack.files
        .iter()
        .filter_map(|f| f.project_id.as_deref())
        .any(|other| satisfies(pack, other, project))
}

/// Whether having the project `has` in the pack means that `needed` is there: it
/// is the same, or the player chose it to stand in.
pub fn satisfies(pack: &Pack, has: &str, needed: &str) -> bool {
    quilt::same_mod(pack.loader, needed, has)
        || pack.stand_ins.get(needed).is_some_and(|port| port == has)
}

pub fn required(deps: &[Dependency]) -> impl Iterator<Item = &Dependency> {
    deps.iter().filter(|d| d.kind == DependencyKind::Required)
}

/// The version a pack should get, if there is one, and what kind of file it is.
pub async fn pick(api: &Api, pack: &Pack, wanted: &Wanted) -> Result<(Option<Version>, Kind)> {
    let kind = match wanted.kind {
        Some(kind) => kind,
        None => look_up_kind(api, wanted).await?,
    };
    let stand_in = wanted.project.as_ref();
    let stand_in = stand_in.and_then(|p| pack.stand_ins.get(p));
    let mut picked = match pick_version(api, pack, wanted, kind).await {
        // One that is gone from Modrinth can have a stand-in too.
        Err(error) if error.is_not_found() && stand_in.is_some() => None,
        picked => picked?,
    };
    if picked.is_none()
        && let Some(port) = stand_in
    {
        let tags = kind.accepted_tags(pack.loader);
        picked = api.best_version(port, &pack.minecraft, tags).await?;
    }
    if wanted.needed_by.is_some() {
        if picked.is_none() {
            picked = quilt::fallback(api, pack, wanted.project.as_deref()).await?;
        }
        if let Some(version) = &picked
            && let Some(better) = quilt::replacement(api, pack, &version.project_id).await?
        {
            picked = Some(better);
        }
    }
    Ok((picked, kind))
}

async fn look_up_kind(api: &Api, wanted: &Wanted) -> Result<Kind> {
    let project = match (&wanted.project, &wanted.version) {
        (Some(project), _) => project.clone(),
        (None, Some(version)) => api.version(version).await?.project_id,
        (None, None) => return Ok(Kind::Mod),
    };
    let found = api.projects(std::slice::from_ref(&project)).await?;
    let kind = found.get(&project).map(|p| p.project_type.as_str());
    Ok(kind.and_then(Kind::from_project_type).unwrap_or(Kind::Mod))
}

async fn pick_version(
    api: &Api,
    pack: &Pack,
    wanted: &Wanted,
    kind: Kind,
) -> Result<Option<Version>> {
    let tags = kind.accepted_tags(pack.loader);
    let mut project = wanted.project.clone();
    if let Some(id) = &wanted.version {
        let exact = api.version(id).await?;
        if exact.fits(&pack.minecraft, tags) {
            return Ok(Some(exact));
        }
        // Authors sometimes point at the version for another Minecraft version.
        project = Some(exact.project_id);
    }
    match project {
        Some(project) => api.best_version(&project, &pack.minecraft, tags).await,
        None => Ok(None),
    }
}

async fn no_version(api: &Api, pack: &Pack, wanted: &Wanted, kind: Kind) -> Error {
    let ids: Vec<String> = [&wanted.project, &wanted.needed_by]
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    let names = api.projects(&ids).await.unwrap_or_default();
    let name = |id: &Option<String>| {
        id.as_ref()
            .and_then(|id| names.get(id))
            .map_or(format!("a required {}", kind.name()), |p| p.title.clone())
    };
    let platform = match kind {
        Kind::Mod => pack.loader.name(),
        Kind::ResourcePack | Kind::Shader => "Minecraft",
    };
    let target = format!("{platform} {}", pack.minecraft);
    Error::msg(match &wanted.needed_by {
        None => format!("There is no version of this {} for {target}", kind.name()),
        Some(_) => format!(
            "{} needs {}, which has no version for {target}",
            name(&wanted.needed_by),
            name(&wanted.project)
        ),
    })
}

/// Finds two files where one is marked as incompatible with the other. Pairs that
/// were already in the pack are the player's business and are left alone.
fn find_clash(existing: &[PackFile], new: &[PackFile]) -> Option<(String, String)> {
    let rejects = |a: &PackFile, b: &PackFile| {
        rejects(
            &a.dependencies,
            b.version_id.as_ref(),
            b.project_id.as_ref(),
        )
    };
    for n in new {
        for other in existing.iter().filter(|f| f.is_on()).chain(new) {
            for (a, b) in [(n, other), (other, n)] {
                if a.path != b.path && rejects(a, b) {
                    return Some((a.title.clone(), b.title.clone()));
                }
            }
        }
    }
    None
}

/// Whether these dependencies mark a version of a project as incompatible.
pub fn rejects(deps: &[Dependency], version: Option<&String>, project: Option<&String>) -> bool {
    deps.iter().any(|d| {
        d.kind == DependencyKind::Incompatible
            && match (&d.version_id, &d.project_id) {
                (Some(id), _) => version == Some(id),
                (None, Some(id)) => project == Some(id),
                (None, None) => false,
            }
    })
}
