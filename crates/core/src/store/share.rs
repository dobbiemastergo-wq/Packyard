use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::Path,
};

use serde::Serialize;
use uuid::Uuid;

use super::{
    Origin, Source, Store,
    culprit::is_searching,
    download_all,
    origin::Known,
    write_pack,
    zipping::{ABOUT, Shared, about_shared, looks},
};
use crate::{
    Api, Loader, Pack, PackFile, Progress, Result, Version,
    api::IDS_PER_REQUEST,
    content::{hash_content, is_content},
    extras,
    kind::OFF,
    mrpack::write_zip,
    paths::safe_file_name,
    share_code::{self, Contents, Entry},
};

#[derive(Debug, Serialize)]
pub struct ShareCode {
    pub code: String,
    /// Mods and other files that the code can't hold, because Modrinth doesn't
    /// have them.
    pub left_out: Vec<String>,
    /// How many files aren't in the code because they are switched off.
    pub off: usize,
}

/// What a code would install.
#[derive(Debug, Serialize)]
pub struct SharedPack {
    pub name: String,
    pub minecraft: String,
    pub loader: Loader,
    pub loader_version: String,
    pub files: Vec<PackFile>,
    /// How many files were taken off Modrinth since the code was made.
    pub missing: usize,
}

/// Something that a code can't hold.
struct LeftOut {
    title: String,
    /// Nothing if the pack doesn't have the file itself.
    path: Option<String>,
}

/// A code, with what else there is to know to make a file of the pack.
struct Written {
    pack: Pack,
    code: String,
    left_out: Vec<LeftOut>,
    off: usize,
    /// Names and sizes of the files that the code does hold.
    holds: Vec<(String, u64)>,
}

impl Store {
    /// Makes a code that holds the pack's mods, but none of its settings.
    pub async fn share(&self, api: &Api, id: &str) -> Result<ShareCode> {
        let written = self.write_code(api, id).await?;
        Ok(ShareCode {
            code: written.code,
            left_out: written.left_out.into_iter().map(|f| f.title).collect(),
            off: written.off,
        })
    }

    /// Makes a small file with the code and what it can't hold: the settings of the
    /// mods, files that aren't on Modrinth, and how the pack looks. Returns the names
    /// of files that aren't in it because the pack doesn't have them.
    pub async fn share_file(&self, api: &Api, id: &str, to: &Path) -> Result<Vec<String>> {
        let written = self.write_code(api, id).await?;
        let mut extras = extras::choose(&self.game_folder(id)?, None)?;
        // The keys and video settings are the player's own, not the pack's.
        extras.retain(|name| !name.to_lowercase().starts_with("options"));
        let (_, game, extras) = self.parts(id, Some(&extras))?;
        let shared = Shared {
            code: written.code,
            size: written.holds.iter().map(|(_, size)| size).sum(),
            files: written.holds.into_iter().map(|(title, _)| title).collect(),
        };
        let mut texts = vec![(ABOUT.to_owned(), about_shared(&written.pack, shared)?)];
        texts.extend(looks(&self.folder(id)?)?);
        let (inside, gone): (Vec<_>, Vec<_>) =
            written.left_out.into_iter().partition(|f| f.path.is_some());
        let inside: HashSet<String> = inside.into_iter().filter_map(|f| f.path).collect();
        let keep = |path: &Path| {
            let path = path.to_string_lossy().replace('\\', "/");
            !is_content(&path) || inside.contains(&path)
        };
        write_zip(&texts, "", &game, &extras, keep, to)?;
        Ok(gone.into_iter().map(|f| f.title).collect())
    }

    async fn write_code(&self, api: &Api, id: &str) -> Result<Written> {
        let pack = self.get(id)?;
        if is_searching(&self.folder(id)?) {
            self.ready(id)?;
        }
        let game = self.game_folder(id)?;
        // Looks at the files themselves, because players also add and replace mods
        // in the folder.
        let mut hashed = tokio::task::spawn_blocking(move || hash_content(&game))
            .await
            .map_err(io::Error::from)??;
        // Codes have no mark for files that are off, so a friend would get them
        // switched on.
        let all = hashed.len();
        hashed.retain(|(path, _)| !path.ends_with(OFF));
        let off = all - hashed.len();
        let hashes: Vec<String> = hashed.iter().map(|(_, hash)| hash.clone()).collect();
        let versions = if hashes.is_empty() {
            HashMap::new()
        } else {
            api.versions_by_hash(&hashes).await?
        };

        let listed: HashMap<&str, &PackFile> =
            pack.files.iter().map(|f| (f.path.as_str(), f)).collect();
        let mut files: Vec<Entry> = Vec::new();
        let mut left_out = Vec::new();
        let mut holds = Vec::new();
        for (path, hash) in &hashed {
            let (folder, name) = path.split_once('/').unwrap_or_default();
            let known = listed.get(path.as_str());
            let entry = versions
                .get(hash)
                // A code only says which version, so it can't point at an extra file.
                .filter(|v| {
                    v.main_file()
                        .is_some_and(|f| f.hashes.sha512.eq_ignore_ascii_case(hash))
                })
                .and_then(|v| {
                    let automatic = known.is_some_and(|f| f.automatic);
                    Some((Entry::new(folder, automatic, &v.id)?, v.main_file()?.size))
                });
            let title = known.map_or(name.to_owned(), |f| f.title.clone());
            match entry {
                Some((entry, size)) => {
                    if !files.iter().any(|f| f.version_id == entry.version_id) {
                        holds.push((title, size));
                        files.push(entry);
                    }
                }
                None => left_out.push(LeftOut {
                    title,
                    path: Some(path.clone()),
                }),
            }
        }
        let seen: HashSet<&str> = hashed.iter().map(|(path, _)| path.as_str()).collect();
        let unseen = pack
            .files
            .iter()
            .filter(|f| f.is_on() && !seen.contains(f.path.as_str()));
        left_out.extend(unseen.map(|f| LeftOut {
            title: f.title.clone(),
            path: None,
        }));

        let code = share_code::write(&Contents {
            name: pack.name.clone(),
            minecraft: pack.minecraft.clone(),
            loader: pack.loader,
            loader_version: pack.loader_version.clone(),
            files,
        })?;
        Ok(Written {
            pack,
            code,
            left_out,
            off,
            holds,
        })
    }

