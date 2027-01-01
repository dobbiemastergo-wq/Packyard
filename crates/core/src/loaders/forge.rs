//! Installs Forge the way its own installer does. The installer can't be asked
//! to do it: before 2024 it only installed for players through its window, and
//! it adds an entry of its own to the launcher's list.
//!
//! The format is described in <https://github.com/MinecraftForge/Installer>.

use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

use futures_util::{StreamExt, TryStreamExt, stream};
use serde::Deserialize;
use serde_json::{Value, json};
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};
use zip::ZipArchive;

use crate::{
    Api, Error, Loader, Pack, Result,
    api::hash_file,
    halt::WorkFolder,
    handoff::{make_folder, maven_path},
    paths::{safe_file_name, safe_relative},
};

const PARALLEL_DOWNLOADS: usize = 16;
/// Says that an install got to the end, and for which version.
const MARKER: &str = "modwright-installed";

type Zip = ZipArchive<File>;

impl Api {
    /// The build Forge recommends, or the newest if it doesn't recommend one.
    pub(crate) async fn forge_version(&self, minecraft: &str) -> Result<Option<String>> {
        #[derive(Deserialize)]
        struct Promotions {
            promos: HashMap<String, String>,
        }
        let url = format!("{}/promotions_slim.json", self.endpoints.forge);
        let mut promos = self.get::<Promotions>(url, &[]).await?.promos;
        Ok(["recommended", "latest"]
            .iter()
            .find_map(|kind| promos.remove(&format!("{minecraft}-{kind}"))))
    }

    /// Every build for a Minecraft version, newest first, as packs name them.
    pub(crate) async fn forge_versions(&self, minecraft: &str) -> Result<Vec<String>> {
        let url = format!("{}/maven-metadata.json", self.endpoints.forge);
        let mut all: HashMap<String, Vec<String>> = self.get(url, &[]).await?;
        // Some old ones end with the Minecraft version once more.
        let again = format!("-{minecraft}");
        let mut builds: Vec<String> = all
            .remove(minecraft)
            .unwrap_or_default()
            .iter()
            .map(|full| {
                let build = build_number(minecraft, full);
                build.strip_suffix(&again).unwrap_or(build).to_owned()
            })
            .collect();
        builds.sort_by_cached_key(|build| {
            let numbers = build.split(|c: char| !c.is_ascii_digit());
            let numbers: Vec<u32> = numbers.filter_map(|n| n.parse().ok()).collect();
            std::cmp::Reverse(numbers)
        });
        builds.dedup();
        Ok(builds)
    }

    /// Packs only name the build, such as 47.4.0. Downloads are named after the
    /// Minecraft version too, and for some old versions have it at both ends.
    pub(crate) async fn forge_full_version(&self, minecraft: &str, build: &str) -> Result<String> {
        let url = format!("{}/maven-metadata.json", self.endpoints.forge);
        let mut all: HashMap<String, Vec<String>> = self.get(url, &[]).await?;
        let exact = format!("{minecraft}-{}", build_number(minecraft, build));
        let longer = format!("{exact}-");
        all.remove(minecraft)
            .unwrap_or_default()
            .into_iter()
            .find(|v| *v == exact || v.starts_with(&longer))
            .ok_or_else(|| {
                Error::msg(format!(
                    "Forge {build} for Minecraft {minecraft} doesn't exist"
                ))
            })
    }

    /// Downloads Forge's installer and checks it against the published hash.
    pub(crate) async fn forge_installer(
        &self,
        loader: Loader,
        version: &str,
        to: &Path,
    ) -> Result<()> {
        let folder = match loader {
            Loader::NeoForge => format!("{}/net/neoforged", self.endpoints.neoforge_files),
            _ => format!("{}/net/minecraftforge", self.endpoints.forge_files),
        };
        let url = format!("{folder}/forge/{version}/forge-{version}-installer.jar");
        self.checked_jar(&url, &format!("Forge {version}"), to)
            .await
    }

