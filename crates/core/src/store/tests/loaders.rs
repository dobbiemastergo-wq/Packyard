//! Forge and Quilt packs, from making one to playing it.

use super::*;

const FULL: &str = "1.21.1-52.1.0";

fn sha1(body: &[u8]) -> String {
    hex::encode(sha1::Sha1::digest(body))
}

fn zipped(files: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in files {
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file(*name, options).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

impl World {
    async fn bytes(&self, at: &str, body: Vec<u8>) {
        Mock::given(method("GET"))
            .and(path(at))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(body))
            .mount(&self.server)
            .await;
    }

    /// Quilt's server listing these versions, and having only the last one.
    pub(super) async fn quilt_builds(&self, versions: &[&str]) {
        let builds = versions
            .iter()
            .map(|v| json!({ "loader": { "version": v } }));
        let builds: Vec<Value> = builds.collect();
        self.get("/quilt/versions/loader/1.21.1", json!(builds))
            .await;
        let version = versions.last().unwrap();
        self.get(
            &format!("/quilt/versions/loader/1.21.1/{version}/profile/json"),
            json!({ "id": format!("quilt-loader-{version}-1.21.1"), "inheritsFrom": "1.21.1" }),
        )
        .await;
    }

    async fn forge_builds(&self, minecraft: &str, full: &str) {
        self.get(
            "/forge/promotions_slim.json",
            json!({ "promos": { "1.21.1-latest": "52.1.8", "1.21.1-recommended": "52.1.0" } }),
        )
        .await;
        self.get(
            "/forge/maven-metadata.json",
            json!({ minecraft: [full, format!("{full}9")] }),
        )
        .await;
    }

    async fn forge_installer(&self, full: &str, files: &[(&str, &str)]) {
        let jar = zipped(files);
        let at = format!("/forge-files/net/minecraftforge/forge/{full}/forge-{full}-installer.jar");
        // Like the real server, this has no SHA-512 for some builds.
        self.bytes(&format!("{at}.sha1"), sha1(&jar).into()).await;
        self.bytes(&at, jar).await;
    }

    /// An official launcher that has been set up.
    pub(super) fn launcher(&self) -> (PathBuf, Launcher) {
        let folder = self.dir.path().join(".minecraft");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("launcher_profiles.json"), r#"{"profiles":{}}"#).unwrap();
        (folder.clone(), Launcher::at(folder, true))
    }

    pub(super) async fn pack_for(&self, loader: Loader) -> Pack {
        let created = self.store.create(&self.api, "P", "1.21.1", loader, None);
        created.await.unwrap()
    }

    pub(super) async fn play(&self, launcher: &Launcher, pack: &Pack) -> Result<()> {
        let game = self.store.game_folder(&pack.id).unwrap();
        let options = self.store.launch_options(&pack.id)?;
        launcher.add(&self.api, pack, &game, &options).await
    }
}

fn chosen_version(folder: &Path, pack: &Pack) -> String {
    let list = fs::read(folder.join("launcher_profiles.json")).unwrap();
    let list: Value = serde_json::from_slice(&list).unwrap();
    let entry = &list["profiles"][format!("modwright-{}", pack.id)];
    entry["lastVersionId"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn makes_and_plays_a_quilt_pack() {
    let w = World::new().await;
    w.quilt_builds(&["0.30.0-beta.1", "0.29.2", "0.29.11", "0.29.10"])
        .await;
    let pack = w.pack_for(Loader::Quilt).await;
    assert_eq!(pack.loader_version, "0.29.10");
    let old = w
        .store
        .create(&w.api, "P", "1.8.9", Loader::Quilt, None)
        .await;
    let says = old.unwrap_err().to_string();
    assert_eq!(says, "Quilt doesn't support Minecraft 1.8.9");

    let id = "quilt-loader-0.29.10-1.21.1";
    let (folder, launcher) = w.launcher();
    w.play(&launcher, &pack).await.unwrap();
    assert_eq!(chosen_version(&folder, &pack), id);
    assert!(folder.join(format!("versions/{id}/{id}.json")).is_file());

    w.server.reset().await;
    w.play(&launcher, &pack)
        .await
        .expect("playing again needs no server");
    let mut other = pack.clone();
    other.loader_version = "0.29.11".into();
    let says = w.play(&launcher, &other).await.unwrap_err().to_string();
    assert!(says.contains("can't be downloaded"), "{says}");
}

#[tokio::test]
async fn gives_quilt_packs_its_own_fabric_api() {
    let w = World::new().await;
    w.quilt_builds(&["0.29.2"]).await;
    let (fabric, quilted) = ("P7dR8mSH", "qvIfYCYJ");
    w.publish(fabric, json!([])).await;
    w.publish("a", json!([needs(fabric)])).await;
    w.publish("b", json!([needs(quilted), needs(fabric)])).await;
    w.titles(&[fabric, quilted, "a", "b"]).await;
    let mods = |pack: &Pack| -> Vec<String> {
        let ids = pack.files.iter().map(|f| f.project_id.clone().unwrap());
        ids.collect()
    };

    // Newer Minecraft versions have no Quilted Fabric API.
    w.get(&format!("/project/{quilted}/version"), json!([]))
        .await;
    let pack = w.pack_for(Loader::Quilt).await;
    let added = w.add(&pack, "a").await.unwrap();
    assert_eq!(mods(&added.pack), ["a", fabric]);
    // What is there already is enough for a mod that asks for the other one.
    let added = w.add(&pack, "b").await.unwrap();
    assert_eq!(mods(&added.pack), ["a", fabric, "b"]);

    let w = World::new().await;
    w.quilt_builds(&["0.29.2"]).await;
    w.publish(fabric, json!([])).await;
    w.publish(quilted, json!([])).await;
    w.publish("a", json!([needs(fabric)])).await;
    w.titles(&[fabric, quilted, "a"]).await;
    let pack = w.pack_for(Loader::Quilt).await;
    let added = w.add(&pack, "a").await.unwrap();
    assert_eq!(mods(&added.pack), ["a", quilted]);
    assert!(w.add(&pack, fabric).await.is_err(), "it has one already");
    // Fabric packs are left alone.
    let pack = w.pack().await;
    let added = w.add(&pack, "a").await.unwrap();
    assert_eq!(mods(&added.pack), ["a", fabric]);
}

#[tokio::test]
async fn shares_forge_and_quilt_packs() {
    let w = World::new().await;
    for (key, version, loader, wanted) in [
        ("forge", "52.1.0", Loader::Forge, "52.1.0"),
        ("forge", FULL, Loader::Forge, "52.1.0"),
        ("quilt-loader", "0.29.2", Loader::Quilt, "0.29.2"),
    ] {
        let mut index = w.index(json!([]));
        index["dependencies"] = json!({ "minecraft": "1.21.1", key: version });
        let file = w.zip(&index, &[]);
        let pack = w.store.import(&w.api, &file, &quiet).await.unwrap();
        assert_eq!(
            (pack.loader, pack.loader_version.as_str()),
            (loader, wanted)
        );
        let out = w.dir.path().join("out.mrpack");
        w.store.export(&w.api, &pack.id, &out).unwrap();
        let copy = w.store.import(&w.api, &out, &quiet).await.unwrap();
        assert_eq!(
            (copy.loader, copy.loader_version.as_str()),
            (loader, wanted)
        );
    }
}

/// A stand-in for Java that "patches" the game: it writes what it was asked to
/// do to the file named by the last argument.
#[cfg(unix)]
fn fake_java(at: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let script = "#!/bin/sh\nfor to; do :; done\nmkdir -p \"$(dirname \"$to\")\"\n\
                  printf '%s ' \"$3\" \"$4\" \"$5\" > \"$to\"\necho run >> \"$0.log\"\n";
    fs::create_dir_all(at.parent().unwrap()).unwrap();
    fs::write(at, script).unwrap();
    fs::set_permissions(at, fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn installs_forge_by_running_its_tools() {
    const ID: &str = "1.21.1-forge-52.1.0";
    let w = World::new().await;
    w.forge_builds("1.21.1", FULL).await;
    let pack = w.pack_for(Loader::Forge).await;
    assert_eq!(pack.loader_version, "52.1.0", "the recommended build");

    let game = b"the game".to_vec();
    w.get(
        "/minecraft.json",
        json!({ "versions": [{ "id": "1.21.1", "url": format!("{}/1.21.1.json", w.server.uri()) }] }),
    )
    .await;
    let client = json!({ "url": format!("{}/client.jar", w.server.uri()), "sha1": sha1(&game) });
    w.get("/1.21.1.json", json!({ "downloads": { "client": client } }))
        .await;
    w.bytes("/client.jar", game).await;
    let tool = zipped(&[(
        "META-INF/MANIFEST.MF",
        "Main-Class: net.forge.tools.Pat\r\n cher\r\n",
    )]);
    let tool_download =
        json!({ "url": format!("{}/tool.jar", w.server.uri()), "sha1": sha1(&tool) });
    w.bytes("/tool.jar", tool).await;

    let made = sha1(b"net.forge.tools.Patcher --side client ");
    let profile = json!({
        "spec": 1, "minecraft": "1.21.1", "json": "/version.json",
        "data": {
            "PATCHED": { "client": "[net.forge:forge:1:client]", "server": "" },
            "PATCHED_SHA": { "client": format!("'{made}'"), "server": "" },
            "PATCHES": { "client": "/data/client.lzma", "server": "" },
        },
        "processors": [
            { "sides": ["server"], "jar": "no:such:1", "args": [] },
            {
                "jar": "net.forge:tool:1:fat", "classpath": [],
                "args": ["--side", "{SIDE}", "{PATCHES}", "{MINECRAFT_JAR}", "{PATCHED}"],
                "outputs": { "{PATCHED}": "{PATCHED_SHA}" },
            },
        ],
        "libraries": [
            { "name": "net.forge:tool:1:fat", "downloads": { "artifact": tool_download } },
            { "name": "net.forge:shim:1", "downloads": { "artifact": { "url": "", "sha1": "" } } },
        ],
    });
    w.forge_installer(
        FULL,
        &[
            ("install_profile.json", &profile.to_string()),
            ("version.json", &json!({ "id": ID }).to_string()),
            ("data/client.lzma", "patches"),
            ("maven/net/forge/shim/1/shim-1.jar", "shim"),
        ],
    )
    .await;

    let (folder, launcher) = w.launcher();
    let without = Launcher::with_java(folder.clone(), None);
    let error = w.play(&without, &pack).await.unwrap_err().to_string();
    assert!(
        error.contains("doesn't have this"),
        "Java can't be downloaded: {error}"
    );
    assert!(!folder.join(format!("versions/{ID}")).exists());
    drop(launcher);

    let java = w.dir.path().join("java/bin/java");
    fake_java(&java);
    fs::write(
        w.dir.path().join("java/release"),
        "JAVA_VERSION=\"21.0.7\"\n",
    )
    .unwrap();
    let launcher = Launcher::with_java(folder.clone(), Some(w.dir.path().join("java")));
    w.play(&launcher, &pack).await.unwrap();
    assert_eq!(chosen_version(&folder, &pack), ID);
    let library = |at: &str| fs::read_to_string(folder.join("libraries/net/forge").join(at));
    assert_eq!(library("shim/1/shim-1.jar").unwrap(), "shim");
    assert_eq!(
        library("forge/1/forge-1-client.jar").unwrap(),
        "net.forge.tools.Patcher --side client "
    );

    // Playing again uses what is there.
    w.play(&launcher, &pack).await.unwrap();
    let runs = fs::read_to_string(w.dir.path().join("java/bin/java.log")).unwrap();
    assert_eq!(runs, "run\n");
}

#[tokio::test]
async fn gets_the_java_that_minecraft_plays_with() {
    let w = World::new().await;
    let program = if cfg!(windows) {
        "bin/java.exe"
    } else {
        "bin/java"
    };
    let part = |at: &str, body: &[u8]| json!({ "url": format!("{}{at}", w.server.uri()), "sha1": sha1(body) });
    let list = json!({ "files": {
        "bin": { "type": "directory" },
        program: { "type": "file", "downloads": { "raw": part("/program", b"java") } },
        "release": { "type": "file", "downloads": { "raw": part("/release", b"JAVA_VERSION=\"21.0.7\"") } },
    } })
    .to_string();
    let offered = |sha1_of: &[u8]| {
        json!({ "windows-x64": {
            "java-runtime-delta": [{ "manifest": part("/list.json", sha1_of) }],
            "java-runtime-epsilon": [],
        } })
    };
    w.get("/java.json", offered(list.as_bytes())).await;
    w.bytes("/list.json", list.clone().into()).await;
    w.bytes("/release", b"JAVA_VERSION=\"21.0.7\"".to_vec())
        .await;
    let to = w.dir.path().join("java");
    assert!(
        w.api.download_java("1.21.1", &to).await.is_err(),
        "a part is missing"
    );
    w.bytes("/program", b"java".to_vec()).await;
    let java = w.api.download_java("1.21.1", &to).await.unwrap();
    assert_eq!(java, to.join(program));
    assert_eq!(fs::read(&java).unwrap(), b"java");
    // Only a Java that is new enough is used, and otherwise the right one is downloaded.
    let says = w
        .api
        .download_java("26.1", &to)
        .await
        .unwrap_err()
        .to_string();
    assert!(
        says.contains("couldn't find Java for Minecraft 26.1"),
        "{says}"
    );

    w.server.reset().await;
    w.get("/java.json", offered(b"other")).await;
    w.bytes("/list.json", list.into()).await;
    let says = w.api.download_java("1.21.1", &w.dir.path().join("b")).await;
    assert!(says.unwrap_err().to_string().contains("damaged"));
}

/// Mojang's real one, for every Java that Minecraft has needed.
#[tokio::test]
#[ignore = "needs the internet"]
async fn live_downloads_java() {
    let api = Api::new(Endpoints::default()).unwrap();
    for minecraft in ["1.12.2", "1.17.1", "1.20.1", "1.21.1", "26.1"] {
        let dir = TempDir::new().unwrap();
        let java = api.download_java(minecraft, dir.path()).await.unwrap();
        let found = crate::Java::at(&java);
        assert_eq!(found.major, crate::java::needed(minecraft), "{minecraft}");
        if cfg!(windows) {
            let ran = std::process::Command::new(&java).arg("-version").output();
            assert!(ran.unwrap().status.success(), "{minecraft}");
        }
        println!("Java {} for {minecraft}", found.version);
    }
}

#[tokio::test]
async fn installs_old_forge_versions_too() {
    let w = World::new().await;
    let full = "1.7.10-10.13.4.1614-1.7.10";
    w.forge_builds("1.7.10", full).await;
    let id = "1.7.10-Forge10.13.4.1614-1.7.10";
    let profile = json!({
        "install": {
            "path": format!("net.minecraftforge:forge:{full}"),
            "filePath": "universal.jar", "minecraft": "1.7.10",
        },
        "versionInfo": { "id": id, "libraries": [
            { "name": "a:b:1", "url": "http://files.minecraftforge.net/maven/" },
            { "name": "c:d:1" },
        ] },
    });
    let files = [
        ("install_profile.json", &*profile.to_string()),
        ("universal.jar", "forge"),
    ];
    w.forge_installer(full, &files).await;

    let mut index = w.index(json!([]));
    index["dependencies"] = json!({ "minecraft": "1.7.10", "forge": "10.13.4.1614" });
    let file = w.zip(&index, &[]);
    let pack = w.store.import(&w.api, &file, &quiet).await.unwrap();
    let (folder, launcher) = w.launcher();
    w.play(&launcher, &pack).await.unwrap();
    assert_eq!(chosen_version(&folder, &pack), id);
    let jar = format!("libraries/net/minecraftforge/forge/{full}/forge-{full}.jar");
    assert_eq!(fs::read_to_string(folder.join(jar)).unwrap(), "forge");
    let version = fs::read(folder.join(format!("versions/{id}/{id}.json"))).unwrap();
    let version: Value = serde_json::from_slice(&version).unwrap();
    assert_eq!(version["inheritsFrom"], "1.7.10");
    let moved = format!("{}/forge-files/", w.server.uri());
    assert_eq!(version["libraries"][0]["url"], moved);
}

#[tokio::test]
async fn refuses_a_forge_that_is_damaged_or_does_not_exist() {
    let w = World::new().await;
    w.forge_builds("1.21.1", FULL).await;
    let mut pack = w.pack_for(Loader::Forge).await;
    let (folder, launcher) = w.launcher();
    let at = format!("/forge-files/net/minecraftforge/forge/{FULL}/forge-{FULL}-installer.jar");
    w.bytes(&format!("{at}.sha512"), b"00".to_vec()).await;
    w.bytes(&at, b"half a jar".to_vec()).await;
    let error = w.play(&launcher, &pack).await.unwrap_err().to_string();
    assert!(error.contains("damaged"), "{error}");
    for (version, says) in [("1.2.3", "doesn't exist"), ("../../x", "Unsafe file name")] {
        pack.loader_version = version.into();
        let error = w.play(&launcher, &pack).await.unwrap_err().to_string();
        assert!(error.contains(says), "{error}");
    }
    assert!(!folder.join("versions").exists());
}

#[tokio::test]
async fn installs_the_first_neoforge_like_forge() {
    let w = World::new().await;
    w.get(
        "/versions/releases/net/neoforged/forge",
        json!({ "versions": ["1.20.1-47.1.79", "47.1.82", "1.20.1-47.1.106"] }),
    )
    .await;
    let id = "1.20.1-forge-47.1.106";
    let profile = json!({ "spec": 1, "minecraft": "1.20.1", "json": "/version.json" });
    let jar = zipped(&[
        ("install_profile.json", &profile.to_string()),
        ("version.json", &json!({ "id": id }).to_string()),
    ]);
    let at = "/net/neoforged/forge/1.20.1-47.1.106/forge-1.20.1-47.1.106-installer.jar";
    w.bytes(&format!("{at}.sha1"), sha1(&jar).into()).await;
    w.bytes(at, jar).await;

    let created = w
        .store
        .create(&w.api, "P", "1.20.1", Loader::NeoForge, None);
    let mut pack = created.await.unwrap();
    assert_eq!(pack.loader_version, "47.1.106");
    let (folder, launcher) = w.launcher();
    // Some packs write the Minecraft version in front.
    for version in ["47.1.106", "1.20.1-47.1.106"] {
        pack.loader_version = version.into();
        w.play(&launcher, &pack).await.unwrap();
        assert_eq!(chosen_version(&folder, &pack), id);
    }
}

type Try<'a> = (Loader, &'a str, Option<&'static str>);

/// The newest Minecraft version a loader supports.
const NEWEST: &str = "newest";

#[tokio::test]
#[ignore = "needs the internet"]
async fn live_install_quilt() {
    let tries = [
        (Loader::Quilt, "1.20.1", Some("Mod Menu")),
        (Loader::Quilt, "1.21.1", Some("Mod Menu")),
        (Loader::Quilt, NEWEST, None),
    ];
    live_install(&tries).await;
}

#[tokio::test]
#[ignore = "needs the internet"]
async fn live_install_forge() {
    live_install(&[(Loader::Forge, "1.20.1", Some("Jade"))]).await;
}

#[tokio::test]
#[ignore = "needs the internet"]
async fn live_install_newer_forge() {
    live_install(&[(Loader::Forge, "1.21.1", None)]).await;
}

#[tokio::test]
#[ignore = "needs the internet"]
async fn live_install_newest_forge() {
    live_install(&[(Loader::Forge, NEWEST, None)]).await;
}

#[tokio::test]
#[ignore = "needs the internet"]
async fn live_install_first_neoforge() {
    live_install(&[(Loader::NeoForge, "1.20.1", None)]).await;
}

#[tokio::test]
#[ignore = "needs the internet"]
async fn live_install_old_forge() {
    let old = ["1.7.10", "1.12.2", "1.16.5"];
    live_install(&old.map(|minecraft| (Loader::Forge, minecraft, None))).await;
}

/// The official launcher has to know a snapshot by the same name.
#[tokio::test]
#[ignore = "needs the internet"]
async fn live_install_snapshots() {
    let api = Api::new(Endpoints::default()).unwrap();
    let all = api.minecraft_snapshots_too().await.unwrap();
    for release in api.minecraft_versions().await.unwrap() {
        assert!(all.contains(&release), "{release}");
    }
    let mut newest = None;
    for minecraft in all.iter().filter(|v| crate::minecraft::is_snapshot(v)) {
        if api.loader_version(Loader::Fabric, minecraft).await.is_ok() {
            newest = Some(minecraft.as_str());
            break;
        }
    }
    let newest = newest.unwrap();
    live_install(&[
        (Loader::Fabric, newest, None),
        (Loader::Fabric, "25w15a", None),
    ])
    .await;
}

/// Installs real versions in the official launcher's folder, and checks that the
/// launcher can get the rest.
async fn live_install(tries: &[Try<'_>]) {
    let dir = TempDir::new().unwrap();
    let api = Api::new(Endpoints::default()).unwrap();
    let store = Store::open(dir.path().join("packs")).unwrap();
    let folder = dir.path().join(".minecraft");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("launcher_profiles.json"), r#"{"profiles":{}}"#).unwrap();
    let launcher = Launcher::at(folder.clone(), true);
    let http = reqwest::Client::new();

    for &(loader, minecraft, wanted) in tries {
        let mut minecraft = minecraft.to_owned();
        if minecraft == NEWEST {
            for version in api.minecraft_versions().await.unwrap() {
                if api.loader_version(loader, &version).await.is_ok() {
                    minecraft = version;
                    break;
                }
            }
        }
        let mut pack = store
            .create(&api, "Live", &minecraft, loader, None)
            .await
            .unwrap();
        println!("{} {} for {minecraft}", loader.name(), pack.loader_version);
        if let Some(wanted) = wanted {
            let page = api
                .search(Kind::Mod, wanted, &minecraft, loader, 0)
                .await
                .unwrap();
            let mut hits = page.hits.iter();
            let hit = hits.find(|h| h.title.starts_with(wanted)).unwrap();
            let added = store.add(&api, &pack.id, Kind::Mod, &hit.project_id, false, &quiet);
            let added = added.await.unwrap();
            println!("  added {} and {:?}", hit.title, added.also_added);
            let out = dir.path().join("live.mrpack");
            store.export(&api, &pack.id, &out).unwrap();
            pack = store.import(&api, &out, &quiet).await.unwrap();
            assert_eq!(pack.files.len(), added.pack.files.len());
        }
        let game = store.game_folder(&pack.id).unwrap();
        let options = store.launch_options(&pack.id).unwrap();
        launcher.add(&api, &pack, &game, &options).await.unwrap();
        let id = chosen_version(&folder, &pack);
        let version = fs::read(folder.join(format!("versions/{id}/{id}.json"))).unwrap();
        let version: Value = serde_json::from_slice(&version).unwrap();
        assert_eq!(version["inheritsFrom"], *minecraft);
        // The launcher must be able to get everything that isn't there yet.
        let mut checked = 0;
        for library in version["libraries"].as_array().unwrap() {
            let name = library["name"].as_str().unwrap();
            let parts: Vec<&str> = name.split('@').next().unwrap().split(':').collect();
            let file = format!("{}-{}", parts[1], parts[2..].join("-"));
            let at = format!(
                "{}/{}/{}/{file}.jar",
                parts[0].replace('.', "/"),
                parts[1],
                parts[2]
            );
            if folder.join("libraries").join(&at).is_file() {
                continue;
            }
            let artifact = &library["downloads"]["artifact"];
            let url = match (artifact["url"].as_str(), library["url"].as_str()) {
                (Some(url), _) => url.to_owned(),
                (None, Some(base)) => format!("{base}{at}"),
                (None, None) => format!("https://libraries.minecraft.net/{at}"),
            };
            assert!(!url.is_empty(), "{name} is missing");
            let status = http.head(&url).send().await.unwrap().status();
            assert!(status.is_success(), "{name}: {status} for {url}");
            checked += 1;
        }
        println!("  the launcher would start {id} and get {checked} more files");
    }
}

#[tokio::test]
async fn lists_snapshots_only_when_asked() {
    let w = World::new().await;
    let version = |id: &str, kind: &str| json!({ "id": id, "type": kind, "url": "" });
    let all = [
        version("26.4-snapshot-1", "snapshot"),
        version("26.3", "release"),
        version("24w14potato", "snapshot"),
        version("1.0", "release"),
        version("b1.8", "old_beta"),
    ];
    w.get("/minecraft.json", json!({ "versions": all })).await;
    let versions = w.api.minecraft_snapshots_too().await.unwrap();
    assert_eq!(versions, ["26.4-snapshot-1", "26.3", "1.0"]);
}

#[tokio::test]
async fn makes_a_pack_with_the_loader_version_that_was_picked() {
    let w = World::new().await;
    w.quilt_builds(&["0.29.2", "0.30.0-beta.1", "0.29.10"])
        .await;
    let all = w
        .api
        .loader_versions(Loader::Quilt, "1.21.1")
        .await
        .unwrap();
    assert_eq!(all, ["0.29.10", "0.29.2", "0.30.0-beta.1"]);

    let make = |version| {
        w.store
            .create(&w.api, "P", "1.21.1", Loader::Quilt, Some(version))
    };
    // Only this one has a profile on the server.
    assert_eq!(make("0.29.10").await.unwrap().loader_version, "0.29.10");
    let says = make("0.29.2").await.unwrap_err().to_string();
    assert!(says.contains("can't be downloaded"), "{says}");
    let says = make("9.9.9").await.unwrap_err().to_string();
    assert_eq!(says, "Quilt 9.9.9 isn't made for Minecraft 1.21.1");
}

#[tokio::test]
async fn lists_every_forge_build_newest_first() {
    let w = World::new().await;
    let builds = ["1.7.10-10.13.4.1558-1.7.10", "1.7.10-10.13.4.1614-1.7.10"];
    w.get("/forge/maven-metadata.json", json!({ "1.7.10": builds }))
        .await;
    let all = w
        .api
        .loader_versions(Loader::Forge, "1.7.10")
        .await
        .unwrap();
    assert_eq!(all, ["10.13.4.1614", "10.13.4.1558"]);
    let none = w.api.loader_versions(Loader::Forge, "1.2.3").await.unwrap();
    assert!(none.is_empty());
}

#[tokio::test]
async fn lists_the_april_fools_versions() {
    let w = World::new().await;
    let version = |id: &str, kind: &str, day: &str| {
        let time = format!("{day}T12:00:00+00:00");
        json!({ "id": id, "type": kind, "releaseTime": time })
    };
    let all = [
        version("26.1.1", "release", "2026-04-01"),
        version("26w14a", "snapshot", "2026-04-01"),
        version("22w13a", "snapshot", "2022-03-31"),
        version("3D Shareware v1.34", "snapshot", "2019-04-01"),
        version("1.RV-Pre1", "snapshot", "2016-03-31"),
    ];
    w.get("/minecraft.json", json!({ "versions": all })).await;
    let jokes = w.api.april_fools_versions().await.unwrap();
    assert_eq!(jokes, ["26w14a", "3D Shareware v1.34", "1.RV-Pre1"]);
}
