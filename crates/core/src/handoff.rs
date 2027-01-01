//! Playing through the official Minecraft Launcher. Packyard adds each pack to
//! it as an installation with its own game folder, the same way the Fabric and
//! NeoForge installers do. Who signed in here can do without, see `direct.rs`.

use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use base64::{Engine, prelude::BASE64_STANDARD};
use serde_json::{Map, Value, json};
use sysinfo::{Pid, Process, ProcessesToUpdate, System};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::{
    Api, Destination, Error, Java, LaunchOptions, Loader, Pack, Result, api::FIRST_NEOFORGE, game,
    graphics, halt::WorkFolder, java, join, loaders::forge, paths::safe_file_name,
    settings::is_automatic,
};

mod direct;
mod hidden;
mod recipe;
mod versions;

pub(crate) use recipe::maven_path;
pub use versions::UnusedVersion;
pub(crate) use versions::make_folder;

/// The website and Microsoft Store editions each keep their own list.
const PROFILE_FILES: [&str; 2] = [
    "launcher_profiles.json",
    "launcher_profiles_microsoft_store.json",
];
const LAUNCHER_PROCESSES: [&str; 2] = ["Minecraft.exe", "MinecraftLauncher.exe"];
const LAUNCHER_TIME: Duration = Duration::from_secs(15);
const STORE_PACKAGE: &str = "Microsoft.4297127D64EC6_8wekyb3d8bbwe";
/// NeoForge's installer writes its version file early on, so a marker of our own
/// says whether it got to the end. It has the app's old name.
const NEOFORGE_MARKER: &str = "modwright-installed";
/// The one installation that joins a server or opens a world. It is used again
/// for the next one.
const JOIN_KEY: &str = "modwright-join";
const ICON: &[u8] = include_bytes!("../../../src-tauri/icons/128x128.png");

/// Where the official launcher keeps its files on this PC.
pub struct Launcher {
    /// The `.minecraft` folder.
    folder: PathBuf,
    /// Folders the launcher may have downloaded Java to.
    java: Vec<PathBuf>,
    installed: bool,
}