    /// Downloads an installer and checks it against the hash published next to it.
    pub(crate) async fn checked_jar(&self, url: &str, name: &str, to: &Path) -> Result<()> {
        // Older builds don't have the stronger hashes.
        let mut published = None;
        for kind in ["sha512", "sha256", "sha1"] {
            match self.send(self.http.get(format!("{url}.{kind}"))).await {
                Ok(response) => {
                    published = Some((kind, response.text().await?));
                    break;
                }
                Err(error) if error.is_not_found() => {}
                Err(error) => return Err(error),
            }
        }
        let (kind, expected) =
            published.ok_or_else(|| Error::msg(format!("{name} has no installer to download")))?;
        let jar = self.fetch(self.http.get(url)).await?;
        let actual = match kind {
            "sha512" => hex::encode(Sha512::digest(&jar)),
            "sha256" => hex::encode(Sha256::digest(&jar)),
            _ => hex::encode(Sha1::digest(&jar)),
        };
        if !actual.eq_ignore_ascii_case(expected.trim()) {
            return Err(Error::msg(format!(
                "The download of {name} was damaged. Try again."
            )));
        }
        Ok(tokio::fs::write(to, jar).await?)
    }

    /// Gets a file with a known hash, unless it is already there and undamaged.
    pub(crate) async fn checked_part(&self, url: &str, sha1: &str, to: &Path) -> Result<()> {
        if has_sha1(to, sha1) {
            return Ok(());
        }
        // Old lists still use unsafe addresses.
        let url = if self.endpoints.allow_http {
            url.to_owned()
        } else {
            url.replacen("http://", "https://", 1)
        };
        let body = self.fetch(self.files.get(url)).await?;
        if !hex::encode(Sha1::digest(&body)).eq_ignore_ascii_case(sha1) {
            return Err(Error::msg("A file was damaged on the way. Try again."));
        }
        write_whole(to, &body)
    }

    /// The hash that is published next to a file.
    pub(crate) async fn published_sha1(&self, url: &str) -> Result<String> {
        let text = self.fetch(self.http.get(format!("{url}.sha1"))).await?;
        let text = String::from_utf8_lossy(&text);
        Ok(text
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_owned())
    }

    /// Gets Mojang's file about one Minecraft version, exactly as it is.
    pub(crate) async fn minecraft_recipe(&self, minecraft: &str, to: &Path) -> Result<()> {
        let entry = self.minecraft_entry(minecraft).await?;
        self.checked_part(&entry.url, &entry.sha1, to).await
    }

    /// Mojang's file about one Minecraft version.
    pub(crate) async fn minecraft_details(&self, minecraft: &str) -> Result<Value> {
        let entry = self.minecraft_entry(minecraft).await?;
        self.get(entry.url, &[]).await
    }

    async fn minecraft_entry(&self, minecraft: &str) -> Result<ManifestEntry> {
        #[derive(Deserialize)]
        struct Manifest {
            versions: Vec<ManifestEntry>,
        }
        let manifest: Manifest = self.get(self.endpoints.minecraft.clone(), &[]).await?;
        let mut versions = manifest.versions.into_iter();
        let entry = versions.find(|v| v.id == minecraft);
        entry.ok_or_else(|| Error::msg(format!("Minecraft {minecraft} doesn't exist")))
    }

    /// Puts the unmodified game where the official launcher keeps it too.
    pub(crate) async fn minecraft_jar(&self, minecraft: &str, to: &Path) -> Result<()> {
        let details = self.minecraft_details(minecraft).await?;
        let client: Download = serde_json::from_value(details["downloads"]["client"].clone())?;
        self.checked_part(&client.url, &client.sha1, to).await
    }
}

#[derive(Deserialize)]
struct ManifestEntry {
    id: String,
    url: String,
    #[serde(default)]
    sha1: String,
}

#[derive(Deserialize)]
struct Profile {
    #[serde(default)]
    spec: u32,
    minecraft: String,
    /// Where the version file is inside the installer.
    json: String,
    #[serde(default)]
    data: BTreeMap<String, Sided>,
    #[serde(default)]
    processors: Vec<Processor>,
    /// Only what the processors need. The launcher downloads what the game needs.
    #[serde(default)]
    libraries: Vec<Library>,
}

#[derive(Deserialize)]
struct Sided {
    client: String,
}

/// A program that makes one of the files Forge needs out of the game.
#[derive(Deserialize)]
struct Processor {
    sides: Option<Vec<String>>,
    jar: String,
    #[serde(default)]
    classpath: Vec<String>,
    #[serde(default)]
    args: Vec<String>,
    /// Files it makes, and their SHA-1.
    #[serde(default)]
    outputs: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct Library {
    name: String,
    downloads: Option<Downloads>,
}

#[derive(Deserialize)]
struct Downloads {
    artifact: Option<Download>,
}

#[derive(Deserialize)]
struct Download {
    #[serde(default)]
    url: String,
    #[serde(default)]
    sha1: String,
}

/// Up to Minecraft 1.12.2, installers only held a version file and one library.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldProfile {
    install: OldInstall,
    version_info: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldInstall {
    /// The library's name.
    path: String,
    /// Where it is inside the installer.
    file_path: String,
    minecraft: String,
}

/// Some packs write the version as `1.20.1-47.4.0` instead of `47.4.0`.
pub fn build_number<'a>(minecraft: &str, version: &'a str) -> &'a str {
    let rest = version.strip_prefix(minecraft);
    rest.and_then(|r| r.strip_prefix('-')).unwrap_or(version)
}