    /// Downloads the mods in a code into a new pack.
    pub async fn install_shared(
        &self,
        api: &Api,
        code: &str,
        progress: Progress<'_>,
    ) -> Result<Pack> {
        let temp = self.temp()?;
        let pack = unpack_code(api, code, &temp.path, progress).await?;
        temp.keep_as(&self.root.join(&pack.id))?;
        Ok(pack)
    }
}

/// Downloads the mods in a code and makes a pack of them in this empty folder.
pub(super) async fn unpack_code(
    api: &Api,
    code: &str,
    folder: &Path,
    progress: Progress<'_>,
) -> Result<Pack> {
    let shared = api.read_code(code).await?;
    // Pasted text can have more around the code.
    let code = share_code::write(&share_code::read(code)?)?;
    let mut pack = Pack {
        stand_ins: Default::default(),
        id: Uuid::new_v4().to_string(),
        name: shared.name,
        version: "1.0.0".into(),
        minecraft: shared.minecraft,
        loader: shared.loader,
        loader_version: shared.loader_version,
        files: shared.files,
        origin: None,
    };
    let game = folder.join("files");
    fs::create_dir(&game)?;
    download_all(api, &pack.files, &game, progress).await?;
    let known = Known::new(&pack.files, &[]);
    pack.origin = Some(Origin::save(folder, Source::Code { code }, known).await?);
    write_pack(folder, &pack)?;
    Ok(pack)
}

impl Api {
    /// Looks up what a code would install, without installing it.
    pub async fn read_code(&self, code: &str) -> Result<SharedPack> {
        let contents = share_code::read(code)?;
        let ids: Vec<String> = contents
            .files
            .iter()
            .map(|f| f.version_id.clone())
            .collect();
        let versions = self.versions(&ids).await?;
        let projects: HashSet<String> = versions.values().map(|v| v.project_id.clone()).collect();
        let projects = self
            .projects(&projects.into_iter().collect::<Vec<_>>())
            .await?;

        let mut files = Vec::new();
        let mut taken = HashSet::new();
        for entry in &contents.files {
            let Some(version) = versions.get(&entry.version_id) else {
                continue;
            };
            let Some(file) = version.main_file() else {
                continue;
            };
            let name = safe_file_name(&file.filename)?;
            let mut path = format!("{}/{name}", entry.folder);
            // Two projects can use the same file name.
            if !taken.insert(path.to_lowercase()) {
                path = format!("{}/{}-{name}", entry.folder, version.id);
                if !taken.insert(path.to_lowercase()) {
                    continue;
                }
            }
            let project = projects.get(&version.project_id);
            files.push(PackFile {
                path,
                title: project.map_or(file.filename.clone(), |p| p.title.clone()),
                version_number: Some(version.version_number.clone()),
                project_id: Some(version.project_id.clone()),
                version_id: Some(version.id.clone()),
                icon_url: project.and_then(|p| p.icon_url.clone()),
                url: file.url.clone(),
                sha1: file.hashes.sha1.clone(),
                sha512: file.hashes.sha512.clone(),
                size: file.size,
                automatic: entry.automatic,
                pinned: false,
                dependencies: version.dependencies.clone(),
            });
        }
        Ok(SharedPack {
            missing: contents.files.len() - files.len(),
            name: contents.name,
            minecraft: contents.minecraft,
            loader: contents.loader,
            loader_version: contents.loader_version,
            files,
        })
    }

    /// Versions by their id. Ids that Modrinth doesn't have are left out.
    async fn versions(&self, ids: &[String]) -> Result<HashMap<String, Version>> {
        let mut found = HashMap::new();
        for chunk in ids.chunks(IDS_PER_REQUEST) {
            let query = [("ids", serde_json::to_string(chunk)?)];
            let page: Vec<Version> = self.get(self.modrinth("/versions"), &query).await?;
            found.extend(page.into_iter().map(|v| (v.id.clone(), v)));
        }
        Ok(found)
    }
}
