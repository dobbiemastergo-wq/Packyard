//! Starting Minecraft without the official launcher, for a player who signed in
//! here. It uses the same folder with the same files, so nothing is downloaded twice.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use futures_util::{StreamExt, TryStreamExt, stream};
use serde::Deserialize;
use tokio::io::AsyncReadExt;
use zip::ZipArchive;

use super::{
    Launcher,
    hidden::Hidden,
    recipe::{self, Part, Recipe, Remote, SIZED},
    versions::make_folder,
};
use crate::{
    Api, Destination, Error, LaunchOptions, Pack, Result, Session, game, graphics,
    halt::WorkFolder,
    java, join,
    paths::{safe_file_name, safe_relative},
};

const PARALLEL_DOWNLOADS: usize = 32;
/// A Java that can't start the game says so sooner than this.
const EARLY: Duration = Duration::from_secs(3);
/// How much is kept of what it says.
const MOST_SAID: usize = 8 * 1024;
/// A version can build on another one, which only goes a few steps.
const MOST_STEPS: usize = 5;

pub type Report<'a> = &'a (dyn Fn(usize, usize) + Send + Sync);

/// Something to download, and where it goes.
struct Job {
    to: PathBuf,
    url: String,
    sha1: String,
}

#[derive(Deserialize)]
struct Assets {
    objects: HashMap<String, Asset>,
    /// Old versions want the files under their own names.
    #[serde(default)]
    r#virtual: bool,
    /// Even older ones want them in the game folder.
    #[serde(default)]
    map_to_resources: bool,
}

#[derive(Deserialize)]
struct Asset {
    hash: String,
    size: u64,
}

/// What it takes to start the game.
struct Ready {
    java: PathBuf,
    arguments: Vec<String>,
}

impl Launcher {
    /// Gets everything that the pack needs and starts it, straight to a server or a
    /// world if there is one. The game goes on when Packyard closes.
    #[expect(clippy::too_many_arguments)]
    pub async fn start(
        &self,
        api: &Api,
        pack: &Pack,
        game: &Path,
        options: &LaunchOptions,
        player: &Session,
        to: Option<&Destination>,
        report: Report<'_>,
    ) -> Result<()> {
        options.check()?;
        let already = || Error::msg(format!("{} is running already", pack.name));
        if game::process_of(&pack.id).is_some() {
            return Err(already());
        }
        let ready = self
            .prepare(api, pack, game, options, player, to, report)
            .await?;
        // That can have taken minutes.
        if game::process_of(&pack.id).is_some() {
            return Err(already());
        }
        if options.fast_card && graphics::cards().len() > 1 {
            // The game also works on the slow card.
            let _ = graphics::use_fast(std::slice::from_ref(&ready.java), false);
        }
        run(&ready, game).await
    }

    /// Gets everything and starts the game where nobody sees it, as a test. It is
    /// ended when the returned value is dropped.
    pub(crate) async fn start_unseen(
        &self,
        api: &Api,
        pack: &Pack,
        game: &Path,
        options: &LaunchOptions,
        report: Report<'_>,
    ) -> Result<Hidden> {
        options.check()?;
        // Nothing is played with it, so nobody has to be signed in.
        let player = Session::stand_in("Packyard", "0");
        let ready = self
            .prepare(api, pack, game, options, &player, None, report)
            .await?;
        Hidden::start(&ready.java, &ready.arguments, game)
    }