/// Installs the pack's Forge, or the first NeoForge, into `.minecraft` and returns the name the launcher
/// knows it by.
pub async fn install(
    api: &Api,
    pack: &Pack,
    folder: &Path,
    // Without one, it gets a Java for as long as it takes.
    java: Option<PathBuf>,
) -> Result<String> {
    let build = safe_file_name(&pack.loader_version)?;
    if let Some(id) = find(folder, pack)? {
        return Ok(id);
    }
    let full = match pack.loader {
        Loader::NeoForge => format!(
            "{}-{}",
            pack.minecraft,
            build_number(&pack.minecraft, build)
        ),
        _ => api.forge_full_version(&pack.minecraft, build).await?,
    };
    let work = WorkFolder::in_temp()?;
    let temp = work.path.as_path();
    async {
        let jar = temp.join("forge-installer.jar");
        api.forge_installer(pack.loader, safe_file_name(&full)?, &jar)
            .await?;
        let installer = Installer {
            api,
            pack,
            folder,
            temp,
            java,
        };
        installer.run(&jar).await
    }
    .await
}

fn marker_text(pack: &Pack) -> String {
    let loader = pack.loader.mrpack_key().unwrap_or_default();
    format!("{loader} {} {}", pack.minecraft, pack.loader_version)
}

