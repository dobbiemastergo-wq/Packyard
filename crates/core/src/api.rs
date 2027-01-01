use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use futures_util::StreamExt;
use reqwest::{StatusCode, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha1::Sha1;
use sha2::{Digest, Sha512};
use tokio::io::{AsyncWriteExt, BufWriter};

use crate::{
    Dependency, Error, Filter, Kind, Loader, PackFile, Result, inside::Insides,
    minecraft::is_snapshot,
};

const USER_AGENT: &str = concat!("Packyard/", env!("CARGO_PKG_VERSION"));
const ATTEMPTS: u32 = 3;
/// How much larger a download may be than was said. Some packs have a size that is a
/// bit off, while the hash shows that it is the right file.
const SIZE_MARGIN: u64 = 1024 * 1024;
const WRITE_BUFFER: usize = 256 * 1024;
/// For this Minecraft version NeoForge was still a copy of Forge, with the same
/// kind of installer and under Forge's name.
pub(crate) const FIRST_NEOFORGE: &str = "1.20.1";
pub(crate) const PAGE_SIZE: u32 = 20;
/// Modrinth takes lists of ids in the web address, which can only be so long.
pub(crate) const IDS_PER_REQUEST: usize = 100;

/// Where the services live. Tests point these at a local server.
#[derive(Debug, Clone)]
pub struct Endpoints {
    pub modrinth: String,
    /// Its newer version, which is the only one with collections.
    pub modrinth_v3: String,
    pub fabric: String,
    pub neoforge: String,
    pub neoforge_files: String,
    /// Forge's lists of versions, and the server its downloads are on.
    pub forge: String,
    pub forge_files: String,
    pub quilt: String,
    /// Mojang's list of Minecraft versions. Installing Forge needs the game itself.
    pub minecraft: String,
    /// Mojang's list of the Java that each Minecraft plays with.
    pub java: String,
    /// Where Minecraft's own libraries, and its sounds and languages come from.
    pub libraries: String,
    pub assets: String,
    /// The only hosts files may come from. The `.mrpack` format defines this list.
    pub download_hosts: Vec<String>,
    pub allow_http: bool,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            modrinth: "https://api.modrinth.com/v2".into(),
            modrinth_v3: "https://api.modrinth.com/v3".into(),
            fabric: "https://meta.fabricmc.net/v2".into(),
            neoforge: "https://maven.neoforged.net/api/maven".into(),
            neoforge_files: "https://maven.neoforged.net/releases".into(),
            forge: "https://files.minecraftforge.net/net/minecraftforge/forge".into(),
            forge_files: "https://maven.minecraftforge.net".into(),
            quilt: "https://meta.quiltmc.org/v3".into(),
            minecraft: "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json".into(),
            java: "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json".into(),
            libraries: "https://libraries.minecraft.net".into(),
            assets: "https://resources.download.minecraft.net".into(),
            download_hosts: [
                "cdn.modrinth.com",
                "github.com",
                "raw.githubusercontent.com",
                "gitlab.com",
            ]
            .map(String::from)
            .to_vec(),
            allow_http: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub project_id: String,
    pub title: String,
    pub description: String,
    pub author: String,
    #[serde(default)]
    pub author_id: Option<String>,
    /// The group that it belongs to, if it isn't only from its author.
    #[serde(default)]
    pub organization: Option<String>,
    #[serde(default)]
    pub organization_id: Option<String>,
    pub downloads: u64,
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchPage {
    pub hits: Vec<SearchHit>,
    pub offset: u32,
    pub total_hits: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Project {
    pub id: String,
    pub title: String,
    pub icon_url: Option<String>,
    #[serde(default)]
    pub slug: Option<String>,
    /// `datapack`, or see [`Kind::project_type`].
    #[serde(default)]
    pub project_type: String,
    #[serde(default)]
    pub license: Option<License>,
    /// `required`, `optional`, `unsupported` or `unknown`.
    #[serde(default)]
    pub server_side: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct License {
    /// An SPDX name such as `MIT`, or one that starts with `LicenseRef-`.
    pub id: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Version {
    pub id: String,
    pub project_id: String,
    pub version_number: String,
    pub version_type: String,
    pub date_published: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub files: Vec<VersionFile>,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VersionFile {
    pub url: String,
    pub filename: String,
    pub primary: bool,
    pub size: u64,
    pub hashes: Hashes,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Hashes {
    pub sha1: String,
    pub sha512: String,
}

impl Version {
    /// Whether it is for this Minecraft version and has one of these loader tags.
    pub fn fits(&self, minecraft: &str, tags: &[&str]) -> bool {
        self.game_versions.iter().any(|v| v == minecraft)
            && self.loaders.iter().any(|l| tags.contains(&l.as_str()))
    }

    pub fn main_file(&self) -> Option<&VersionFile> {
        self.files.iter().find(|f| f.primary).or(self.files.first())
    }
}

/// How Modrinth tags the versions that are data packs.
pub(crate) const DATA_PACK_TAGS: &[&str] = &["datapack"];

#[derive(Clone)]
pub struct Api {
    pub(crate) http: reqwest::Client,
    /// For downloads. HTTP/2 would put them all in one connection, which is a lot
    /// slower than one connection for each.
    pub(crate) files: reqwest::Client,
    pub(crate) endpoints: Endpoints,
    /// Files that are already on this PC, by their SHA-512.
    local: Arc<HashMap<String, PathBuf>>,
    /// Remembered, as what is inside a file never changes.
    pub(crate) insides: Arc<Mutex<Insides>>,
}

#[derive(Deserialize)]
struct FabricBuild {
    version: String,
    stable: bool,
}

impl Api {
    pub fn new(endpoints: Endpoints) -> Result<Self> {
        let client = || {
            reqwest::Client::builder()
                .user_agent(USER_AGENT)
                .https_only(!endpoints.allow_http)
                .connect_timeout(Duration::from_secs(15))
                .read_timeout(Duration::from_secs(30))
        };
        Ok(Self {
            http: client().build()?,
            files: client().http1_only().build()?,
            endpoints,
            local: Arc::default(),
            insides: Arc::default(),
        })
    }

    /// The same, but it copies these files instead of downloading them again.
    pub(crate) fn with_local(&self, by_sha512: HashMap<String, PathBuf>) -> Self {
        Self {
            local: Arc::new(by_sha512),
            ..self.clone()
        }
    }

    /// Sends a request and waits for the whole answer.
    pub(crate) async fn fetch(&self, request: reqwest::RequestBuilder) -> Result<Vec<u8>> {
        let mut attempt = 1;
        loop {
            let this_try = request.try_clone().ok_or_else(cant_repeat)?;
            let outcome = self.send(this_try).await?.bytes().await;
            let outcome = outcome.map(|body| body.to_vec()).map_err(Error::from);
            if !start_over(&outcome, attempt).await {
                return outcome;
            }
            attempt += 1;
        }
    }

    async fn fetch_json<T: DeserializeOwned>(&self, request: reqwest::RequestBuilder) -> Result<T> {
        serde_json::from_slice(&self.fetch(request).await?).map_err(Error::BadReply)
    }

    pub(crate) async fn send(&self, request: reqwest::RequestBuilder) -> Result<reqwest::Response> {
        let mut attempt = 1;
        loop {
            let this_try = request.try_clone().ok_or_else(cant_repeat)?;
            let outcome = this_try.send().await;
            let retry = match &outcome {
                Ok(r) => {
                    r.status().is_server_error() || r.status() == StatusCode::TOO_MANY_REQUESTS
                }
                Err(e) => e.is_request() || e.is_timeout(),
            };
            if !retry || attempt == ATTEMPTS {
                let response = outcome?;
                if response.status() == StatusCode::TOO_MANY_REQUESTS {
                    return Err(Error::RateLimited);
                }
                return Ok(response.error_for_status()?);
            }
            pause(attempt).await;
            attempt += 1;
        }
    }

    pub(crate) async fn get<T: DeserializeOwned>(
        &self,
        url: String,
        query: &[(&str, String)],
    ) -> Result<T> {
        self.fetch_json(self.http.get(url).query(query)).await
    }

    pub(crate) fn modrinth(&self, path: &str) -> String {
        format!("{}{path}", self.endpoints.modrinth)
    }

    /// Released Minecraft versions, newest first.
    pub async fn minecraft_versions(&self) -> Result<Vec<String>> {
        #[derive(Deserialize)]
        struct GameVersion {
            version: String,
            version_type: String,
        }
        let all: Vec<GameVersion> = self.get(self.modrinth("/tag/game_version"), &[]).await?;
        Ok(all
            .into_iter()
            .filter(|v| v.version_type == "release")
            .map(|v| v.version)
            .collect())
    }

    /// Also snapshots, newest first. From Mojang itself, because these have to be
    /// the names that the official launcher knows.
    pub async fn minecraft_snapshots_too(&self) -> Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Manifest {
            versions: Vec<Entry>,
        }
        #[derive(Deserialize)]
        struct Entry {
            id: String,
            r#type: String,
        }
        let manifest: Manifest = self.get(self.endpoints.minecraft.clone(), &[]).await?;
        Ok(manifest
            .versions
            .into_iter()
            .filter(|v| v.r#type == "release" || is_snapshot(&v.id))
            .map(|v| v.id)
            .collect())
    }

    /// Mojang's April Fools versions, newest first.
    pub async fn april_fools_versions(&self) -> Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Manifest {
            versions: Vec<Entry>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Entry {
            id: String,
            r#type: String,
            #[serde(default)]
            release_time: String,
        }
        let manifest: Manifest = self.get(self.endpoints.minecraft.clone(), &[]).await?;
        // They have all kinds of names, but come out on the first of April. The one
        // of 2016 was a day early.
        Ok(manifest
            .versions
            .into_iter()
            .filter(|v| {
                let april_first = v.release_time.get(5..10) == Some("04-01");
                v.r#type != "release" && (april_first || v.id == "1.RV-Pre1")
            })
            .map(|v| v.id)
            .collect())
    }

    pub async fn search(
        &self,
        kind: Kind,
        text: &str,
        minecraft: &str,
        loader: Loader,
        offset: u32,
    ) -> Result<SearchPage> {
        let all = Filter::default();
        self.search_with(kind, text, (minecraft, loader), &all, offset)
            .await
    }

    /// Searches what works in a pack with this Minecraft version and mod loader.
    pub async fn search_with(
        &self,
        kind: Kind,
        text: &str,
        (minecraft, loader): (&str, Loader),
        filter: &Filter,
        offset: u32,
    ) -> Result<SearchPage> {
        let what = (kind.project_type(), kind.accepted_tags(loader));
        self.search_for(what, text, minecraft, filter, offset).await
    }

    /// Searches data packs, which go in a world and need no mod loader.
    pub async fn search_data_packs(
        &self,
        text: &str,
        minecraft: &str,
        filter: &Filter,
        offset: u32,
    ) -> Result<SearchPage> {
        let what = ("datapack", DATA_PACK_TAGS);
        self.search_for(what, text, minecraft, filter, offset).await
    }

    async fn search_for(
        &self,
        (project_type, tags): (&str, &[&str]),
        text: &str,
        minecraft: &str,
        filter: &Filter,
        offset: u32,
    ) -> Result<SearchPage> {
        let loaders: Vec<String> = tags.iter().map(|tag| format!("categories:{tag}")).collect();
        let mut facets = vec![
            vec![format!("project_type:{project_type}")],
            vec![format!("versions:{minecraft}")],
            loaders,
        ];
        facets.extend(filter.facets());
        let mut query = vec![
            ("query", text.to_owned()),
            ("facets", serde_json::to_string(&facets)?),
            ("offset", offset.to_string()),
            ("limit", PAGE_SIZE.to_string()),
        ];
        query.extend(filter.sort.map(|sort| ("index", sort.index().to_owned())));
        self.get(self.modrinth("/search"), &query).await
    }

    /// The best version of a project for a pack: the newest full release, or the
    /// newest test version if there is no full release.
    pub async fn best_version(
        &self,
        project: &str,
        minecraft: &str,
        tags: &[&str],
    ) -> Result<Option<Version>> {
        let mut versions: Vec<Version> = self.versions_for(project, minecraft, tags).await?;
        versions.retain(|v| v.fits(minecraft, tags));
        // Dates are ISO 8601 in UTC, so they sort correctly as text.
        versions.sort_by(|a, b| {
            let release = |v: &Version| v.version_type == "release";
            (release(b), &b.date_published).cmp(&(release(a), &a.date_published))
        });
        Ok(versions.into_iter().next())
    }

    /// Every version of a project, for whatever it is.
    pub(crate) async fn all_versions(&self, project: &str) -> Result<Vec<Version>> {
        let url = self.modrinth(&format!("/project/{project}/version"));
        self.get(url, &[]).await
    }

    /// What Modrinth lists for a Minecraft version and these loader tags.
    pub(crate) async fn versions_for<T: DeserializeOwned>(
        &self,
        project: &str,
        minecraft: &str,
        tags: &[&str],
    ) -> Result<Vec<T>> {
        let query = [
            ("loaders", serde_json::to_string(tags)?),
            ("game_versions", serde_json::to_string(&[minecraft])?),
        ];
        let url = self.modrinth(&format!("/project/{project}/version"));
        self.get(url, &query).await
    }

    pub async fn version(&self, id: &str) -> Result<Version> {
        self.get(self.modrinth(&format!("/version/{id}")), &[])
            .await
    }

    pub async fn projects(&self, ids: &[String]) -> Result<HashMap<String, Project>> {
        let mut found = HashMap::new();
        for chunk in ids.chunks(IDS_PER_REQUEST) {
            let query = [("ids", serde_json::to_string(chunk)?)];
            let page: Vec<Project> = self.get(self.modrinth("/projects"), &query).await?;
            found.extend(page.into_iter().map(|p| (p.id.clone(), p)));
        }
        Ok(found)
    }

    /// Looks files up by SHA-512. Files Modrinth doesn't know are left out.
    pub async fn versions_by_hash(&self, sha512: &[String]) -> Result<HashMap<String, Version>> {
        let body = serde_json::json!({ "hashes": sha512, "algorithm": "sha512" });
        let request = self.http.post(self.modrinth("/version_files")).json(&body);
        self.fetch_json(request).await
    }

    /// The newest version of each file for a pack, by the SHA-512 of the file that
    /// is in it now. That can be the same version, or even an older one.
    pub async fn newest_versions(
        &self,
        sha512: &[String],
        minecraft: &str,
        tags: &[&str],
        only_releases: bool,
    ) -> Result<HashMap<String, Version>> {
        let mut body = serde_json::json!({
            "hashes": sha512,
            "algorithm": "sha512",
            "loaders": tags,
            "game_versions": [minecraft],
        });
        if only_releases {
            body["version_types"] = serde_json::json!(["release"]);
        }
        let url = self.modrinth("/version_files/update");
        self.fetch_json(self.http.post(url).json(&body)).await
    }

    /// The recommended version of a mod loader for a Minecraft version.
    pub async fn loader_version(&self, loader: Loader, minecraft: &str) -> Result<String> {
        let found = match loader {
            Loader::Fabric => self.fabric_version(minecraft).await?,
            Loader::NeoForge => self.neoforge_version(minecraft).await?,
            Loader::Forge => self.forge_version(minecraft).await?,
            Loader::Quilt => self.quilt_version(minecraft).await?,
            Loader::Vanilla => Some(String::new()),
        };
        found.ok_or_else(|| {
            Error::msg(format!(
                "{} doesn't support Minecraft {minecraft}",
                loader.name()
            ))
        })
    }

    /// Every version of a mod loader for a Minecraft version, newest first.
    pub async fn loader_versions(&self, loader: Loader, minecraft: &str) -> Result<Vec<String>> {
        Ok(match loader {
            Loader::Fabric => {
                let builds = self.fabric_builds(minecraft).await?;
                builds.into_iter().map(|b| b.version).collect()
            }
            Loader::NeoForge => self.neoforge_versions(minecraft).await?,
            Loader::Forge => self.forge_versions(minecraft).await?,
            Loader::Quilt => self.quilt_versions(minecraft).await?,
            Loader::Vanilla => Vec::new(),
        })
    }

    /// The loader version that the player asked for, if it exists, and otherwise
    /// the recommended one.
    pub async fn chosen_loader_version(
        &self,
        loader: Loader,
        minecraft: &str,
        chosen: Option<&str>,
    ) -> Result<String> {
        let Some(version) = chosen.filter(|v| !v.is_empty()) else {
            return self.loader_version(loader, minecraft).await;
        };
        let all = self.loader_versions(loader, minecraft).await?;
        if !all.iter().any(|v| v == version) {
            return Err(Error::msg(format!(
                "{} {version} isn't made for Minecraft {minecraft}",
                loader.name()
            )));
        }
        // Quilt lists some that can't be downloaded.
        if loader == Loader::Quilt {
            self.quilt_profile(minecraft, version).await?;
        }
        Ok(version.to_owned())
    }

    async fn fabric_version(&self, minecraft: &str) -> Result<Option<String>> {
        let builds = self.fabric_builds(minecraft).await?;
        let best = builds.iter().find(|b| b.stable).or(builds.first());
        Ok(best.map(|b| b.version.clone()))
    }

    async fn fabric_builds(&self, minecraft: &str) -> Result<Vec<FabricBuild>> {
        #[derive(Deserialize)]
        struct Entry {
            loader: FabricBuild,
        }
        let url = format!("{}/versions/loader/{minecraft}", self.endpoints.fabric);
        let builds: Vec<Entry> = match self.get(url, &[]).await {
            // How Fabric's server says that it doesn't know this Minecraft version.
            Err(Error::Network(e)) if e.status() == Some(StatusCode::BAD_REQUEST) => {
                return Ok(Vec::new());
            }
            builds => builds?,
        };
        Ok(builds.into_iter().map(|b| b.loader).collect())
    }

    /// The version file the official launcher needs to start Fabric.
    pub async fn fabric_profile(&self, minecraft: &str, loader: &str) -> Result<serde_json::Value> {
        let url = format!(
            "{}/versions/loader/{minecraft}/{loader}/profile/json",
            self.endpoints.fabric
        );
        self.get(url, &[]).await
    }

    /// Downloads NeoForge's installer and checks it against the published hash.
    pub async fn neoforge_installer(&self, version: &str, to: &Path) -> Result<()> {
        let url = format!(
            "{}/net/neoforged/neoforge/{version}/neoforge-{version}-installer.jar",
            self.endpoints.neoforge_files
        );
        let expected = self.send(self.http.get(format!("{url}.sha512"))).await?;
        let expected = expected.text().await?;
        let jar = self.fetch(self.http.get(&url)).await?;
        if !hex::encode(Sha512::digest(&jar)).eq_ignore_ascii_case(expected.trim()) {
            return Err(Error::msg("The NeoForge download was damaged. Try again."));
        }
        Ok(tokio::fs::write(to, jar).await?)
    }

    async fn neoforge_version(&self, minecraft: &str) -> Result<Option<String>> {
        Ok(recommended_neoforge(
            &self.neoforge_versions(minecraft).await?,
        ))
    }

    async fn neoforge_versions(&self, minecraft: &str) -> Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Listing {
            versions: Vec<String>,
        }
        // Then there is no need to ask, also when the server is down.
        if is_before_neoforge(minecraft) {
            return Ok(Vec::new());
        }
        let first = minecraft == FIRST_NEOFORGE;
        let name = if first { "forge" } else { "neoforge" };
        let url = format!(
            "{}/versions/releases/net/neoforged/{name}",
            self.endpoints.neoforge
        );
        let versions = self.get::<Listing>(url, &[]).await?.versions;
        if first {
            let prefix = format!("{minecraft}-");
            let builds = versions
                .iter()
                .rev()
                .filter_map(|v| v.strip_prefix(&prefix));
            return Ok(builds.map(String::from).collect());
        }
        Ok(matching_neoforge(&versions, minecraft))
    }

    /// Whether a pack file may point at this address.
    pub fn may_download(&self, url: &str) -> bool {
        Url::parse(url).is_ok_and(|u| {
            let scheme = u.scheme() == "https" || self.endpoints.allow_http;
            let host = u.host_str().unwrap_or_default();
            scheme && self.endpoints.download_hosts.iter().any(|h| h == host)
        })
    }

    /// Says whether it worked. If not, the file has to be downloaded after all.
    async fn copy_local(&self, file: &PackFile, to: &Path) -> bool {
        let wanted = file.sha512.to_lowercase();
        let Some(from) = self.local.get(&wanted) else {
            return false;
        };
        if tokio::fs::copy(from, to).await.is_err() {
            return false;
        }
        let copy = to.to_owned();
        let hash = tokio::task::spawn_blocking(move || hash_file(&copy)).await;
        matches!(hash, Ok(Ok((_, sha512))) if sha512 == wanted)
    }

    /// Downloads a file and refuses it unless its hash is as expected.
    pub async fn download(&self, file: &PackFile, to: &Path) -> Result<()> {
        if !self.may_download(&file.url) {
            return Err(Error::msg(format!(
                "{} would be downloaded from a site Packyard doesn't trust",
                file.title
            )));
        }
        if let Some(parent) = to.parent() {
            // Not in the background: that would go on after a stop, and make the work
            // folder again after it was deleted.
            std::fs::create_dir_all(parent)?;
        }
        if self.copy_local(file, to).await {
            return Ok(());
        }
        let mut attempt = 1;
        loop {
            let outcome = self.download_once(file, to).await;
            if !start_over(&outcome, attempt).await {
                return outcome;
            }
            attempt += 1;
        }
    }

    async fn download_once(&self, file: &PackFile, to: &Path) -> Result<()> {
        let wrong = || {
            Error::msg(format!(
                "The download of {} was damaged. Try again.",
                file.title
            ))
        };
        let response = self.send(self.files.get(&file.url)).await?;
        let mut stream = response.bytes_stream();
        let out = tokio::fs::File::create(to).await?;
        let mut out = BufWriter::with_capacity(WRITE_BUFFER, out);
        let (mut hash, mut size) = (Sha512::new(), 0u64);
        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            size += chunk.len() as u64;
            if size > file.size.saturating_add(SIZE_MARGIN) {
                return Err(wrong());
            }
            hash.update(&chunk);
            out.write_all(&chunk).await?;
        }
        out.flush().await?;
        let hash = hex::encode(hash.finalize());
        if !hash.eq_ignore_ascii_case(&file.sha512) {
            return Err(wrong());
        }
        Ok(())
    }
}

fn cant_repeat() -> Error {
    Error::msg("This request can't be repeated")
}

async fn pause(attempt: u32) {
    tokio::time::sleep(Duration::from_millis(400) * attempt).await;
}

/// Whether to try a download again, because the connection was lost halfway.
async fn start_over<T>(outcome: &Result<T>, attempt: u32) -> bool {
    let again = attempt < ATTEMPTS && outcome.as_ref().is_err_and(Error::is_cut_off);
    if again {
        pause(attempt).await;
    }
    again
}

/// Whether this Minecraft is older than the first one that got NeoForge.
fn is_before_neoforge(minecraft: &str) -> bool {
    let numbers = |version: &str| -> Option<Vec<u32>> {
        version.split('.').map(|part| part.parse().ok()).collect()
    };
    let version = numbers(minecraft);
    version.is_some() && version < numbers(FIRST_NEOFORGE)
}

/// NeoForge versions start with the Minecraft version they are for, without the
/// old leading "1.": 21.1.77 is for 1.21.1, 21.0.10 for 1.21, 26.1.2.5 for 26.1.2.
fn matching_neoforge(versions: &[String], minecraft: &str) -> Vec<String> {
    let old_style = minecraft.strip_prefix("1.");
    let mut parts: Vec<&str> = old_style.unwrap_or(minecraft).split('.').collect();
    let wanted = if old_style.is_some() { 2 } else { 3 };
    parts.resize(wanted, "0");
    let mut prefix = parts.join(".") + ".";
    // Those for April Fools versions start with "0.", such as 0.25w14craftmine.5-beta.
    let number = |part: &str| part.parse::<u32>().is_ok();
    if !minecraft.contains('-') && !minecraft.split('.').all(number) {
        prefix = format!("0.{minecraft}.");
    }
    // The server lists them oldest first.
    let matching = versions.iter().rev().filter(|v| v.starts_with(&prefix));
    matching.cloned().collect()
}

/// The newest full release, or the newest beta while there is none.
fn recommended_neoforge(versions: &[String]) -> Option<String> {
    let full = versions.iter().find(|v| !v.contains('-'));
    full.or(versions.first()).cloned()
}

/// SHA-1 and SHA-512 of a file on disk.
pub fn hash_file(path: &Path) -> std::io::Result<(String, String)> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let (mut one, mut five) = (Sha1::new(), Sha512::new());
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            return Ok((hex::encode(one.finalize()), hex::encode(five.finalize())));
        }
        one.update(&buffer[..n]);
        five.update(&buffer[..n]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_neoforge_to_minecraft() {
        let all: Vec<String> = [
            "21.0.10-beta",
            "21.0.167",
            "21.1.76",
            "21.1.77",
            "21.10.3-beta",
            "21.10.64",
            "26.1.0.19-beta",
            "26.1.2.5-beta",
        ]
        .map(String::from)
        .to_vec();
        let pick = |mc| recommended_neoforge(&matching_neoforge(&all, mc));
        assert_eq!(pick("1.21").as_deref(), Some("21.0.167"));
        assert_eq!(pick("1.21.1").as_deref(), Some("21.1.77"));
        assert_eq!(pick("1.21.10").as_deref(), Some("21.10.64"));
        assert_eq!(pick("26.1").as_deref(), Some("26.1.0.19-beta"));
        assert_eq!(pick("26.1.2").as_deref(), Some("26.1.2.5-beta"));
        assert_eq!(pick("1.12.2"), None);
        let joke = ["0.25w14craftmine.3-beta", "0.25w14craftmine.5-beta"].map(String::from);
        assert_eq!(
            matching_neoforge(&joke, "25w14craftmine"),
            ["0.25w14craftmine.5-beta", "0.25w14craftmine.3-beta"]
        );
    }

    /// The disk may still be busy with something else when the player cancels, and
    /// then a folder that is made later would stay in the packs folder.
    #[test]
    fn a_stopped_download_makes_no_folder_afterwards() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .max_blocking_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let dir = tempfile::TempDir::new().unwrap();
        let work = dir.path().join("work");
        let file: PackFile = serde_json::from_value(serde_json::json!({
            "path": "mods/a.jar",
            "url": "https://cdn.modrinth.com/a.jar",
            "sha1": "",
            "sha512": "",
            "automatic": false,
            "size": 1,
            "title": "A",
        }))
        .unwrap();
        runtime.block_on(async {
            let api = Api::new(Endpoints::default()).unwrap();
            let (free, busy) = std::sync::mpsc::channel::<()>();
            tokio::task::spawn_blocking(move || busy.recv());
            let to = work.join("mods/a.jar");
            let download = api.download(&file, &to);
            assert!(
                tokio::time::timeout(Duration::from_millis(20), download)
                    .await
                    .is_err()
            );
            let _ = std::fs::remove_dir_all(&work);
            free.send(()).unwrap();
            // Runs after everything that was still waiting for the disk.
            tokio::task::spawn_blocking(|| ()).await.unwrap();
        });
        assert!(!work.exists());
    }

    #[test]
    fn only_downloads_from_known_hosts() {
        let api = Api::new(Endpoints::default()).unwrap();
        assert!(api.may_download("https://cdn.modrinth.com/data/x/y.jar"));
        for bad in [
            "http://cdn.modrinth.com/x",
            "https://evil.example/x",
            "https://cdn.modrinth.com.evil.example/x",
            "https://cdn.modrinth.com@evil.example/x",
            "file:///etc/passwd",
            "nonsense",
        ] {
            assert!(!api.may_download(bad), "{bad}");
        }
    }
}
