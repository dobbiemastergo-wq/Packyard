use std::io::Write;

use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use tempfile::TempDir;
use uuid::Uuid;
use wiremock::{Mock, MockServer, ResponseTemplate, matchers::path};
use zip::{ZipWriter, write::SimpleFileOptions};

use super::*;
use crate::{Endpoints, Loader, settings::Window};

fn sha1(body: &[u8]) -> String {
    hex::encode(Sha1::digest(body))
}

fn zipped(name: &str, body: &str) -> Vec<u8> {
    let mut zip = ZipWriter::new(io::Cursor::new(Vec::new()));
    for (name, body) in [(name, body), ("META-INF/SIGNED", "x")] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

struct World {
    server: MockServer,
    api: Api,
    dir: TempDir,
    launcher: Launcher,
}

impl World {
    async fn new() -> Self {
        let server = MockServer::start().await;
        let at = |path: &str| format!("{}{path}", server.uri());
        let api = Api::new(Endpoints {
            fabric: at(""),
            minecraft: at("/minecraft.json"),
            java: at("/java.json"),
            libraries: at("/libraries"),
            assets: at("/assets"),
            allow_http: true,
            ..Endpoints::default()
        })
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join(".minecraft");
        let launcher = Launcher::with_java(folder.clone(), Some(folder.join("runtime")));
        Self {
            server,
            api,
            dir,
            launcher,
        }
    }

    /// Puts a file on the server, and gives what a version file says about it.
    async fn on(&self, at: &str, body: impl Into<Vec<u8>>) -> Value {
        let body = body.into();
        let about = json!({
            "url": format!("{}{at}", self.server.uri()), "sha1": sha1(&body), "size": body.len(),
        });
        Mock::given(path(at))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(body))
            .mount(&self.server)
            .await;
        about
    }

    /// Minecraft with one sound, one library and one that isn't Java, and Fabric.
    async fn publish(&self) {
        let sound = sha1(b"sound");
        self.on(&format!("/assets/{}/{sound}", &sound[..2]), "sound")
            .await;
        let index = json!({ "objects": { "a/b.ogg": { "hash": sound, "size": 5 } } });
        let mut index = self.on("/index", index.to_string()).await;
        index["id"] = json!("17");
        let mut log = self.on("/log.xml", "log settings").await;
        log["id"] = json!("client.xml");
        let native = zipped("native.dll", "not Java");
        let version = json!({
            "id": "1.21.1", "type": "release", "mainClass": "net.minecraft.Main",
            "assetIndex": index,
            "downloads": { "client": self.on("/client", "the game").await },
            "logging": { "client": { "argument": "-Dlog=${path}", "file": log } },
            "javaVersion": { "component": "java-runtime-delta", "majorVersion": 21 },
            "libraries": [
                { "name": "a:lib:1", "downloads": { "artifact": self.on("/lib", "library").await } },
                { "name": "org.ow2.asm:asm:9.6", "downloads": { "artifact": self.on("/gone", "old").await } },
                {
                    "name": "a:native:1",
                    "natives": { "windows": "n", "linux": "n", "osx": "n" },
                    "downloads": { "classifiers": { "n": self.on("/native", native).await } },
                },
            ],
            "arguments": {
                "game": [
                    "--username", "${auth_player_name}", "--uuid", "${auth_uuid}",
                    "--accessToken", "${auth_access_token}", "--xuid", "${auth_xuid}",
                    "--gameDir", "${game_directory}", "--assetIndex", "${assets_index_name}",
                    {
                        "rules": [{ "action": "allow", "features": { "has_custom_resolution": true } }],
                        "value": ["--width", "${resolution_width}"],
                    },
                    {
                        "rules": [{ "action": "allow", "features": { "is_demo_user": true } }],
                        "value": "--demo",
                    },
                ],
                "jvm": ["-Djava.library.path=${natives_directory}", "-cp", "${classpath}"],
            },
        });
        let mut entry = self.on("/1.21.1.json", version.to_string()).await;
        entry["id"] = json!("1.21.1");
        self.on(
            "/minecraft.json",
            json!({ "versions": [entry] }).to_string(),
        )
        .await;

        self.on("/maven/org/ow2/asm/asm/9.9/asm-9.9.jar", "new asm")
            .await;
        let hash = format!("{}  asm-9.9.jar", sha1(b"new asm"));
        self.on("/maven/org/ow2/asm/asm/9.9/asm-9.9.jar.sha1", hash)
            .await;
        let fabric = json!({
            "id": "fabric-loader-0.16.14-1.21.1", "inheritsFrom": "1.21.1", "type": "release",
            "mainClass": "net.fabricmc.Knot",
            "arguments": { "game": [], "jvm": ["-DFabricMcEmu= net.minecraft.Main "] },
            "libraries": [
                { "name": "org.ow2.asm:asm:9.9", "url": format!("{}/maven/", self.server.uri()) },
            ],
        });
        self.on(
            "/versions/loader/1.21.1/0.16.14/profile/json",
            fabric.to_string(),
        )
        .await;

        let program = if cfg!(windows) { "javaw.exe" } else { "java" };
        let mut files = json!({ "bin": { "type": "directory" } });
        for name in [
            "bin/java.exe",
            "bin/java",
            &format!("bin/{program}"),
            "lib/modules",
        ] {
            files[name] = json!({ "downloads": { "raw": self.on("/java-file", "java").await } });
        }
        let manifest = self
            .on("/java-manifest", json!({ "files": files }).to_string())
            .await;
        let java = json!({ "windows-x64": { "java-runtime-delta": [{ "manifest": manifest }] } });
        self.on("/java.json", java.to_string()).await;
    }

    fn game(&self) -> PathBuf {
        self.dir.path().join("packs").join("p").join("files")
    }

    async fn prepare(
        &self,
        loader: Loader,
        to: Option<&Destination>,
        report: Report<'_>,
    ) -> Result<Ready> {
        let pack: Pack = serde_json::from_value(json!({
            "id": Uuid::nil().to_string(), "name": "P", "version": "1", "minecraft": "1.21.1",
            "loader": loader, "loader_version": "0.16.14", "files": [],
        }))
        .unwrap();
        let options = LaunchOptions {
            java_args: r#"-Xmx4G -Dmine="a b""#.into(),
            window: Some(Window {
                width: 1280,
                height: 720,
            }),
            ..LaunchOptions::default()
        };
        let player = Session::stand_in("Ann", "secret");
        self.launcher
            .prepare(
                &self.api,
                &pack,
                &self.game(),
                &options,
                &player,
                to,
                report,
            )
            .await
    }
}

