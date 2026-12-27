//! Making a server out of a pack, and starting it.

use crate::nbt::Nbt;
use std::{io::Read, process::Stdio};

use tokio::io::AsyncWriteExt;

use super::*;
use crate::ServerPack;

const JARS: [(&str, &str, &str); 5] = [
    ("plain", "optional", r#"{"id":"plain","name":"Plain"}"#),
    // Modrinth calls it useless on a server, but `needy` can't start without it.
    ("library", "unsupported", r#"{"id":"library"}"#),
    (
        "needy",
        "unknown",
        r#"{"id":"needy","depends":{"library":"*","minecraft":"*"}}"#,
    ),
    ("menu", "unsupported", r#"{"id":"menu"}"#),
    (
        "looks",
        "required",
        r#"{"id":"looks","environment":"client"}"#,
    ),
];

const SERVER: &str = "https://piston-data.mojang.com/v1/objects/59353f/server.jar";

fn jar(info: &str) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("fabric.mod.json", options).unwrap();
    zip.write_all(info.as_bytes()).unwrap();
    zip.finish().unwrap().into_inner()
}

impl World {
    async fn serves(&self, at: &str, body: &[u8]) {
        Mock::given(method("GET"))
            .and(path(at))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(body))
            .mount(&self.server)
            .await;
    }

    /// What making a server needs from Mojang and Fabric.
    async fn server_services(&self) {
        let details = format!("{}/1.21.1.json", self.server.uri());
        let versions = json!({ "versions": [{ "id": "1.21.1", "url": details }] });
        self.get("/minecraft.json", versions).await;
        let java = json!({ "component": "java-runtime-delta", "majorVersion": 21 });
        self.get(
            "/1.21.1.json",
            json!({ "javaVersion": java, "downloads": { "server": { "url": SERVER } } }),
        )
        .await;
        let installer = |version: &str, stable: bool| json!({ "url": "", "version": version, "stable": stable });
        let installers = json!([installer("1.2.0", false), installer("1.1.1", true)]);
        self.get("/versions/installer", installers).await;
        let at = "/versions/loader/1.21.1/0.16.14/1.1.1/server/jar";
        self.serves(at, b"fabric's own jar").await;
    }

    /// A pack with all of `JARS`, of which Modrinth knows each one.
    async fn full_pack(&self) -> Pack {
        let pack = self.pack().await;
        let (mut versions, mut projects) = (serde_json::Map::new(), Vec::new());
        fs::create_dir_all(self.file(&pack, "mods")).unwrap();
        for (name, server_side, info) in JARS {
            let body = jar(info);
            let hash = hex::encode(Sha512::digest(&body));
            fs::write(self.file(&pack, &format!("mods/{name}.jar")), &body).unwrap();
            let mut version = self.version(name, json!([]));
            version["files"][0]["hashes"]["sha512"] = json!(hash);
            versions.insert(hash, version);
            projects.push(
                json!({ "id": name, "title": name, "icon_url": null, "server_side": server_side }),
            );
        }
        self.get("/projects", json!(projects)).await;
        Mock::given(path("/version_files"))
            .respond_with(ResponseTemplate::new(200).set_body_json(versions))
            .mount(&self.server)
            .await;
        pack
    }

    async fn make_server(&self, pack: &Pack, host: bool) -> Result<(ServerPack, PathBuf)> {
        let to = self.dir.path().join("server.zip");
        let made = self
            .store
            .make_server(&self.api, &pack.id, None, host, &to)
            .await?;
        Ok((made, to))
    }
}

fn unzip(file: &Path, to: &Path) -> Vec<String> {
    let mut zip = zip::ZipArchive::new(fs::File::open(file).unwrap()).unwrap();
    let mut names = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).unwrap();
        let name = entry.name().unwrap().into_owned();
        let target = to.join(&name);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        let mut body = Vec::new();
        entry.read_to_end(&mut body).unwrap();
        fs::write(target, body).unwrap();
        names.push(name);
    }
    names
}

