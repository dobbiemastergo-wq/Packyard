//! The Modrinth pack format: <https://docs.modrinth.com/modpacks/format>

use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::{
    Api, Error, Loader, Pack, PackFile, Progress, Result,
    api::hash_file,
    archive::Archive,
    content::list_rest,
    extras::{OPTIONS, without_server},
    loaders::forge,
    paths::safe_relative,
    store::{ABOUT, download_all, preview_own},
};

pub(crate) const INDEX: &str = "modrinth.index.json";
/// What to include when sharing a pack. Worlds, screenshots, logs and personal
/// settings stay on the player's PC.
pub(crate) const SHARED_FOLDERS: [&str; 8] = [
    "mods",
    "config",
    "defaultconfigs",
    "kubejs",
    "scripts",
    "resourcepacks",
    "shaderpacks",
    "datapacks",
];

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Index {
    format_version: u32,
    game: String,
    version_id: String,
    name: String,
    files: Vec<IndexFile>,
    dependencies: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IndexFile {
    path: String,
    hashes: IndexHashes,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    env: Option<Env>,
    downloads: Vec<String>,
    file_size: u64,
}

impl IndexFile {
    /// Not something that only a server needs.
    fn for_players(&self) -> bool {
        self.env.as_ref().is_none_or(|e| e.client != "unsupported")
    }
}

#[derive(Serialize, Deserialize)]
struct IndexHashes {
    sha1: String,
    sha512: String,
}

#[derive(Serialize, Deserialize)]
struct Env {
    client: String,
    server: String,
}

/// What a pack file holds, to show before anything is downloaded.
#[derive(Debug, Serialize)]
pub struct Preview {
    pub name: String,
    pub version: String,
    pub minecraft: String,
    pub loader: Loader,
    /// File names, without `.jar`.
    pub mods: Vec<String>,
    /// How many bytes will be downloaded.
    pub size: u64,
}

pub fn preview(file: &Path) -> Result<Preview> {
    let mut zip = Archive::open(file)?;
    if let Some(root) = zip.folder_with(ABOUT) {
        return preview_own(&mut zip, &root);
    }
    let root = zip.folder_with(INDEX).unwrap_or_default();
    let index = read_index(&mut zip, &root)?;
    let (minecraft, loader, _) = needs(&index)?;
    let wanted: Vec<&IndexFile> = index.files.iter().filter(|f| f.for_players()).collect();
    let inside = zip.names().iter().filter_map(|name| {
        let name = name.strip_prefix(&root)?;
        name.strip_prefix("overrides/")
            .or_else(|| name.strip_prefix("client-overrides/"))
    });
    let mut mods: Vec<String> = wanted
        .iter()
        .map(|f| f.path.as_str())
        .chain(inside)
        .filter_map(|path| path.strip_prefix("mods/")?.strip_suffix(".jar"))
        .filter(|name| !name.contains('/'))
        .map(str::to_owned)
        .collect();
    mods.sort_by_key(|name| name.to_lowercase());
    mods.dedup();
    Ok(Preview {
        minecraft: minecraft.to_owned(),
        loader,
        mods,
        size: wanted
            .iter()
            .map(|f| f.file_size)
            .fold(0, u64::saturating_add),
        name: index.name,
        version: index.version_id,
    })
}

/// Fills the empty game folder. `root` is where the pack is in the zip.
pub async fn import(
    api: &Api,
    zip: &mut Archive,
    root: &str,
    game: &Path,
    id: String,
    progress: Progress<'_>,
) -> Result<Pack> {
    let index = read_index(zip, root)?;

    let (minecraft, loader, loader_version) = needs(&index)?;
    let (minecraft, loader_version) = (minecraft.to_owned(), loader_version.to_owned());

    let mut files = Vec::new();
    for entry in index.files {
        if !entry.for_players() {
            continue;
        }
        safe_relative(&entry.path)?;
        let url = entry
            .downloads
            .into_iter()
            .find(|u| api.may_download(u))
            .ok_or_else(|| {
                Error::msg(format!(
                    "{} would be downloaded from a site Packyard doesn't trust",
                    entry.path
                ))
            })?;
        let path = entry.path.replace('\\', "/");
        files.push(PackFile {
            title: path.rsplit('/').next().unwrap_or(&path).to_owned(),
            path,
            version_number: None,
            project_id: None,
            version_id: None,
            icon_url: None,
            url,
            sha1: entry.hashes.sha1,
            sha512: entry.hashes.sha512.to_lowercase(),
            size: entry.file_size,
            automatic: false,
            pinned: false,
            dependencies: Vec::new(),
        });
    }
    let mut seen = HashSet::new();
    if let Some(twice) = files.iter().find(|f| !seen.insert(f.path.to_lowercase())) {
        return Err(Error::msg(format!("This pack lists {} twice", twice.path)));
    }

    // Names and icons are nice to have. The pack works without them.
    let mut named = files.clone();
    let names = async {
        let _ = identify(api, &mut named).await;
        Ok(())
    };
    tokio::try_join!(download_all(api, &files, game, progress), names)?;
    let mut files = named;
    for file in &mut files {
        // Some packs give a size that is a bit off.
        file.size = fs::metadata(game.join(safe_relative(&file.path)?))?.len();
    }
    for layer in ["overrides/", "client-overrides/"] {
        zip.unpack_folder(&format!("{root}{layer}"), game)?;
    }
    list_rest(api, &mut files, game, loader).await?;

    Ok(Pack {
        stand_ins: Default::default(),
        id,
        name: index.name,
        version: index.version_id,
        minecraft,
        loader,
        loader_version,
        files,
        origin: None,
    })
}

/// The Minecraft version, the mod loader and its version.
fn needs(index: &Index) -> Result<(&str, Loader, &str)> {
    let minecraft = index
        .dependencies
        .get("minecraft")
        .ok_or_else(|| Error::msg("This pack doesn't say which Minecraft version it needs"))?;
    let (loader, version) = Loader::ALL
        .into_iter()
        .find_map(|l| Some((l, index.dependencies.get(l.mrpack_key()?)?.as_str())))
        // A pack that only needs Minecraft.
        .or((index.dependencies.len() == 1).then_some((Loader::Vanilla, "")))
        .ok_or_else(|| Error::msg("This pack uses a mod loader Packyard doesn't know"))?;
    let version = match loader {
        Loader::Forge => forge::build_number(minecraft, version),
        _ => version,
    };
    Ok((minecraft, loader, version))
}

fn read_index(zip: &mut Archive, root: &str) -> Result<Index> {
    let text = zip.read(&format!("{root}{INDEX}"))?;
    let text = text.ok_or_else(|| Error::msg("This isn't a Modrinth pack (.mrpack) file"))?;
    let index: Index = serde_json::from_slice(&text)?;
    if index.format_version != 1 || index.game != "minecraft" {
        return Err(Error::msg(
            "This pack was made for a newer format than Packyard understands",
        ));
    }
    Ok(index)
}

async fn identify(api: &Api, files: &mut [PackFile]) -> Result<()> {
    let hashes: Vec<String> = files.iter().map(|f| f.sha512.clone()).collect();
    let versions = api.versions_by_hash(&hashes).await?;
    let ids: HashSet<String> = versions.values().map(|v| v.project_id.clone()).collect();
    let projects = api.projects(&ids.into_iter().collect::<Vec<_>>()).await?;
    for file in files {
        let Some(version) = versions.get(&file.sha512) else {
            continue;
        };
        if let Some(project) = projects.get(&version.project_id) {
            file.title = project.title.clone();
            file.icon_url = project.icon_url.clone();
        }
        file.version_number = Some(version.version_number.clone());
        file.project_id = Some(version.project_id.clone());
        file.version_id = Some(version.id.clone());
        file.dependencies = version.dependencies.clone();
    }
    Ok(())
}

/// `extras` are what goes in besides [`SHARED_FOLDERS`], see [`crate::extras`].
/// `beside` is for Packyard itself, and other launchers skip it.
pub fn export(
    api: &Api,
    pack: &Pack,
    game: &Path,
    extras: &[String],
    beside: Vec<(String, Vec<u8>)>,
    to: &Path,
) -> Result<()> {
    let mut linked = HashSet::new();
    let mut files = Vec::new();
    for file in &pack.files {
        let path = safe_relative(&file.path)?;
        let on_disk = game.join(&path);
        if !on_disk.exists() {
            return Err(Error::msg(format!(
                "{} is missing from the pack's folder. Remove it from the pack or add it again.",
                file.title
            )));
        }
        // A file that was changed by hand is packed as it is, not linked.
        let (sha1, sha512) = hash_file(&on_disk)?;
        if sha512 != file.sha512 || !api.may_download(&file.url) {
            continue;
        }
        linked.insert(path);
        files.push(IndexFile {
            path: file.path.clone(),
            hashes: IndexHashes { sha1, sha512 },
            env: None,
            downloads: vec![file.url.clone()],
            file_size: file.size,
        });
    }
    let mut dependencies = BTreeMap::from([("minecraft".into(), pack.minecraft.clone())]);
    if let Some(key) = pack.loader.mrpack_key() {
        dependencies.insert(key.into(), pack.loader_version.clone());
    }
    let index = Index {
        format_version: 1,
        game: "minecraft".into(),
        version_id: pack.version.clone(),
        name: pack.name.clone(),
        files,
        dependencies,
    };

    let mut texts = vec![(INDEX.to_owned(), serde_json::to_vec_pretty(&index)?)];
    texts.extend(beside);
    write_zip(
        &texts,
        "overrides/",
        game,
        extras,
        |path| !linked.contains(path),
        to,
    )
}

/// Writes a pack file with these texts, and the shared files and extras that `keep`
/// accepts in the folder `inside`.
pub(crate) fn write_zip(
    texts: &[(String, Vec<u8>)],
    inside: &str,
    game: &Path,
    extras: &[String],
    keep: impl Fn(&Path) -> bool,
    to: &Path,
) -> Result<()> {
    // Write next to the target first, so a failed export never replaces a good file.
    let mut temp_name = to.as_os_str().to_owned();
    temp_name.push(".part");
    let temp = Path::new(&temp_name);
    let result =
        fill_zip(texts, inside, game, extras, keep, temp).and_then(|()| Ok(fs::rename(temp, to)?));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

fn fill_zip(
    texts: &[(String, Vec<u8>)],
    inside: &str,
    game: &Path,
    extras: &[String],
    keep: impl Fn(&Path) -> bool,
    to: &Path,
) -> Result<()> {
    let mut zip = ZipWriter::new(File::create(to)?);
    let options = SimpleFileOptions::default();
    for (name, text) in texts {
        zip.start_file(name.as_str(), options)?;
        zip.write_all(text)?;
    }
    for name in SHARED_FOLDERS
        .into_iter()
        .chain(extras.iter().map(String::as_str))
    {
        let top = game.join(name);
        if !top.exists() {
            continue;
        }
        for entry in WalkDir::new(top).sort_by_file_name() {
            let entry = entry.map_err(io::Error::from)?;
            let Ok(relative) = entry.path().strip_prefix(game) else {
                continue;
            };
            // The game keeps session.lock locked while a world is open.
            if !entry.file_type().is_file()
                || entry.file_name() == "session.lock"
                || !keep(relative)
            {
                continue;
            }
            let name = relative.to_string_lossy().replace('\\', "/");
            // Mods are zips already. Packing them again only takes time.
            let packed = [".jar", ".zip", ".disabled"]
                .iter()
                .any(|e| name.ends_with(e));
            let options = if packed {
                options.compression_method(CompressionMethod::Stored)
            } else {
                options
            };
            zip.start_file(format!("{inside}{name}"), options)?;
            if name.eq_ignore_ascii_case(OPTIONS) {
                zip.write_all(&without_server(&fs::read(entry.path())?))?;
            } else {
                io::copy(&mut File::open(entry.path())?, &mut zip)?;
            }
        }
    }
    zip.finish()?;
    Ok(())
}