fn after<'a>(all: &'a [String], option: &str) -> &'a str {
    let at = all.iter().position(|a| a == option);
    &all[at.unwrap_or_else(|| panic!("no {option}")) + 1]
}

#[tokio::test]
async fn gets_everything_and_knows_how_to_start_it() {
    let w = World::new().await;
    w.publish().await;
    let steps = Mutex::new(Vec::new());
    let report = |done, total| steps.lock().unwrap().push((done, total));
    // Nothing in here may be filled in.
    let world = Destination::World("My ${auth_access_token}".into());
    let ready = w
        .prepare(Loader::Fabric, Some(&world), &report)
        .await
        .unwrap();

    let folder = w.launcher.folder();
    let id = "fabric-loader-0.16.14-1.21.1";
    let all = &ready.arguments;
    let jar = folder.join(format!("versions/{id}/{id}.jar"));
    let library = |path: &str| folder.join("libraries").join(safe_relative(path).unwrap());
    let class_path: Vec<PathBuf> = std::env::split_paths(after(all, "-cp")).collect();
    assert_eq!(
        class_path,
        [
            library("org/ow2/asm/asm/9.9/asm-9.9.jar"),
            library("a/lib/1/lib-1.jar"),
            folder.join("versions").join(id).join(format!("{id}.jar")),
        ]
    );
    assert!(class_path.iter().all(|file| file.is_file()));
    assert_eq!(fs::read_to_string(&jar).unwrap(), "the game");
    let natives = folder.join("versions").join(id).join("packyard-natives");
    assert_eq!(all[0], format!("-Djava.library.path={}", natives.display()));
    assert!(natives.join("native.dll").is_file() && !natives.join("META-INF").exists());

    let class = all.iter().position(|a| a == "net.fabricmc.Knot").unwrap();
    let (java, game) = all.split_at(class);
    assert!(java.contains(&"-DFabricMcEmu= net.minecraft.Main ".to_owned()));
    assert!(java.contains(&"-Xmx4G".to_owned()) && java.contains(&"-Dmine=a b".to_owned()));
    let log = java.iter().find_map(|a| a.strip_prefix("-Dlog=")).unwrap();
    assert_eq!(fs::read_to_string(log).unwrap(), "log settings");
    assert_eq!(after(game, "--username"), "Ann");
    assert_eq!(after(game, "--uuid"), Uuid::nil().simple().to_string());
    assert_eq!(after(game, "--accessToken"), "secret");
    assert_eq!(after(game, "--xuid"), "");
    assert_eq!(after(game, "--gameDir"), w.game().to_string_lossy());
    assert_eq!(after(game, "--assetIndex"), "17");
    assert_eq!(after(game, "--width"), "1280");
    assert!(!game.contains(&"--demo".to_owned()));
    let end = ["--quickPlaySingleplayer", "My ${auth_access_token}"];
    assert_eq!(game[game.len() - 2..], end);

    assert!(ready.java.starts_with(folder.join("runtime")));
    assert!(ready.java.is_file());
    {
        let steps = steps.lock().unwrap();
        assert_eq!(steps[0].0, 0);
        assert_eq!(steps.last().map(|(done, total)| done == total), Some(true));
    }

    // The second time it needs nothing from the internet, and mends what is damaged.
    steps.lock().unwrap().clear();
    let lib = library("a/lib/1/lib-1.jar");
    fs::write(&lib, "damaged").unwrap();
    w.prepare(Loader::Vanilla, None, &report).await.unwrap();
    assert_eq!(fs::read_to_string(&lib).unwrap(), "library");
    assert_eq!(
        steps.lock().unwrap().last(),
        Some(&(2, 2)),
        "also the old asm"
    );
    w.server.reset().await;
    steps.lock().unwrap().clear();
    w.prepare(Loader::Fabric, None, &report).await.unwrap();
    assert_eq!(steps.lock().unwrap().len(), 0);
}