#[tokio::test]
async fn puts_in_what_a_server_needs_and_nothing_personal() {
    let w = World::new().await;
    w.server_services().await;
    let pack = w.full_pack().await;
    for (at, body) in [
        ("mods/off.jar.disabled", "switched off"),
        ("mods/by-hand.jar", "not a real jar"),
        ("config/plain.toml", "a = 1"),
        ("kubejs/server_scripts/a.js", ""),
        ("resourcepacks/pretty.zip", ""),
        ("shaderpacks/shiny.zip", ""),
        ("saves/World/level.dat", "my world"),
        ("screenshots/me.png", ""),
        ("logs/latest.log", ""),
        ("options.txt", ""),
        ("servers.dat", ""),
    ] {
        let at = w.file(&pack, at);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, body).unwrap();
    }

    let (made, zip) = w.make_server(&pack, true).await.unwrap();
    assert_eq!(made.left_out, ["looks", "menu"]);
    assert_eq!(made.unsure, ["library", "mods/by-hand.jar", "needy"]);
    let folder = w.dir.path().join("server");
    assert_eq!(
        unzip(&zip, &folder),
        [
            "How to start.txt",
            "start.bat",
            "start.sh",
            "fabric-server.jar",
            "mods/by-hand.jar",
            "mods/library.jar",
            "mods/needy.jar",
            "mods/plain.jar",
            "config/plain.toml",
            "kubejs/server_scripts/a.js",
        ]
    );
    let read = |name: &str| fs::read_to_string(folder.join(name)).unwrap();
    assert_eq!(read("fabric-server.jar"), "fabric's own jar");
    let (bat, sh) = (read("start.bat"), read("start.sh"));
    assert!(bat.contains("\\java-runtime-delta\\bin"), "{bat}");
    assert!(bat.contains("java -Xmx%MEMORY% -jar fabric-server.jar nogui\r\n"));
    assert!(sh.contains("\"$found\" -lt 21"), "{sh}");
    for script in [&bat, &sh] {
        for left in ["{java}", "{wrong}", "{component}", "{install}", "{run}"] {
            assert!(!script.contains(left), "{left} in {script}");
        }
    }
    assert_eq!(bat.matches('\n').count(), bat.matches("\r\n").count());
    let beside = fs::read_dir(w.dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name());
    assert!(
        !beside
            .into_iter()
            .any(|n| n.to_string_lossy().contains(".part"))
    );
}

/// Without hosting it needs nothing from Mojang or the mod loader.
#[tokio::test]
async fn makes_only_the_server_pack() {
    let w = World::new().await;
    let pack = w.full_pack().await;
    for at in [
        "config/plain.toml",
        "resourcepacks/pretty.zip",
        "patchouli_books/a.json",
        "saves/World/level.dat",
        "saves/World/session.lock",
        "options.txt",
        "servers.dat",
    ] {
        let at = w.file(&pack, at);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, "a").unwrap();
    }
    let (made, zip) = w.make_server(&pack, false).await.unwrap();
    assert_eq!(made.left_out, ["looks", "menu"]);
    let mut wanted = vec![
        "mods/library.jar",
        "mods/needy.jar",
        "mods/plain.jar",
        "config/plain.toml",
        "patchouli_books/a.json",
    ];
    assert_eq!(unzip(&zip, &w.dir.path().join("one")), wanted);

    // What the player ticks goes in, except what only players can use.
    let ticked = ["options.txt", "saves", "servers.dat"].map(String::from);
    let made = w
        .store
        .make_server(&w.api, &pack.id, Some(&ticked), false, &zip);
    made.await.unwrap();
    wanted.pop();
    wanted.push("saves/World/level.dat");
    assert_eq!(unzip(&zip, &w.dir.path().join("two")), wanted);
}

#[tokio::test]
async fn an_empty_server_pack_is_not_made() {
    let w = World::new().await;
    let pack = w.pack().await;
    let error = w.make_server(&pack, false).await.unwrap_err().to_string();
    assert!(error.contains("nothing that goes on a server"), "{error}");
    assert!(!w.dir.path().join("server.zip").exists());
}