/// The launcher's name for a Forge that was installed before. It can't be
/// worked out from the version, because Forge changed how it names them.
pub fn find(folder: &Path, pack: &Pack) -> Result<Option<String>> {
    let marker = marker_text(pack);
    let Ok(versions) = fs::read_dir(folder.join("versions")) else {
        return Ok(None);
    };
    for version in versions {
        let version = version?;
        let id = version.file_name().to_string_lossy().into_owned();
        let ours = fs::read_to_string(version.path().join(MARKER)).is_ok_and(|t| t == marker);
        if ours && version.path().join(format!("{id}.json")).is_file() {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

struct Installer<'a> {
    api: &'a Api,
    pack: &'a Pack,
    folder: &'a Path,
    temp: &'a Path,
    java: Option<PathBuf>,
}

impl Installer<'_> {
    async fn run(&self, jar: &Path) -> Result<String> {
        let mut zip = ZipArchive::new(File::open(jar)?)?;
        let profile: Value = serde_json::from_slice(&read(&mut zip, "install_profile.json")?)?;
        let version = if profile.get("versionInfo").is_some() {
            self.old(&mut zip, serde_json::from_value(profile)?)?
        } else {
            self.modern(&mut zip, jar, serde_json::from_value(profile)?)
                .await?
        };

        let id = version["id"].as_str().unwrap_or_default();
        let id = safe_file_name(id)?.to_owned();
        let target = self.folder.join("versions").join(&id);
        make_folder(&target)?;
        let text = serde_json::to_vec_pretty(&version)?;
        write_whole(&target.join(format!("{id}.json")), &text)?;
        fs::write(target.join(MARKER), marker_text(self.pack))?;
        Ok(id)
    }

    fn old(&self, zip: &mut Zip, profile: OldProfile) -> Result<Value> {
        self.check_minecraft(&profile.install.minecraft)?;
        let library = self.library(&profile.install.path)?;
        write_whole(&library, &read(zip, &profile.install.file_path)?)?;

        let mut version = profile.version_info;
        if version.get("inheritsFrom").is_none() {
            version["inheritsFrom"] = json!(profile.install.minecraft);
        }
        // Forge's downloads have moved since these were made.
        for library in version["libraries"].as_array_mut().into_iter().flatten() {
            let url = library["url"].as_str().unwrap_or_default();
            if url.contains("files.minecraftforge.net") {
                library["url"] = json!(format!("{}/", self.api.endpoints.forge_files));
            }
        }
        Ok(version)
    }

    async fn modern(&self, zip: &mut Zip, jar: &Path, profile: Profile) -> Result<Value> {
        if profile.spec > 1 {
            return Err(Error::msg(
                "This version of Forge is newer than Packyard understands",
            ));
        }
        self.check_minecraft(&profile.minecraft)?;
        let version = serde_json::from_slice(&read(zip, &profile.json)?)?;
        self.unpack_libraries(zip)?;

        let mut processors = profile.processors;
        processors.retain(|p| {
            let sides = p.sides.as_ref();
            sides.is_none_or(|sides| sides.iter().any(|s| s == "client"))
        });
        if processors.is_empty() {
            return Ok(version);
        }
        let java = match &self.java {
            Some(java) => java.clone(),
            None => {
                let to = self.temp.join("java");
                self.api.download_java(&profile.minecraft, &to).await?
            }
        };
        let game = self.folder.join("versions").join(&profile.minecraft);
        let game = game.join(format!("{}.jar", profile.minecraft));
        self.api.minecraft_jar(&profile.minecraft, &game).await?;
        self.download_libraries(&profile.libraries).await?;

        let mut data = HashMap::from([
            ("SIDE".to_owned(), "client".to_owned()),
            ("MINECRAFT_JAR".to_owned(), text(&game)),
            ("MINECRAFT_VERSION".to_owned(), profile.minecraft.clone()),
            ("ROOT".to_owned(), text(self.folder)),
            ("INSTALLER".to_owned(), text(jar)),
            (
                "LIBRARY_DIR".to_owned(),
                text(&self.folder.join("libraries")),
            ),
        ]);
        for (key, value) in profile.data {
            let value = self.data(zip, &value.client)?;
            data.insert(key, value);
        }
        for processor in &processors {
            self.process(&java, processor, &data).await?;
        }
        Ok(version)
    }

    fn check_minecraft(&self, minecraft: &str) -> Result<()> {
        if minecraft == self.pack.minecraft {
            return Ok(());
        }
        Err(Error::msg(format!(
            "This Forge is for Minecraft {minecraft}, not {}",
            self.pack.minecraft
        )))
    }

    /// The installer brings along the libraries that can't be downloaded.
    fn unpack_libraries(&self, zip: &mut Zip) -> Result<()> {
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            let name = entry.name()?.into_owned();
            let Some(inner) = name.strip_prefix("maven/") else {
                continue;
            };
            if inner.is_empty() || inner.ends_with('/') {
                continue;
            }
            let mut body = Vec::new();
            entry.read_to_end(&mut body)?;
            let target = self.folder.join("libraries").join(safe_relative(inner)?);
            write_whole(&target, &body)?;
        }
        Ok(())
    }

    async fn download_libraries(&self, libraries: &[Library]) -> Result<()> {
        let mut jobs = Vec::new();
        for library in libraries {
            let to = self.library(&library.name)?;
            let download = library.downloads.as_ref().and_then(|d| d.artifact.as_ref());
            // Without an address it is one the installer brings or makes.
            if let Some(file) = download.filter(|d| !d.url.is_empty()) {
                jobs.push(async move { self.api.checked_part(&file.url, &file.sha1, &to).await });
            }
        }
        stream::iter(jobs)
            .buffer_unordered(PARALLEL_DOWNLOADS)
            .try_collect()
            .await
    }

    fn library(&self, name: &str) -> Result<PathBuf> {
        let path = safe_relative(&maven_path(name)?)?;
        Ok(self.folder.join("libraries").join(path))
    }

    /// A value from the profile: `[library]`, `'text'` or a file in the installer.
    fn data(&self, zip: &mut Zip, value: &str) -> Result<String> {
        if let Some(library) = between(value, '[', ']') {
            return Ok(text(&self.library(library)?));
        }
        if let Some(plain) = between(value, '\'', '\'') {
            return Ok(plain.to_owned());
        }
        let inside = value.trim_start_matches('/');
        let target = self.temp.join("data").join(safe_relative(inside)?);
        write_whole(&target, &read(zip, inside)?)?;
        Ok(text(&target))
    }

    fn argument(&self, raw: &str, data: &HashMap<String, String>) -> Result<String> {
        match between(raw, '[', ']') {
            Some(library) => Ok(text(&self.library(library)?)),
            None => fill_in(raw, data),
        }
    }

    async fn process(
        &self,
        java: &Path,
        processor: &Processor,
        data: &HashMap<String, String>,
    ) -> Result<()> {
        let mut outputs = Vec::new();
        for (file, sha1) in &processor.outputs {
            let file = PathBuf::from(self.argument(file, data)?);
            outputs.push((file, self.argument(sha1, data)?));
        }
        let finished = || outputs.iter().all(|(file, sha1)| has_sha1(file, sha1));
        if !outputs.is_empty() && finished() {
            return Ok(());
        }

        let jar = self.library(&processor.jar)?;
        let mut classpath = vec![jar.clone()];
        for library in &processor.classpath {
            classpath.push(self.library(library)?);
        }
        let classpath = std::env::join_paths(classpath)
            .map_err(|_| Error::msg("Forge can't be installed in a folder with this name"))?;
        let mut command = tokio::process::Command::new(java);
        command
            .arg("-cp")
            .arg(classpath)
            .arg(main_class(&jar)?)
            .current_dir(self.temp)
            .kill_on_drop(true);
        for argument in &processor.args {
            command.arg(self.argument(argument, data)?);
        }
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let output = command.output().await?;
        if output.status.success() && finished() {
            return Ok(());
        }
        let said = [output.stderr, output.stdout].map(|o| String::from_utf8_lossy(&o).into_owned());
        // Java puts the reason on the first line of an error, above where it happened.
        let mut lines = said.iter().flat_map(|text| text.lines());
        let reason = lines.find(|l| l.contains("Exception") || l.contains("Error"));
        Err(Error::msg(format!(
            "Forge couldn't be installed: {}",
            reason.unwrap_or("one of its tools gave no reason").trim()
        )))
    }
}