#[tokio::test]
async fn half_a_download_doesnt_count() {
    let w = World::new().await;
    w.publish().await;
    let folder = w.launcher.folder();
    fs::create_dir_all(folder.join("versions/1.21.1")).unwrap();
    fs::write(folder.join("versions/1.21.1/1.21.1.json"), "{ \"id\"").unwrap();
    // The official launcher was stopped while it got Java.
    let java = "runtime/java-runtime-delta/windows-x64/java-runtime-delta/bin";
    fs::create_dir_all(folder.join(java)).unwrap();
    fs::write(folder.join(java).join("java.exe"), "").unwrap();
    let ready = w.prepare(Loader::Vanilla, None, &|_, _| {}).await.unwrap();
    assert!(
        ready
            .java
            .starts_with(folder.join("runtime").join("packyard"))
    );
    let left = fs::read_dir(folder).unwrap().flatten();
    let left = left.filter(|e| e.file_name().to_string_lossy().starts_with("packyard-java"));
    assert_eq!(left.count(), 0);
}

#[tokio::test]
async fn says_why_the_game_closed() {
    let dir = tempfile::tempdir().unwrap();
    let start = |line: &str| {
        let (shell, option) = if cfg!(windows) {
            ("cmd", "/c")
        } else {
            ("sh", "-c")
        };
        Ready {
            java: shell.into(),
            arguments: vec![option.into(), line.into()],
        }
    };
    let failed = run(
        &start("echo Unrecognized option 1>&2 && exit 1"),
        dir.path(),
    )
    .await;
    let failed = failed.unwrap_err().to_string();
    assert!(failed.contains("closed right after"), "{failed}");
    assert!(failed.contains("Unrecognized option"), "{failed}");
    let stays = if cfg!(windows) {
        "ping -n 6 127.0.0.1"
    } else {
        "sleep 5"
    };
    run(&start(stays), dir.path()).await.unwrap();
    let gone = Ready {
        java: dir.path().join("java"),
        arguments: Vec::new(),
    };
    assert!(run(&gone, dir.path()).await.is_err());
}