#[tokio::test]
async fn makes_a_server_without_a_mod_loader() {
    let w = World::new().await;
    w.server_services().await;
    let created = w.store.create(&w.api, "P", "1.21.1", Loader::Vanilla, None);
    let pack = created.await.unwrap();
    let (made, zip) = w.make_server(&pack, true).await.unwrap();
    assert_eq!(made, ServerPack::default());
    let folder = w.dir.path().join("server");
    // The game's own server is never in it.
    let names = unzip(&zip, &folder);
    assert_eq!(names, ["How to start.txt", "start.bat", "start.sh"]);
    for script in ["start.bat", "start.sh"] {
        let script = fs::read_to_string(folder.join(script)).unwrap();
        let download = format!("curl -fL -o server.jar {SERVER}");
        assert!(script.contains(&download), "{script}");
    }
}

#[tokio::test]
async fn refuses_versions_that_would_be_commands() {
    let w = World::new().await;
    w.server_services().await;
    let mut pack = w.full_pack().await;
    pack.loader_version = "0.16.14&calc".into();
    let folder = w.dir.path().join("packs").join(&pack.id);
    write_pack(&folder, &pack).unwrap();
    let error = w.make_server(&pack, true).await.unwrap_err().to_string();
    assert!(error.contains("can't make a server for version"), "{error}");
    assert!(!w.dir.path().join("server.zip").exists());
}

/// Runs the script for this PC, with something typed in.
async fn start(folder: &Path, typed: &str, path_first: &Path) -> String {
    let mut command = if cfg!(windows) {
        let mut command = tokio::process::Command::new("cmd");
        command.arg("/c").arg("start.bat");
        command
    } else {
        let mut command = tokio::process::Command::new("sh");
        command.arg("start.sh");
        command
    };
    let old = std::env::var_os("PATH").unwrap_or_default();
    let all = std::iter::once(path_first.to_owned()).chain(std::env::split_paths(&old));
    command
        .current_dir(folder)
        .env("PATH", std::env::join_paths(all).unwrap())
        .env_remove("JAVA_HOME")
        .env_remove("JAVA_TOOL_OPTIONS")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = command.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    // It may have stopped without reading this.
    let _ = stdin.write_all(typed.as_bytes()).await;
    drop(stdin);
    let limit = std::time::Duration::from_secs(480);
    let output = tokio::time::timeout(limit, child.wait_with_output());
    let output = output.await.expect("the server didn't stop").unwrap();
    let text = [output.stdout, output.stderr].map(|o| String::from_utf8_lossy(&o).into_owned());
    text.join("\n")
}

/// Only a yes from whoever runs the server counts as agreeing with the EULA.
#[cfg(unix)]
#[tokio::test]
async fn asks_about_the_eula_and_checks_java() {
    use std::os::unix::fs::PermissionsExt;

    let w = World::new().await;
    w.server_services().await;
    let pack = w.full_pack().await;
    let (_, zip) = w.make_server(&pack, true).await.unwrap();
    let folder = w.dir.path().join("server");
    unzip(&zip, &folder);

    let java = w.dir.path().join("java");
    fs::create_dir(&java).unwrap();
    let use_java = |version: &str| {
        let text = format!(
            "#!/bin/sh\nif [ \"$1\" = -version ]; then echo 'openjdk version \"{version}\" 2024' >&2; else echo \"ran $*\"; fi\n"
        );
        fs::write(java.join("java"), text).unwrap();
        fs::set_permissions(java.join("java"), fs::Permissions::from_mode(0o755)).unwrap();
    };
    use_java("1.8.0_392");
    let said = start(&folder, "yes\n", &java).await;
    assert!(said.contains("needs Java 21"), "{said}");

    use_java("21.0.4");
    for no in ["", "no\n", "\n"] {
        let said = start(&folder, no, &java).await;
        assert!(said.contains("https://aka.ms/MinecraftEULA"), "{said}");
        assert!(!said.contains("ran "), "{said}");
        assert!(!folder.join("eula.txt").exists());
    }
    let said = start(&folder, "yes\n", &java).await;
    assert!(
        said.contains("ran -Xmx4G -jar fabric-server.jar nogui"),
        "{said}"
    );
    assert_eq!(
        fs::read_to_string(folder.join("eula.txt")).unwrap(),
        "eula=true\n"
    );
    let again = start(&folder, "", &java).await;
    assert!(!again.contains("Type yes"), "{again}");
}

