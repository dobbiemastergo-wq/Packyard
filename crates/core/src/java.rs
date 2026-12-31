//! Finds the copies of Java on this PC, and knows which one Minecraft needs.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
};

use futures_util::{StreamExt, TryStreamExt, stream};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::{Api, Error, Result, minecraft::release_of, paths::safe_relative};

/// Most of its files are small.
const PARALLEL_DOWNLOADS: usize = 12;

/// Where installers of Java put it, inside Program Files.
const MAKERS: [&str; 6] = [
    "Java",
    "Eclipse Adoptium",
    "Microsoft",
    "Zulu",
    "BellSoft",
    "Amazon Corretto",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Java {
    /// The program that starts games.
    pub path: PathBuf,
    /// Such as `21.0.7`.
    pub version: String,
    /// Such as 21.
    pub major: u32,
}

impl Java {
    pub fn at(program: &Path) -> Self {
        let version = version(program);
        // Java 8 calls itself 1.8.
        let major = match version[..] {
            [1, second, ..] => second,
            [first, ..] => first,
            [] => 0,
        };
        let version: Vec<String> = version.iter().map(u32::to_string).collect();
        Self {
            path: without_console(program),
            version: version.join("."),
            major,
        }
    }
}

/// Every `java` program in these folders.
pub(crate) fn programs(roots: &[PathBuf]) -> impl Iterator<Item = PathBuf> {
    let program = Path::new("bin").join(if cfg!(windows) { "java.exe" } else { "java" });
    roots
        .iter()
        .flat_map(|root| WalkDir::new(root).max_depth(6))
        .filter_map(|entry| Some(entry.ok()?.into_path()))
        .filter(move |path| path.ends_with(&program))
}

pub(crate) fn list(roots: &[PathBuf]) -> Vec<Java> {
    let mut roots = roots.to_vec();
    if let Some(folder) = std::env::var_os("ProgramFiles") {
        roots.extend(MAKERS.map(|maker| Path::new(&folder).join(maker)));
    }
    let mut all: Vec<(Vec<u32>, Java)> = programs(&roots)
        .map(|path| (version(&path), Java::at(&path)))
        .filter(|(version, _)| !version.is_empty())
        .collect();
    all.sort_by(|(a, x), (b, y)| b.cmp(a).then_with(|| x.path.cmp(&y.path)));
    all.dedup_by(|(_, a), (_, b)| a.path == b.path);
    all.into_iter().map(|(_, java)| java).collect()
}

/// Every Java folder has a `release` file with a line like `JAVA_VERSION="21.0.7"`.
pub(crate) fn version(program: &Path) -> Vec<u32> {
    let home = program.parent().and_then(Path::parent);
    let text = home.and_then(|h| fs::read_to_string(h.join("release")).ok());
    let text = text.unwrap_or_default();
    let version = text.lines().find_map(|l| l.strip_prefix("JAVA_VERSION="));
    version
        .unwrap_or_default()
        .trim_matches('"')
        .split(['.', '_'])
        .map_while(|n| n.parse().ok())
        .collect()
}

/// `java.exe` opens a console window next to the game, and `javaw.exe` doesn't.
fn without_console(program: &Path) -> PathBuf {
    let quiet = program.with_file_name("javaw.exe");
    if quiet.is_file() {
        quiet
    } else {
        program.to_owned()
    }
}

/// The oldest Java that can run this Minecraft, or 0 if that isn't known.
pub(crate) fn needed(minecraft: &str) -> u32 {
    let minecraft = release_of(minecraft).unwrap_or(minecraft);
    let mut parts = minecraft.split('.').map_while(|n| n.parse::<u32>().ok());
    let mut next = || parts.next();
    match (next(), next().unwrap_or(0), next().unwrap_or(0)) {
        (None, ..) => 0,
        (Some(1), 0..=16, _) => 8,
        (Some(1), 17, _) => 16,
        (Some(1), 18 | 19, _) | (Some(1), 20, 0..=4) => 17,
        (Some(1), ..) => 21,
        // Since 2026, versions start with the year.
        _ => 25,
    }
}

/// What Mojang calls the Java that this Minecraft plays with.
pub(crate) fn mojangs_name(minecraft: &str) -> Option<&'static str> {
    Some(match needed(minecraft) {
        8 => "jre-legacy",
        16 => "java-runtime-alpha",
        17 => "java-runtime-gamma",
        21 => "java-runtime-delta",
        25 => "java-runtime-epsilon",
        _ => return None,
    })
}

pub(crate) fn missing(minecraft: &str) -> Error {
    Error::msg(format!(
        "Packyard couldn't find Java for Minecraft {minecraft}. Play it once without mods \
         in the Minecraft Launcher, close it, then try again."
    ))
}

/// The program of the Java in this folder, if all of it is there.
pub(crate) fn whole(home: &Path) -> Option<PathBuf> {
    let program = if cfg!(windows) { "java.exe" } else { "java" };
    let program = home.join("bin").join(program);
    // By far its largest file, which has another name since Java 9.
    let main = ["lib/modules", "lib/rt.jar"].map(|name| home.join(name));
    let whole = program.is_file() && main.iter().any(|file| file.is_file());
    whole.then(|| without_console(&program))
}