impl Launcher {
    pub fn find() -> Result<Self> {
        let data = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .ok_or_else(|| Error::msg("Playing only works on Windows for now"))?;
        let folder = data.join(".minecraft");
        let mut java = vec![folder.join("runtime")];
        let mut installed = false;
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let package = Path::new(&local).join("Packages").join(STORE_PACKAGE);
            installed = package.is_dir();
            java.push(package.join("LocalCache/Local/runtime"));
        }
        if let Some(classic) = classic_folder() {
            installed = true;
            java.push(classic.join("runtime"));
        }
        java.extend(std::env::var_os("JAVA_HOME").map(PathBuf::from));
        Ok(Self {
            folder,
            java,
            installed,
        })
    }

    #[cfg(test)]
    pub fn at(folder: PathBuf, installed: bool) -> Self {
        let java = std::env::var_os("JAVA_HOME").map(PathBuf::from);
        Self {
            installed,
            ..Self::with_java(folder, java)
        }
    }

    /// For tests, which keep the game's files somewhere else.
    #[cfg(test)]
    pub fn with_java_at(folder: PathBuf, java: Option<PathBuf>) -> Self {
        let runtime = folder.join("runtime");
        Self {
            java: [Some(runtime), java].into_iter().flatten().collect(),
            folder,
            installed: false,
        }
    }

    #[cfg(test)]
    pub fn with_java(folder: PathBuf, java: Option<PathBuf>) -> Self {
        Self {
            folder,
            java: java.into_iter().collect(),
            installed: true,
        }
    }

    /// Whether someone signed in to the official launcher on this PC, which a
    /// test start asks for.
    pub fn has_account(&self) -> bool {
        const FILES: [&str; 2] = [
            "launcher_accounts.json",
            "launcher_accounts_microsoft_store.json",
        ];
        FILES.iter().any(|file| self.folder.join(file).is_file())
    }

    /// Adds the pack to the launcher, or updates it if it is already there, and
    /// puts it at the top so that it is the one selected.
    pub async fn add(
        &self,
        api: &Api,
        pack: &Pack,
        game: &Path,
        options: &LaunchOptions,
    ) -> Result<()> {
        let (lists, version) = self.install(api, pack, options).await?;
        for list in lists {
            edit(&list, |profiles| {
                // Whoever wants to go there again can do so from here.
                profiles.shift_remove(JOIN_KEY);
                add_profile(profiles, pack, game, &version, options);
            })?;
        }
        Ok(())
    }

    /// Does the same, with a second installation at the top that goes straight
    /// to a server or a world with this name. The pack's own installation never
    /// does, so that playing it from the launcher later on doesn't go there by
    /// surprise. Returns the name of the second one.
    pub async fn add_joining(
        &self,
        api: &Api,
        pack: &Pack,
        game: &Path,
        options: &LaunchOptions,
        place: &str,
        to: &Destination,
    ) -> Result<String> {
        let (lists, own_version) = self.install(api, pack, options).await?;
        let file = self.folder.join("versions").join(&own_version);
        let file = file.join(format!("{own_version}.json"));
        let profile: Value = serde_json::from_slice(&fs::read(file)?)?;
        let arguments = join::arguments(&pack.minecraft, to).await;
        let version = self.write_version(&join::version(profile, &own_version, &arguments))?;

        let name = format!("{}: {place}", pack.name);
        for list in lists {
            edit(&list, |profiles| {
                // Starts as a copy, to keep what the player set in the launcher.
                add_profile(profiles, pack, game, &own_version, options);
                let mut joining = profiles[&key(&pack.id)].clone();
                joining["name"] = json!(name);
                joining["lastVersionId"] = json!(version);
                joining["lastUsed"] = json!(now());
                profiles.insert(JOIN_KEY.into(), joining);
            })?;
        }
        Ok(name)
    }

    /// Puts what the pack needs in the launcher's folder. Returns the launcher's
    /// lists of installations, and the name of the version to play.
    async fn install(
        &self,
        api: &Api,
        pack: &Pack,
        options: &LaunchOptions,
    ) -> Result<(Vec<PathBuf>, String)> {
        options.check()?;
        if is_running() {
            return Err(Error::msg(
                "Close the Minecraft Launcher first. It can't pick up the pack while it's open.",
            ));
        }
        let lists = self.lists();
        if lists.is_empty() {
            // The launcher makes its list the first time it is used.
            return Err(Error::msg(if self.installed {
                "The Minecraft Launcher hasn't been set up yet. Open it, sign in, close it, then press Play here again."
            } else {
                "The Minecraft Launcher isn't installed. Get it from minecraft.net/download, open it, sign in, close it, then press Play here again."
            }));
        }
        let version = self.install_version(api, pack).await?;
        if options.fast_card && graphics::cards().len() > 1 {
            let mut programs = self.game_javas(Some(&pack.minecraft));
            programs.extend(options.java.clone());
            // The game also works on the slow card.
            let _ = graphics::use_fast(&programs, false);
        }
        Ok((lists, version))
    }

    /// Puts the pack's mod loader in the launcher's folder, and returns the name of
    /// the version to play.
    async fn install_version(&self, api: &Api, pack: &Pack) -> Result<String> {
        Ok(match pack.loader {
            Loader::Fabric => self.install_fabric(api, pack).await?,
            Loader::NeoForge if pack.minecraft == FIRST_NEOFORGE => {
                forge::install(api, pack, &self.folder, self.java(&pack.minecraft)).await?
            }
            Loader::NeoForge => self.install_neoforge(api, pack).await?,
            Loader::Forge => {
                forge::install(api, pack, &self.folder, self.java(&pack.minecraft)).await?
            }
            Loader::Quilt => self.install_quilt(api, pack).await?,
            // The launcher gets the game itself.
            Loader::Vanilla => pack.minecraft.clone(),
        })
    }

    /// Takes a deleted pack out of the launcher's list.
    pub fn remove(&self, pack_id: &str) -> Result<()> {
        for list in self.lists() {
            edit(&list, |profiles| {
                profiles.shift_remove(&key(pack_id));
                let folder = profiles.get(JOIN_KEY).and_then(|p| p["gameDir"].as_str());
                if folder.is_some_and(|folder| folder.contains(pack_id)) {
                    profiles.shift_remove(JOIN_KEY);
                }
            })?;
        }
        Ok(())
    }

    /// Whether installations still look in `old` for what is in `new` now.
    pub(crate) fn points_into(&self, old: &Path, new: &Path) -> bool {
        self.lists().iter().any(|list| {
            let text = fs::read(list).unwrap_or_default();
            let root: Value = serde_json::from_slice(&text).unwrap_or_default();
            let mut profiles = root["profiles"].as_object().into_iter().flatten();
            profiles.any(|(_, profile)| moved(profile, old, new).is_some())
        })
    }

    /// Lets installations find their game folder again after `old` became `new`.
    pub(crate) fn follow_move(&self, old: &Path, new: &Path) -> Result<()> {
        for list in self.lists() {
            edit(&list, |profiles| {
                for (_, profile) in profiles {
                    if let Some(game) = moved(profile, old, new) {
                        profile["gameDir"] = json!(game);
                    }
                }
            })?;
        }
        Ok(())
    }

    fn lists(&self) -> Vec<PathBuf> {
        PROFILE_FILES
            .iter()
            .map(|name| self.folder.join(name))
            .filter(|path| path.is_file())
            .collect()
    }

    /// The launcher's name for what this pack plays, if all of it is there.
    fn installed(&self, pack: &Pack) -> Result<Option<String>> {
        let version = safe_file_name(&pack.loader_version);
        let id = match pack.loader {
            // The launcher gets the game itself.
            Loader::Vanilla => return Ok(Some(pack.minecraft.clone())),
            Loader::Forge => return forge::find(&self.folder, pack),
            Loader::NeoForge if pack.minecraft == FIRST_NEOFORGE => {
                return forge::find(&self.folder, pack);
            }
            Loader::NeoForge => {
                let id = format!("neoforge-{}", version?);
                let folder = self.folder.join("versions").join(&id);
                let whole = folder.join(format!("{id}.json")).is_file()
                    && folder.join(NEOFORGE_MARKER).is_file();
                return Ok(whole.then_some(id));
            }
            Loader::Fabric => format!("fabric-loader-{}-{}", version?, pack.minecraft),
            Loader::Quilt => format!("quilt-loader-{}-{}", version?, pack.minecraft),
        };
        Ok(self.has_version(&id)?.then_some(id))
    }

    /// Whether the launcher has this pack in its list just like it is now. Then an
    /// open launcher knows it too: nothing is added to the list while it is open.
    pub fn knows(&self, pack: &Pack, game: &Path, options: &LaunchOptions) -> bool {
        let Ok(Some(version)) = self.installed(pack) else {
            return false;
        };
        let lists = self.lists();
        !lists.is_empty()
            && lists.iter().all(|list| {
                let text = fs::read(list).unwrap_or_default();
                let root: Value = serde_json::from_slice(&text).unwrap_or_default();
                let Some(before) = root["profiles"].get(key(&pack.id)) else {
                    return false;
                };
                let mut after = Map::from_iter([(key(&pack.id), before.clone())]);
                add_profile(&mut after, pack, game, &version, options);
                let after = &mut after[&key(&pack.id)];
                after["lastUsed"] = before["lastUsed"].clone();
                after == before
            })
    }

    /// Fabric publishes a ready-made version file. The launcher downloads the rest.
    async fn install_fabric(&self, api: &Api, pack: &Pack) -> Result<String> {
        if let Some(id) = self.installed(pack)? {
            return Ok(id);
        }
        let profile = api
            .fabric_profile(&pack.minecraft, &pack.loader_version)
            .await?;
        self.write_version(&profile)
    }

    /// Quilt does the same.
    async fn install_quilt(&self, api: &Api, pack: &Pack) -> Result<String> {
        if let Some(id) = self.installed(pack)? {
            return Ok(id);
        }
        let version = safe_file_name(&pack.loader_version)?;
        let profile = api.quilt_profile(&pack.minecraft, version).await?;
        self.write_version(&profile)
    }

    /// Whether a version file was downloaded before, so that playing again also
    /// works when the server can't be reached.
    fn has_version(&self, id: &str) -> Result<bool> {
        let id = safe_file_name(id)?;
        let file = self.folder.join("versions").join(id);
        let text = fs::read(file.join(format!("{id}.json"))).unwrap_or_default();
        // A crash can leave half a file, which has to be downloaded again.
        Ok(serde_json::from_slice::<Value>(&text).is_ok_and(|profile| profile["id"] == id))
    }

    fn write_version(&self, profile: &Value) -> Result<String> {
        let id = profile["id"].as_str().unwrap_or_default();
        let id = safe_file_name(id)?.to_owned();
        let folder = self.folder.join("versions").join(&id);
        make_folder(&folder)?;
        let file = folder.join(format!("{id}.json"));
        fs::write(file, serde_json::to_vec_pretty(profile)?)?;
        Ok(id)
    }

    /// NeoForge has to patch the game, which only its own installer can do.
    async fn install_neoforge(&self, api: &Api, pack: &Pack) -> Result<String> {
        if let Some(id) = self.installed(pack)? {
            return Ok(id);
        }
        let id = format!("neoforge-{}", safe_file_name(&pack.loader_version)?);
        let version_file = self.folder.join("versions").join(&id);
        let version_file = version_file.join(format!("{id}.json"));
        let marker = version_file.with_file_name(NEOFORGE_MARKER);

        // Somebody else may have installed this version before.
        let is_new = !version_file.with_file_name("").exists();
        let temp = WorkFolder::in_temp()?;
        async {
            let java = match self.java(&pack.minecraft) {
                Some(java) => java,
                // The launcher only gets one when a game first starts.
                None => {
                    let to = temp.path.join("java");
                    api.download_java(&pack.minecraft, &to).await?
                }
            };
            let jar = temp.path.join("neoforge-installer.jar");
            api.neoforge_installer(&pack.loader_version, &jar).await?;
            let _list = ListForInstaller::beside(&self.folder, !self.lists().is_empty())?;
            let mut command = tokio::process::Command::new(java);
            command
                .arg("-jar")
                .arg(&jar)
                .arg("--install-client")
                .arg(&self.folder)
                .current_dir(&temp.path)
                .kill_on_drop(true);
            #[cfg(windows)]
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
            let output = command.output().await?;
            if !output.status.success() || !version_file.is_file() {
                let text = String::from_utf8_lossy(&output.stdout);
                let last = text.lines().rev().find(|l| !l.trim().is_empty());
                return Err(Error::msg(format!(
                    "NeoForge couldn't be installed: {}",
                    last.unwrap_or("its installer gave no reason")
                )));
            }
            fs::write(&marker, "")?;
            if is_new {
                versions::mark(&version_file.with_file_name(""))?;
            }
            Ok(id)
        }
        .await
    }

    /// The Java programs that the launcher plays with, and the one that it is going
    /// to download for this Minecraft.
    fn game_javas(&self, minecraft: Option<&str>) -> Vec<PathBuf> {
        let own = self.java.iter().filter(|folder| {
            // Without the folder around it, that launcher isn't here. Newer ones
            // don't use `.minecraft` for this any more.
            let there = if folder.starts_with(&self.folder) {
                Some(folder.as_path())
            } else {
                folder.parent()
            };
            folder.ends_with("runtime") && there.is_some_and(Path::is_dir)
        });
        own.flat_map(|folder| java::launchers_own(folder, minecraft))
            .collect()
    }

    /// Asks Windows for the fast graphics card for Minecraft, or leaves it to
    /// Windows again. Playing a pack asks for it too.
    pub fn choose_card(&self, fast: bool) -> Result<()> {
        let programs = self.game_javas(None);
        if fast {
            graphics::use_fast(&programs, true)
        } else {
            graphics::leave_to_windows(&programs)
        }
    }

    /// The newest Java the launcher (or the player) has installed, if it is new
    /// enough for this Minecraft.
    fn java(&self, minecraft: &str) -> Option<PathBuf> {
        let needed = java::needed(minecraft);
        java::programs(&self.java)
            .filter(|path| Java::at(path).major >= needed)
            .max_by_key(|path| java::version(path))
    }

    /// The game itself, which the launcher downloads before it is first played.
    pub fn game_file(&self, minecraft: &str) -> PathBuf {
        let folder = self.folder.join("versions").join(minecraft);
        folder.join(format!("{minecraft}.jar"))
    }

    /// The `.minecraft` folder, which may not exist.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Every Java on this PC that a pack could use, the newest first.
    pub fn javas(&self) -> Vec<Java> {
        java::list(&self.java)
    }
}