/// A download that fails is tried again the next time, and one that worked isn't.
#[cfg(unix)]
#[tokio::test]
async fn downloads_the_server_once() {
    use std::os::unix::fs::PermissionsExt;

    let w = World::new().await;
    w.server_services().await;
    let created = w.store.create(&w.api, "P", "1.21.1", Loader::Vanilla, None);
    let (_, zip) = w.make_server(&created.await.unwrap(), true).await.unwrap();
    let folder = w.dir.path().join("server");
    unzip(&zip, &folder);
    fs::write(folder.join("eula.txt"), "eula=false\n").unwrap();
    let tools = w.dir.path().join("tools");
    fs::create_dir(&tools).unwrap();
    let tool = |name: &str, text: &str| {
        fs::write(tools.join(name), format!("#!/bin/sh\n{text}\n")).unwrap();
        fs::set_permissions(tools.join(name), fs::Permissions::from_mode(0o755)).unwrap();
    };
    tool(
        "java",
        "[ \"$1\" = -version ] && echo 'openjdk version \"21.0.4\"' >&2 || echo \"ran $*\"",
    );

    tool("curl", "echo half > server.jar; exit 18");
    let said = start(&folder, "", &tools).await;
    assert!(said.contains("couldn't be made ready"), "{said}");
    assert!(!said.contains("ran "), "{said}");
    tool("curl", "echo whole > server.jar; echo downloaded");
    let said = start(&folder, "", &tools).await;
    assert!(said.contains("downloaded"), "{said}");
    assert!(said.contains("ran -Xmx4G -jar server.jar nogui"), "{said}");
    let said = start(&folder, "", &tools).await;
    assert!(!said.contains("downloaded"), "{said}");
    assert!(said.contains("ran "), "{said}");
}

/// The folder with this Java on GitHub's build machines, or else just any Java.
fn java_folder(version: u32) -> PathBuf {
    let home = std::env::var_os(format!("JAVA_HOME_{version}_X64"));
    let home = home.or_else(|| std::env::var_os("JAVA_HOME"));
    home.map(|h| PathBuf::from(h).join("bin"))
        .unwrap_or_default()
}

/// Goes through the whole script with the real downloads, up to where the server
/// itself refuses to go on. Agreeing with the EULA isn't up to a test, so it is
/// told that nobody did.
async fn live_server(minecraft: &str, loader: Loader, java: u32, mods: &[&str]) -> ServerPack {
    let dir = TempDir::new().unwrap();
    let api = Api::new(Endpoints::default()).unwrap();
    let store = Store::open(dir.path().join("packs")).unwrap();
    let pack = store
        .create(&api, "Live", minecraft, loader, None)
        .await
        .unwrap();
    for project in mods {
        store
            .add(&api, &pack.id, Kind::Mod, project, false, &quiet)
            .await
            .unwrap();
    }
    let zip = dir.path().join("server.zip");
    let made = store
        .make_server(&api, &pack.id, None, true, &zip)
        .await
        .unwrap();
    let what = format!("{} {} for {minecraft}", loader.name(), pack.loader_version);
    println!("{what}: {made:?}");

    let folder = dir.path().join("a server");
    unzip(&zip, &folder);
    let before = fs::read_dir(&folder).unwrap().count();
    let said = start(&folder, "no\n", &java_folder(java)).await;
    assert!(said.contains("can't run without that"), "{what}: {said}");
    assert_eq!(fs::read_dir(&folder).unwrap().count(), before);

    fs::write(folder.join("eula.txt"), "eula=false\n").unwrap();
    let said = start(&folder, "", &java_folder(java)).await;
    assert!(
        said.contains("You need to agree to the EULA"),
        "{what}: {said}"
    );
    println!("{what}: the server started");
    made
}