#[derive(Deserialize)]
struct Offered {
    manifest: Part,
}

#[derive(Deserialize)]
struct Part {
    url: String,
    sha1: String,
}

#[derive(Deserialize)]
struct Contents {
    files: BTreeMap<String, Entry>,
}

/// A folder or a link has no downloads. Java for Windows has no links.
#[derive(Deserialize)]
struct Entry {
    downloads: Option<Downloads>,
}

#[derive(Deserialize)]
struct Downloads {
    raw: Part,
}

impl Api {
    /// Gets the Java that the official launcher would get for this Minecraft, and
    /// returns its program. It is around 100 MB.
    pub(crate) async fn download_java(&self, minecraft: &str, to: &Path) -> Result<PathBuf> {
        let name = mojangs_name(minecraft).ok_or_else(|| missing(minecraft))?;
        self.download_java_named(name, minecraft, to).await
    }

    /// The same, for one with this name.
    pub(crate) async fn download_java_named(
        &self,
        name: &str,
        minecraft: &str,
        to: &Path,
    ) -> Result<PathBuf> {
        let missing = || missing(minecraft);
        let mut all: HashMap<String, HashMap<String, Vec<Offered>>> =
            self.get(self.endpoints.java.clone(), &[]).await?;
        let offered = all
            .remove("windows-x64")
            .and_then(|mut all| all.remove(name));
        let offered = offered.and_then(|all| all.into_iter().next());
        let Part { url, sha1 } = offered.ok_or_else(missing)?.manifest;

        let list = to.join("packyard-files.json");
        self.checked_part(&url, &sha1, &list).await?;
        let contents: Contents = serde_json::from_slice(&fs::read(&list)?)?;
        let mut jobs = Vec::new();
        for (path, entry) in contents.files {
            if let Some(Downloads { raw }) = entry.downloads {
                let file = to.join(safe_relative(&path)?);
                jobs.push(async move { self.checked_part(&raw.url, &raw.sha1, &file).await });
            }
        }
        stream::iter(jobs)
            .buffer_unordered(PARALLEL_DOWNLOADS)
            .try_collect::<()>()
            .await?;
        programs(&[to.to_owned()]).next().ok_or_else(missing)
    }
}

/// Where the official launcher keeps its Java programs in this folder: every one
/// that is there, and the one it is going to download for this Minecraft.
pub(crate) fn launchers_own(runtime: &Path, minecraft: Option<&str>) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = programs(&[runtime.to_owned()])
        .map(|program| program.with_file_name("javaw.exe"))
        .collect();
    let Some(name) = minecraft.and_then(mojangs_name) else {
        return all;
    };
    let next = runtime.join(name).join("windows-x64").join(name);
    let next = next.join("bin").join("javaw.exe");
    if !all.contains(&next) {
        all.push(next);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_which_java_minecraft_needs() {
        for (minecraft, java) in [
            ("1.12.2", 8),
            ("1.17.1", 16),
            ("1.18", 17),
            ("1.20.4", 17),
            ("1.20.5", 21),
            ("1.21.1", 21),
            ("26.1", 25),
            ("26.4-snapshot-3", 25),
            ("25w14a", 21),
            ("1.20.5-rc1", 21),
            ("23w31a", 17),
            ("odd", 0),
        ] {
            assert_eq!(needed(minecraft), java, "{minecraft}");
        }
    }

    #[test]
    fn knows_where_the_launcher_puts_java() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name).join("windows-x64").join(name);
        let bin = at("java-runtime-delta").join("bin");
        fs::create_dir_all(&bin).unwrap();
        let program = if cfg!(windows) { "java.exe" } else { "java" };
        fs::write(bin.join(program), "").unwrap();
        let delta = bin.join("javaw.exe");
        let epsilon = at("java-runtime-epsilon").join("bin").join("javaw.exe");
        let own = |minecraft| launchers_own(dir.path(), minecraft);
        let both = [delta, epsilon];
        assert_eq!(own(None), both[..1]);
        assert_eq!(own(Some("1.21.1")), both[..1]);
        assert_eq!(own(Some("26.4")), both);
    }

    #[test]
    fn lists_every_java_with_the_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let program = if cfg!(windows) { "java.exe" } else { "java" };
        for (name, version) in [("old", "1.8.0_51"), ("new", "21.0.7"), ("odd", "?")] {
            let home = dir.path().join(name);
            fs::create_dir_all(home.join("bin")).unwrap();
            fs::write(home.join("bin").join(program), "").unwrap();
            fs::write(
                home.join("release"),
                format!("JAVA_VERSION=\"{version}\"\n"),
            )
            .unwrap();
        }
        let root = dir.path().to_owned();
        let found = list(&[root.clone(), root.clone()]);
        let mine: Vec<_> = found.iter().filter(|j| j.path.starts_with(&root)).collect();
        let versions: Vec<_> = mine.iter().map(|j| (&*j.version, j.major)).collect();
        assert_eq!(versions, [("21.0.7", 21), ("1.8.0.51", 8)]);
    }
}