    #[expect(clippy::too_many_arguments)]
    async fn prepare(
        &self,
        api: &Api,
        pack: &Pack,
        game: &Path,
        options: &LaunchOptions,
        player: &Session,
        to: Option<&Destination>,
        report: Report<'_>,
    ) -> Result<Ready> {
        // Whoever never used the official launcher doesn't have it yet.
        fs::create_dir_all(&self.folder)?;
        let id = self.install_version(api, pack).await?;
        let recipes = self.recipes(api, &id).await?;
        // There is always one, and the last is Minecraft's own.
        let own = &recipes[recipes.len() - 1];

        let libraries = recipe::libraries(&recipes, &api.endpoints.libraries)?;
        let library_folder = self.folder.join("libraries");
        let mut jobs = Vec::new();
        for part in libraries.jars.iter().chain(&libraries.natives) {
            jobs.extend(library_job(api, &library_folder, part).await?);
        }
        let client = own.downloads.get("client").ok_or_else(odd)?;
        let own_jar = self.game_file(&own.id);
        jobs.push(job(client, own_jar.clone()));

        let assets = self.folder.join("assets");
        let logging = recipes.iter().find_map(|r| r.logging.client.as_ref());
        let log_settings = match logging {
            Some(logging) => {
                let name = safe_file_name(&logging.file.id)?;
                let file = assets.join("log_configs").join(name);
                jobs.push(job(&logging.file, file.clone()));
                Some(logging.argument.replace("${path}", &file.to_string_lossy()))
            }
            None => None,
        };
        let index = own.asset_index.as_ref().ok_or_else(odd)?;
        let index_name = safe_file_name(&index.id)?;
        let index_file = assets.join("indexes").join(format!("{index_name}.json"));
        api.checked_part(&index.url, &index.sha1, &index_file)
            .await?;
        let index: Assets = serde_json::from_slice(&fs::read(&index_file)?)?;
        let objects = assets.join("objects");
        for asset in index.objects.values() {
            let file = objects.join(asset.place()?);
            // There are thousands, so only their size is checked.
            if fs::metadata(&file).is_ok_and(|about| about.len() == asset.size) {
                continue;
            }
            jobs.push(Job {
                to: file,
                url: format!(
                    "{}/{}/{}",
                    api.endpoints.assets,
                    &asset.hash[..2],
                    asset.hash
                ),
                sha1: asset.hash.clone(),
            });
        }
        download(api, jobs, report).await?;
        let game_assets = index.lay_out(&assets, index_name, game)?;

        // The official launcher makes this copy too. Forge looks for that name.
        let folder = self.folder.join("versions").join(&id);
        let jar = folder.join(format!("{id}.jar"));
        copy_if_other(&own_jar, &jar)?;
        let natives = folder.join("packyard-natives");
        fs::create_dir_all(&natives)?;
        for part in &libraries.natives {
            unpack(&library_folder.join(&part.path), &natives)?;
        }
        let java = match &options.java {
            Some(java) => java.clone(),
            None => {
                let named = recipes.iter().find_map(|r| r.java_version.as_ref());
                let named = named.map(|java| java.component.as_str());
                self.java_to_play(api, &pack.minecraft, named).await?
            }
        };

        let paths = libraries.jars.iter().map(|p| library_folder.join(&p.path));
        let class_path = std::env::join_paths(paths.chain([jar]))
            .map_err(|_| Error::msg("Minecraft can't be played from a folder with this name"))?;
        let text = |path: &Path| path.to_string_lossy().into_owned();
        let uuid = player.id.simple().to_string();
        let mut values = HashMap::from([
            ("auth_player_name", player.name.clone()),
            ("auth_uuid", uuid.clone()),
            ("auth_access_token", player.access_token.clone()),
            (
                "auth_session",
                format!("token:{}:{uuid}", player.access_token),
            ),
            // Only for what Minecraft tells Mojang about how it is used.
            ("auth_xuid", String::new()),
            ("clientid", String::new()),
            ("user_type", "msa".into()),
            ("user_properties", "{}".into()),
            ("profile_properties", "{}".into()),
            ("version_name", id.clone()),
            ("version_type", own.r#type.clone()),
            ("game_directory", text(game)),
            ("assets_root", text(&assets)),
            ("assets_index_name", index_name.to_owned()),
            ("game_assets", text(&game_assets)),
            ("natives_directory", text(&natives)),
            ("library_directory", text(&library_folder)),
            ("classpath", class_path.to_string_lossy().into_owned()),
            (
                "classpath_separator",
                if cfg!(windows) { ";" } else { ":" }.into(),
            ),
            ("launcher_name", "Packyard".into()),
            ("launcher_version", env!("CARGO_PKG_VERSION").into()),
        ]);
        let mut features = Vec::new();
        if let Some(window) = options.window {
            features.push(SIZED);
            values.insert("resolution_width", window.width.to_string());
            values.insert("resolution_height", window.height.to_string());
        }

        let (for_java, for_game) = recipe::arguments(&recipes, &features);
        let fill = |all: Vec<String>| all.into_iter().map(|a| recipe::fill_in(&a, &values));
        let mut arguments: Vec<String> = fill(for_java).collect();
        arguments.extend(log_settings);
        arguments.extend(recipe::words(&options.java_args));
        let mut classes = recipes.iter().map(|r| &r.main_class);
        let class = classes.find(|class| !class.is_empty()).ok_or_else(odd)?;
        arguments.push(class.clone());
        arguments.extend(fill(for_game));
        if let Some(to) = to {
            // Last, and not filled in: the name of a world can be anything.
            arguments.extend(join::arguments(&pack.minecraft, to).await);
        }
        Ok(Ready { java, arguments })
    }

    /// How to start this version. What it builds on comes after it.
    async fn recipes(&self, api: &Api, id: &str) -> Result<Vec<Recipe>> {
        let mut all: Vec<Recipe> = Vec::new();
        let mut next = Some(id.to_owned());
        while let Some(id) = next {
            if all.len() == MOST_STEPS {
                return Err(odd());
            }
            let recipe = self.recipe(api, safe_file_name(&id)?).await?;
            next = recipe.inherits_from.clone();
            all.push(recipe);
        }
        Ok(all)
    }

    async fn recipe(&self, api: &Api, id: &str) -> Result<Recipe> {
        let folder = self.folder.join("versions").join(id);
        let file = folder.join(format!("{id}.json"));
        let read = || -> Option<Recipe> {
            let recipe: Recipe = serde_json::from_slice(&fs::read(&file).ok()?).ok()?;
            let whole = recipe.inherits_from.is_some()
                || (recipe.asset_index.is_some() && recipe.downloads.contains_key("client"));
            (recipe.id == id && whole).then_some(recipe)
        };
        if let Some(recipe) = read() {
            return Ok(recipe);
        }
        make_folder(&folder)?;
        api.minecraft_recipe(id, &file).await?;
        read().ok_or_else(odd)
    }

    /// The Java that Mojang made for this Minecraft, which the official launcher may
    /// have downloaded before.
    async fn java_to_play(
        &self,
        api: &Api,
        minecraft: &str,
        named: Option<&str>,
    ) -> Result<PathBuf> {
        let name = named.or_else(|| java::mojangs_name(minecraft));
        let name = name.ok_or_else(|| java::missing(minecraft))?;
        let name = safe_file_name(name)?;
        let ours = self.folder.join("runtime").join("packyard").join(name);
        let theirs = self
            .java
            .iter()
            .filter(|folder| folder.ends_with("runtime"));
        let mut places = theirs.map(|r| r.join(name).join("windows-x64").join(name));
        if let Some(java) = places.find_map(|place| java::whole(&place)) {
            return Ok(java);
        }
        if let Some(java) = java::whole(&ours) {
            return Ok(java);
        }
        // Not in the runtime folder yet, because half a Java can be found there.
        let work = WorkFolder::new(
            self.folder
                .join(format!("packyard-java-{}", uuid::Uuid::new_v4())),
        )?;
        api.download_java_named(name, minecraft, &work.path).await?;
        if ours.exists() {
            fs::remove_dir_all(&ours)?;
        }
        fs::create_dir_all(ours.with_file_name(""))?;
        work.keep_as(&ours)?;
        java::whole(&ours).ok_or_else(|| java::missing(minecraft))
    }
}

fn odd() -> Error {
    Error::msg("Packyard doesn't understand how to start this version of Minecraft")
}

fn job(file: &Remote, to: PathBuf) -> Job {
    Job {
        to,
        url: file.url.clone(),
        sha1: file.sha1.clone(),
    }
}

/// Nothing if the library is there and there is nothing to check it with.
async fn library_job(api: &Api, folder: &Path, part: &Part) -> Result<Option<Job>> {
    let to = folder.join(&part.path);
    let there = fs::metadata(&to).is_ok_and(|about| about.len() > 0);
    let (url, sha1) = match (&part.url, &part.sha1) {
        (Some(url), Some(sha1)) => (url.clone(), sha1.clone()),
        _ if there => return Ok(None),
        // Older versions of mod loaders don't say it, but the server does.
        (Some(url), None) => {
            let sha1 = api.published_sha1(url).await?;
            (url.clone(), sha1)
        }
        (None, _) => {
            return Err(Error::msg(
                "A file of the mod loader is missing. Choose another version of it in the pack's settings.",
            ));
        }
    };
    Ok(Some(Job { to, url, sha1 }))
}

/// Gets the files that aren't there yet or are damaged.
async fn download(api: &Api, jobs: Vec<Job>, report: Report<'_>) -> Result<()> {
    let mut known = HashSet::new();
    // Reading them all takes a moment, which nothing else should wait for.
    let missing = tokio::task::spawn_blocking(move || {
        let mut jobs = jobs;
        jobs.retain(|job| {
            known.insert(job.to.clone()) && !crate::loaders::forge::has_sha1(&job.to, &job.sha1)
        });
        jobs
    });
    let missing = missing.await.map_err(|e| Error::msg(e.to_string()))?;
    let total = missing.len();
    if total == 0 {
        return Ok(());
    }
    report(0, total);
    let work = missing
        .into_iter()
        .map(|job| async move { api.checked_part(&job.url, &job.sha1, &job.to).await });
    let mut work = stream::iter(work).buffer_unordered(PARALLEL_DOWNLOADS);
    let mut done = 0;
    while work.try_next().await?.is_some() {
        done += 1;
        report(done, total);
    }
    Ok(())
}

impl Asset {
    fn place(&self) -> Result<PathBuf> {
        if self.hash.len() != 40 || !self.hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(odd());
        }
        Ok(Path::new(&self.hash[..2]).join(&self.hash))
    }
}