const SODIUM: &str = "AANobbMI";
const LITHIUM: &str = "gvQqBUqZ";
const JEI: &str = "u6dRKJwZ";

#[tokio::test]
#[ignore = "needs the internet"]
async fn live_start_a_fabric_server() {
    let made = live_server("1.21.1", Loader::Fabric, 21, &[SODIUM, LITHIUM, JEI]).await;
    assert_eq!(made.left_out, ["Sodium"]);
}

#[tokio::test]
#[ignore = "needs the internet"]
async fn live_start_a_quilt_server() {
    live_server("1.21.1", Loader::Quilt, 21, &[LITHIUM]).await;
}

#[tokio::test]
#[ignore = "needs the internet"]
async fn live_start_a_neoforge_server() {
    let made = live_server("1.21.1", Loader::NeoForge, 21, &[SODIUM, JEI]).await;
    assert_eq!(made.left_out, ["Sodium"]);
}

#[tokio::test]
#[ignore = "needs the internet"]
async fn live_start_a_forge_server() {
    live_server("1.20.1", Loader::Forge, 17, &[JEI]).await;
}

/// This one makes a jar instead of a script.
#[tokio::test]
#[ignore = "needs the internet"]
async fn live_start_an_old_forge_server() {
    live_server("1.16.5", Loader::Forge, 8, &[JEI]).await;
}

#[tokio::test]
#[ignore = "needs the internet"]
async fn live_start_a_server_without_a_mod_loader() {
    live_server("1.21.1", Loader::Vanilla, 21, &[]).await;
}

/// Whether Minecraft really takes a world that Packyard made. Its server has to run
/// for that, so this agrees with the EULA, which the project's owner allowed for
/// GitHub's build machines and nowhere else.
#[tokio::test]
#[ignore = "needs the internet"]
async fn live_open_a_new_world() {
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        return;
    }
    // The oldest version that worlds are made for, a common one, and the newest.
    for (minecraft, java) in [("1.18.2", 17), ("1.21.1", 21), ("26.4", 25)] {
        let dir = TempDir::new().unwrap();
        let api = Api::new(Endpoints::default()).unwrap();
        let store = Store::open(dir.path().join("packs")).unwrap();
        let pack = store
            .create(&api, "Live", minecraft, Loader::Vanilla, None)
            .await
            .unwrap();
        let made = store
            .create_world(&pack.id, "Made", "-4815162342", true, false)
            .unwrap();
        let zip = dir.path().join("server.zip");
        store
            .make_server(&api, &pack.id, None, true, &zip)
            .await
            .unwrap();
        let folder = dir.path().join("a server");
        unzip(&zip, &folder);

        let saves = store.game_folder(&pack.id).unwrap().join("saves");
        fs::create_dir_all(folder.join("world")).unwrap();
        fs::copy(
            saves.join(&made).join("level.dat"),
            folder.join("world/level.dat"),
        )
        .unwrap();
        fs::write(folder.join("eula.txt"), "eula=true\n").unwrap();

        // Anything that needs the world can't be typed this early, so the seed is read
        // from what the game saves.
        let said = start(&folder, "stop\n", &java_folder(java)).await;
        assert!(said.contains("Done ("), "{minecraft}: {said}");

        // What the game saved, read the way Packyard reads any world.
        let back = saves.join(&made);
        fs::remove_dir_all(&back).unwrap();
        copy_folder(&folder.join("world"), &back);
        let level = Nbt::read(&back.join("level.dat")).unwrap();
        let data = level.get("Data").unwrap();
        assert!(data.number("DataVersion") >= Some(2975), "{minecraft}");
        assert_eq!(data.text("LevelName"), Some("Made"), "{minecraft}");
        let worlds = store.seed_worlds().unwrap();
        assert_eq!(worlds[0].seed, "-4815162342", "{minecraft}: {said}");
        assert!(worlds[0].large, "{minecraft}: {said}");
        println!("{minecraft}: the game opened the made world");
    }
}

fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_folder(&entry.path(), &target);
        } else if entry.file_name() != "session.lock" {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}