/// Starts the real game with a pack from this folder, on a machine that is made for
/// it. `PACKYARD_START` is like `fabric 1.21.1`, with ` world` behind it to go straight
/// to one. Without `PACKYARD_JAVA` it gets Mojang's own, and then `PACKYARD_GL` is a
/// folder with a way to draw without a graphics card.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the internet and a screen"]
async fn live_start_the_game() {
    let Ok(wanted) = std::env::var("PACKYARD_START") else {
        return;
    };
    let wanted: Vec<&str> = wanted.split(' ').collect();
    let loader: Loader = serde_json::from_value(json!(wanted[0])).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let store = crate::Store::open(dir.path().join("packs")).unwrap();
    let api = Api::new(Endpoints::default()).unwrap();
    let pack = store.create(&api, "Real", wanted[1], loader, None).await;
    let pack = pack.unwrap();
    let game = store.game_folder(&pack.id).unwrap();
    fs::create_dir_all(&game).unwrap();
    fs::write(game.join("options.txt"), "onboardAccessibility:false\n").unwrap();
    let (to, until) = if wanted.contains(&"world") {
        let made = store
            .create_world(&pack.id, "Mine", "1", false, true)
            .unwrap();
        let (_, to) = store.world_to_play(&pack.id, &made).unwrap();
        (Some(to), "logged in with entity id")
    } else {
        // Its pictures are on the graphics card, so there is a title screen.
        (None, "atlas")
    };
    let mut options = store.launch_options(&pack.id).unwrap();
    options.java = std::env::var_os("PACKYARD_JAVA").map(PathBuf::from);
    let folder = dir.path().join(".minecraft");
    let launcher = Launcher {
        folder: folder.clone(),
        java: [
            Some(folder.join("runtime")),
            std::env::var_os("JAVA_HOME").map(PathBuf::from),
        ]
        .into_iter()
        .flatten()
        .collect(),
        installed: false,
    };
    let player = Session::stand_in("Tester", "0");
    let report = |done: usize, total: usize| {
        if done.is_multiple_of(1000) || done == total {
            println!("{done} of {total}");
        }
    };
    if let Some(drivers) = std::env::var_os("PACKYARD_GL") {
        let ready = launcher.prepare(&api, &pack, &game, &options, &player, None, &report);
        let java = ready.await.unwrap().java;
        println!("{}", java.display());
        for file in fs::read_dir(drivers).unwrap().flatten() {
            fs::copy(file.path(), java.with_file_name(file.file_name())).unwrap();
        }
    }
    launcher
        .start(&api, &pack, &game, &options, &player, to.as_ref(), &report)
        .await
        .unwrap();
    assert_eq!(game::playing(), std::slice::from_ref(&pack.id));
    let again = launcher.start(&api, &pack, &game, &options, &player, None, &report);
    let again = again.await.unwrap_err().to_string();
    assert!(again.contains("running already"), "{again}");

    let log = || {
        let latest = fs::read(game.join("logs/latest.log")).unwrap_or_default();
        String::from_utf8_lossy(&latest).into_owned()
    };
    let mut found = false;
    for _ in 0..240 {
        tokio::time::sleep(Duration::from_secs(1)).await;
        found = log().contains(until);
        if found || game::process_of(&pack.id).is_none() {
            break;
        }
    }
    println!("{}", log());
    let crashes = walkdir::WalkDir::new(game.join("crash-reports"));
    for crash in crashes.into_iter().flatten() {
        println!("{}", fs::read_to_string(crash.path()).unwrap_or_default());
    }
    let _ = game::force_stop(&pack.id).await;
    assert!(found, "the log never said {until:?}");
    // The official launcher makes its own list.
    assert!(!folder.join("launcher_profiles.json").exists());
}