fn read(zip: &mut Zip, name: &str) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    let mut entry = zip.by_name(name.trim_start_matches('/'))?;
    entry.read_to_end(&mut body)?;
    Ok(body)
}

/// Writes to a second file first, so a crash can't leave half a file.
fn write_whole(to: &Path, body: &[u8]) -> Result<()> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut temp = to.as_os_str().to_owned();
    temp.push(".packyard-tmp");
    fs::write(&temp, body)?;
    Ok(fs::rename(&temp, to)?)
}

pub(crate) fn has_sha1(file: &Path, sha1: &str) -> bool {
    hash_file(file).is_ok_and(|(actual, _)| actual.eq_ignore_ascii_case(sha1))
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn between(value: &str, start: char, end: char) -> Option<&str> {
    value.strip_prefix(start)?.strip_suffix(end)
}

/// Replaces `{KEY}` by its value. `'text'` is taken as it is, and `\` stands in
/// front of a character without a special meaning.
fn fill_in(raw: &str, data: &HashMap<String, String>) -> Result<String> {
    let odd = || Error::msg(format!("Forge's instructions can't be followed: {raw}"));
    let mut filled = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        let end = match c {
            '\\' => {
                filled.push(chars.next().ok_or_else(odd)?);
                continue;
            }
            '{' => '}',
            '\'' => '\'',
            _ => {
                filled.push(c);
                continue;
            }
        };
        let mut inner = String::new();
        loop {
            match chars.next().ok_or_else(odd)? {
                '\\' => inner.push(chars.next().ok_or_else(odd)?),
                c if c == end => break,
                c => inner.push(c),
            }
        }
        if c == '{' {
            inner = data.get(&inner).ok_or_else(odd)?.clone();
        }
        filled.push_str(&inner);
    }
    Ok(filled)
}

/// The program inside a jar file, as named in its manifest.
fn main_class(jar: &Path) -> Result<String> {
    let mut zip = ZipArchive::new(File::open(jar)?)?;
    let manifest = io::read_to_string(zip.by_name("META-INF/MANIFEST.MF")?)?;
    // Long lines go on after a line break and a space.
    let manifest = manifest.replace("\r\n", "\n").replace("\n ", "");
    let mut lines = manifest.lines();
    let class = lines.find_map(|l| l.strip_prefix("Main-Class:"));
    let class = class.ok_or_else(|| Error::msg("One of Forge's tools can't be started"))?;
    Ok(class.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_in_arguments() {
        let data = HashMap::from([("SIDE".to_owned(), "client".to_owned())]);
        let fill = |raw| fill_in(raw, &data).ok();
        assert_eq!(fill("--task").as_deref(), Some("--task"));
        assert_eq!(fill("{SIDE}").as_deref(), Some("client"));
        assert_eq!(fill("a/{SIDE}.txt").as_deref(), Some("a/client.txt"));
        assert_eq!(fill(r"'{SIDE}'\{").as_deref(), Some("{SIDE}{"));
        for odd in ["{SIDE", "{OTHER}", "'open", r"end\"] {
            assert_eq!(fill(odd), None, "{odd}");
        }
    }

    #[test]
    fn reads_the_build_from_both_ways_of_writing_it() {
        assert_eq!(build_number("1.20.1", "47.4.0"), "47.4.0");
        assert_eq!(build_number("1.20.1", "1.20.1-47.4.0"), "47.4.0");
    }
}