impl Assets {
    /// Gives versions from before 1.7.3 the files under their own names. Returns
    /// the folder where the game looks.
    fn lay_out(&self, assets: &Path, name: &str, game: &Path) -> Result<PathBuf> {
        let to = if self.map_to_resources {
            game.join("resources")
        } else if self.r#virtual {
            assets.join("virtual").join(name)
        } else {
            return Ok(assets.to_owned());
        };
        for (name, asset) in &self.objects {
            let from = assets.join("objects").join(asset.place()?);
            copy_if_other(&from, &to.join(safe_relative(name)?))?;
        }
        Ok(to)
    }
}

/// Copies a file, unless there is one of the same size.
fn copy_if_other(from: &Path, to: &Path) -> Result<()> {
    if from == to {
        return Ok(());
    }
    let size = |path| fs::metadata(path).map(|about| about.len()).ok();
    if size(to).is_some() && size(to) == size(from) {
        return Ok(());
    }
    fs::create_dir_all(to.with_file_name(""))?;
    let mut temp = to.as_os_str().to_owned();
    temp.push(".packyard-tmp");
    fs::copy(from, &temp)?;
    Ok(fs::rename(&temp, to)?)
}

/// Unpacks the parts that aren't Java. Those that are there already may be in use by
/// another game, and stay.
fn unpack(from: &Path, to: &Path) -> Result<()> {
    let mut zip = ZipArchive::new(File::open(from)?)?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let name = entry.name()?.into_owned();
        if entry.is_dir() || name.starts_with("META-INF/") {
            continue;
        }
        let target = to.join(safe_relative(&name)?);
        if fs::metadata(&target).is_ok_and(|about| about.len() == entry.size()) {
            continue;
        }
        fs::create_dir_all(target.with_file_name(""))?;
        io::copy(&mut entry, &mut File::create(&target)?)?;
    }
    Ok(())
}