/// NeoForge's installer refuses to work without the launcher's list, which players
/// who never used the launcher don't have. This one goes away again, because the
/// launcher has to make its own.
struct ListForInstaller(Option<PathBuf>);

impl ListForInstaller {
    fn beside(folder: &Path, has_one: bool) -> Result<Self> {
        if has_one {
            return Ok(Self(None));
        }
        fs::create_dir_all(folder)?;
        let list = folder.join(PROFILE_FILES[0]);
        fs::write(&list, r#"{"profiles":{}}"#)?;
        Ok(Self(Some(list)))
    }
}

impl Drop for ListForInstaller {
    fn drop(&mut self) {
        if let Some(list) = &self.0 {
            let _ = fs::remove_file(list);
        }
    }
}

/// Where the game folder of an installation is after `old` became `new`. Nothing
/// if it wasn't in there.
fn moved(profile: &Value, old: &Path, new: &Path) -> Option<PathBuf> {
    let inside = Path::new(profile["gameDir"].as_str()?);
    let game = new.join(inside.strip_prefix(old).ok()?);
    game.exists().then_some(game)
}

pub(crate) fn is_running() -> bool {
    !processes().is_empty()
}

fn processes() -> Vec<Pid> {
    processes_named(&LAUNCHER_PROCESSES)
}

pub(crate) fn processes_named(names: &[&str]) -> Vec<Pid> {
    let Ok(mut system) = System::new() else {
        return Vec::new();
    };
    system.refresh_processes(ProcessesToUpdate::All, true);
    let is_one = |p: &&Process| {
        let name = p.name().to_string_lossy();
        names.iter().any(|n| n.eq_ignore_ascii_case(&name))
    };
    let all = system.processes().values();
    all.filter(is_one).map(Process::pid).collect()
}

/// Whether the official launcher is open.
pub fn launcher_is_open() -> bool {
    is_running()
}

/// Whether the official launcher is open and may be closed. While any Minecraft
/// is running, it is left alone.
pub fn can_close_launcher() -> bool {
    is_running() && !game::any_running()
}

/// Closes the official launcher, like clicking the X on its window.
pub async fn close_launcher() -> Result<()> {
    if game::any_running() {
        return Err(Error::msg(
            "Minecraft is running, so the Minecraft Launcher was left open. Close the game first.",
        ));
    }
    if game::close(processes, game::ask_to_close, LAUNCHER_TIME, LAUNCHER_TIME).await? {
        return Ok(());
    }
    Err(Error::msg(
        "The Minecraft Launcher is still open. Close it yourself, then press Play here again.",
    ))
}

/// Still the app's old name: with another one, packs that players already have in
/// the launcher would show up twice.
fn key(pack_id: &str) -> String {
    format!("modwright-{pack_id}")
}

fn now() -> String {
    let now = OffsetDateTime::now_utc().format(&Rfc3339);
    now.unwrap_or_else(|_| "1970-01-01T00:00:00Z".into())
}

fn add_profile(
    profiles: &mut Map<String, Value>,
    pack: &Pack,
    game: &Path,
    version: &str,
    options: &LaunchOptions,
) {
    let now = now();
    let key = key(&pack.id);
    let is_new = !profiles.contains_key(&key);
    let profile = profiles
        .entry(key)
        .or_insert_with(|| json!({ "type": "custom", "created": now }));
    // Until the player changes a setting in Packyard, what they set in the
    // launcher itself is left alone.
    if (is_new || options.chosen)
        && let Some(profile) = profile.as_object_mut()
    {
        let icon = options.icon.as_deref().unwrap_or(ICON);
        let icon = format!("data:image/png;base64,{}", BASE64_STANDARD.encode(icon));
        profile.insert("icon".into(), json!(icon));
        profile.insert("javaArgs".into(), json!(options.java_args));
        let mut set = |name: &str, value: Option<Value>| match value {
            Some(value) => drop(profile.insert(name.into(), value)),
            None => drop(profile.shift_remove(name)),
        };
        set("javaDir", options.java.as_ref().map(|path| json!(path)));
        set("resolution", options.window.map(|window| json!(window)));
    }
    // An amount of memory that Packyard chose earlier grows with the pack.
    if profile["javaArgs"].as_str().is_some_and(is_automatic) {
        profile["javaArgs"] = json!(options.java_args);
    }
    profile["name"] = json!(pack.name);
    profile["gameDir"] = json!(game);
    profile["lastVersionId"] = json!(version);
    profile["lastUsed"] = json!(now);
}

/// Changes the launcher's list of installations. It holds the player's own
/// installations too, so a copy is kept and the file is replaced in one go.
fn edit(list: &Path, change: impl FnOnce(&mut Map<String, Value>)) -> Result<()> {
    let odd = || Error::msg("The Minecraft Launcher's list of installations couldn't be read");
    let text = fs::read(list)?;
    let mut root: Value = serde_json::from_slice(&text).map_err(|_| odd())?;
    let profiles = root
        .as_object_mut()
        .ok_or_else(odd)?
        .entry("profiles")
        .or_insert_with(|| json!({}));
    change(profiles.as_object_mut().ok_or_else(odd)?);

    let beside = |suffix: &str| {
        let mut name = OsString::from(list);
        name.push(suffix);
        PathBuf::from(name)
    };
    fs::write(beside(".packyard-backup"), &text)?;
    let temp = beside(".packyard-tmp");
    fs::write(&temp, serde_json::to_vec_pretty(&root)?)?;
    Ok(fs::rename(temp, list)?)
}

fn classic_folder() -> Option<PathBuf> {
    let programs = std::env::var_os("ProgramFiles(x86)")?;
    let folder = Path::new(&programs).join("Minecraft Launcher");
    folder.is_dir().then_some(folder)
}

/// Starts the official launcher. Windows doesn't report whether the Microsoft
/// Store edition really opened.
pub fn open_launcher() -> Result<()> {
    let classic = classic_folder().map(|f| f.join("MinecraftLauncher.exe"));
    let mut command = match classic.filter(|exe| exe.is_file()) {
        Some(exe) => std::process::Command::new(exe),
        None => {
            let mut explorer = std::process::Command::new("explorer.exe");
            explorer.arg(format!("shell:AppsFolder\\{STORE_PACKAGE}!Minecraft"));
            explorer
        }
    };
    command.spawn()?;
    Ok(())
}