/// Starts the game, and waits a moment to see whether it stays open.
async fn run(ready: &Ready, game: &Path) -> Result<()> {
    let mut command = tokio::process::Command::new(&ready.java);
    command
        .args(&ready.arguments)
        .current_dir(game)
        .stdin(Stdio::null())
        // The game keeps a log of its own.
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let mut child = command
        .spawn()
        .map_err(|e| Error::detailed("Java couldn't be started.", &e.to_string()))?;

    let said = Arc::new(Mutex::new(Vec::new()));
    let mut from = child.stderr.take();
    let keep = said.clone();
    // As long as the game runs, as it would wait if nobody read this.
    let listening = tokio::spawn(async move {
        let mut buffer = [0; 4096];
        while let Some(from) = &mut from
            && let Ok(n @ 1..) = from.read(&mut buffer).await
        {
            let mut kept = keep.lock().unwrap_or_else(PoisonError::into_inner);
            let room = MOST_SAID.saturating_sub(kept.len()).min(n);
            kept.extend_from_slice(&buffer[..room]);
        }
    });
    let Ok(ended) = tokio::time::timeout(EARLY, child.wait()).await else {
        return Ok(());
    };
    let ended = ended?;
    if ended.success() {
        return Ok(());
    }
    // It may have started something else that keeps this open.
    let _ = tokio::time::timeout(Duration::from_secs(1), listening).await;
    let said = said.lock().unwrap_or_else(PoisonError::into_inner);
    let said = crate::privacy::clean(&String::from_utf8_lossy(&said));
    Err(Error::detailed(
        "Minecraft closed right after it started. Check the Java and the extra Java options in the pack's settings.",
        &format!("{ended}\n{said}"),
    ))
}

#[cfg(test)]
mod tests;
