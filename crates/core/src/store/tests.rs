use std::{
    io::Write,
    sync::atomic::{AtomicUsize, Ordering},
};

use serde_json::{Value, json};
use sha2::{Digest, Sha512};
use tempfile::TempDir;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path, query_param},
};

use super::*;
use crate::{Endpoints, Kind, Launcher, Wanted};

mod adding;
mod area;
mod bring_over;
mod by_hand;
mod changing_worlds;
mod choosing;
mod contents;
mod crashed;
mod culprit;
mod dependencies;
mod downloads;
mod exporting;
mod faster;
mod favourites;
mod game_settings;
mod help_file;
mod history;
mod importing;
mod key_clashes;
mod land;
mod library;
mod loaders;
mod mod_settings;
mod modpacks;
mod moving;
mod once;
mod origin;
mod pages;
mod playing_backups;
mod ports;
mod real_game;
mod repairing;
mod server_pack;
mod servers;
mod settings;
mod share;
mod shared_settings;
mod shared_stress;
mod shared_versions;
mod starting;
mod storage;
mod trying;
pub(super) mod updates;
mod whole;
mod working;
mod world_safety;
mod worlds;

struct World {
    server: MockServer,
    api: Api,
    store: Store,
    dir: TempDir,
}

fn quiet(_: usize, _: usize) {}

/// Held by tests that start something like a game, and by those that need that no
/// game is running on the whole PC.
static GAMES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

impl World {
    async fn new() -> Self {
        let server = MockServer::start().await;
        let api = Api::new(Endpoints {
            modrinth: server.uri(),
            modrinth_v3: format!("{}/v3", server.uri()),
            fabric: server.uri(),
            neoforge: server.uri(),
            neoforge_files: server.uri(),
            forge: format!("{}/forge", server.uri()),
            forge_files: format!("{}/forge-files", server.uri()),
            quilt: format!("{}/quilt", server.uri()),
            minecraft: format!("{}/minecraft.json", server.uri()),
            java: format!("{}/java.json", server.uri()),
            libraries: format!("{}/libraries", server.uri()),
            assets: format!("{}/assets", server.uri()),
            download_hosts: vec!["127.0.0.1".into()],
            allow_http: true,
        })
        .unwrap();
        let dir = TempDir::new().unwrap();
        let store = Store::open(dir.path().join("packs")).unwrap();
        let world = Self {
            server,
            api,
            store,
            dir,
        };
        world
            .get(
                "/versions/loader/1.21.1",
                json!([
                    { "loader": { "version": "0.17.0-beta", "stable": false } },
                    { "loader": { "version": "0.16.14", "stable": true } },
                ]),
            )
            .await;
        world
    }

    async fn get(&self, at: &str, body: Value) {
        Mock::given(method("GET"))
            .and(path(at))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&self.server)
            .await;
    }

    fn version(&self, project: &str, deps: Value) -> Value {
        let body = format!("jar of {project}");
        json!({
            "id": format!("{project}-v1"), "project_id": project, "version_number": "1.0",
            "version_type": "release", "date_published": "2026-01-01T00:00:00Z",
            "game_versions": ["1.21.1"], "loaders": ["fabric"], "dependencies": deps,
            "files": [{
                "url": format!("{}/files/{project}.jar", self.server.uri()),
                "filename": format!("{project}.jar"), "primary": true, "size": body.len(),
                "hashes": { "sha1": "", "sha512": hex::encode(Sha512::digest(&body)) },
            }],
        })
    }

    /// Publishes a mod with one version on the fake Modrinth.
    async fn publish(&self, project: &str, deps: Value) {
        let version = self.version(project, deps);
        self.get(&format!("/version/{project}-v1"), version.clone())
            .await;
        self.get(&format!("/project/{project}/version"), json!([version]))
            .await;
        Mock::given(path(format!("/files/{project}.jar")))
            .respond_with(ResponseTemplate::new(200).set_body_string(format!("jar of {project}")))
            .mount(&self.server)
            .await;
    }

    async fn titles(&self, ids: &[&str]) {
        let all: Vec<Value> = ids
            .iter()
            .map(|id| json!({ "id": id, "title": id.to_uppercase(), "icon_url": null }))
            .collect();
        self.get("/projects", json!(all)).await;
    }

    async fn pack(&self) -> Pack {
        self.store
            .create(&self.api, " My pack ", "1.21.1", Loader::Fabric, None)
            .await
            .unwrap()
    }

    async fn add(&self, pack: &Pack, project: &str) -> Result<AddOutcome> {
        self.store
            .add(&self.api, &pack.id, Kind::Mod, project, false, &quiet)
            .await
    }

    fn file(&self, pack: &Pack, relative: &str) -> PathBuf {
        self.dir
            .path()
            .join("packs")
            .join(&pack.id)
            .join("files")
            .join(relative)
    }

    /// Nothing half-finished may be left behind.
    fn assert_tidy(&self) {
        let left: Vec<_> = fs::read_dir(self.dir.path().join("packs"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .filter(|n| n.to_string_lossy().starts_with('.'))
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }

    fn zip(&self, index: &Value, extra: &[(&str, &str)]) -> PathBuf {
        let index = index.to_string();
        let mut all = vec![("modrinth.index.json", index.as_bytes())];
        all.extend(extra.iter().map(|(name, body)| (*name, body.as_bytes())));
        self.zip_of("in.mrpack", &all)
    }

    fn zip_of(&self, name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let at = self.dir.path().join(name);
        let mut zip = zip::ZipWriter::new(fs::File::create(&at).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        for (name, body) in files {
            zip.start_file(*name, options).unwrap();
            zip.write_all(body).unwrap();
        }
        zip.finish().unwrap();
        at
    }

    fn index(&self, files: Value) -> Value {
        json!({
            "formatVersion": 1, "game": "minecraft", "versionId": "2.3", "name": "Imported",
            "dependencies": { "minecraft": "1.21.1", "fabric-loader": "0.16.14" }, "files": files,
        })
    }

    fn index_file(&self, project: &str, at: &str) -> Value {
        let v = self.version(project, json!([]));
        let f = &v["files"][0];
        json!({ "path": at, "hashes": f["hashes"], "downloads": [f["url"]], "fileSize": f["size"] })
    }
}

fn needs(project: &str) -> Value {
    json!({ "project_id": project, "version_id": null, "dependency_type": "required" })
}

#[tokio::test]
async fn creates_lists_and_deletes() {
    let w = World::new().await;
    let pack = w.pack().await;
    assert_eq!(
        (pack.name.as_str(), pack.loader_version.as_str()),
        ("My pack", "0.16.14")
    );
    assert_eq!(w.store.list().unwrap().packs, std::slice::from_ref(&pack));
    w.store.delete(&pack.id).unwrap();
    assert!(w.store.list().unwrap().packs.is_empty());
    assert!(w.store.get("../../etc").is_err());
    w.assert_tidy();
}

#[tokio::test]
async fn reports_damaged_packs_instead_of_hiding_them() {
    let w = World::new().await;
    let pack = w.pack().await;
    fs::write(
        w.dir.path().join("packs").join(&pack.id).join("pack.json"),
        "{",
    )
    .unwrap();
    let list = w.store.list().unwrap();
    assert!(list.packs.is_empty());
    assert_eq!(list.unreadable, [pack.id]);
}

#[tokio::test]
async fn adds_everything_a_mod_needs() {
    let w = World::new().await;
    // a needs b by exact version, b needs c, and c needs a again.
    w.publish(
        "a",
        json!([{ "project_id": null, "version_id": "b-v1", "dependency_type": "required" }]),
    )
    .await;
    w.publish("b", json!([needs("c")])).await;
    w.publish("c", json!([needs("a")])).await;
    w.titles(&["a", "b", "c"]).await;
    let pack = w.pack().await;

    let steps = AtomicUsize::new(0);
    let count = |_, _| {
        steps.fetch_add(1, Ordering::Relaxed);
    };
    let outcome = w
        .store
        .add(&w.api, &pack.id, Kind::Mod, "a", false, &count)
        .await
        .unwrap();

    assert_eq!(outcome.also_added, ["B", "C"]);
    assert_eq!(steps.into_inner(), 4);
    assert_eq!(
        fs::read_to_string(w.file(&pack, "mods/c.jar")).unwrap(),
        "jar of c"
    );
    assert_eq!(w.store.get(&pack.id).unwrap(), outcome.pack);
    assert!(
        w.add(&pack, "a").await.is_err(),
        "adding it twice is refused"
    );
    w.assert_tidy();

    let pack = w.store.remove_file(&pack.id, "mods/a.jar").unwrap();
    assert_eq!(pack.files.len(), 2);
    assert!(!w.file(&pack, "mods/a.jar").exists());
}

#[tokio::test]
async fn refuses_mods_that_clash_either_way_round() {
    let w = World::new().await;
    let hates_x =
        json!([{ "project_id": "x", "version_id": null, "dependency_type": "incompatible" }]);
    w.publish("x", json!([])).await;
    w.publish("y", hates_x).await;
    w.titles(&["x", "y"]).await;
    for (first, second) in [("x", "y"), ("y", "x")] {
        let pack = w.pack().await;
        w.add(&pack, first).await.unwrap();
        let error = w.add(&pack, second).await.unwrap_err().to_string();
        assert_eq!(error, "Y says it doesn't work with X, so nothing was added");
        assert_eq!(w.store.get(&pack.id).unwrap().files.len(), 1);
    }
}

#[tokio::test]
async fn explains_a_missing_requirement_and_adds_nothing() {
    let w = World::new().await;
    w.publish("a", json!([needs("gone")])).await;
    w.get("/project/gone/version", json!([])).await;
    w.titles(&["a", "gone"]).await;
    let pack = w.pack().await;
    let error = w.add(&pack, "a").await.unwrap_err().to_string();
    assert_eq!(
        error,
        "A needs GONE, which has no version for Fabric 1.21.1"
    );
    assert!(!w.file(&pack, "mods/a.jar").exists());
}

#[tokio::test]
async fn refuses_a_download_with_the_wrong_contents() {
    let w = World::new().await;
    Mock::given(path("/files/a.jar"))
        .respond_with(ResponseTemplate::new(200).set_body_string("JAR OF A"))
        .mount(&w.server)
        .await;
    w.publish("a", json!([])).await;
    w.titles(&["a"]).await;
    let pack = w.pack().await;
    let error = w.add(&pack, "a").await.unwrap_err().to_string();
    assert!(error.contains("damaged"), "{error}");
    assert!(!w.file(&pack, "mods/a.jar").exists());
    w.assert_tidy();
}

/// Gives these answers one by one, and hangs up after each.
fn answer(answers: Vec<&'static str>) -> String {
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for answer in answers {
            let (mut client, _) = server.accept().unwrap();
            let _ = std::io::Read::read(&mut client, &mut [0; 4096]);
            client.write_all(answer.as_bytes()).unwrap();
        }
    });
    address
}

const HALF: &str = "HTTP/1.1 200 OK\r\ncontent-length: 8\r\nconnection: close\r\n\r\njar";
const WHOLE: &str = "HTTP/1.1 200 OK\r\ncontent-length: 8\r\nconnection: close\r\n\r\njar of a";

#[tokio::test]
async fn starts_a_download_over_when_the_connection_is_lost() {
    let w = World::new().await;
    w.publish("a", json!([])).await;
    w.titles(&["a"]).await;
    let pack = w.pack().await;
    let mut file = w.add(&pack, "a").await.unwrap().pack.files.remove(0);
    let to = w.dir.path().join("a.jar");

    file.url = answer(vec![HALF, HALF, WHOLE]);
    w.api.download(&file, &to).await.unwrap();
    assert_eq!(fs::read_to_string(&to).unwrap(), "jar of a");
    let body = w.api.fetch(w.api.http.get(answer(vec![HALF, WHOLE])));
    assert_eq!(body.await.unwrap(), b"jar of a");

    file.url = answer(vec![HALF; 3]);
    let error = w.api.download(&file, &to).await.unwrap_err().to_string();
    assert!(error.contains("lost halfway"), "{error}");
}

#[tokio::test]
async fn only_blames_the_internet_when_that_can_be_it() {
    let w = World::new().await;
    for (at, status, body) in [("/broken", 500, "{}"), ("/odd", 200, "<html>")] {
        Mock::given(path(at))
            .respond_with(ResponseTemplate::new(status).set_body_string(body))
            .mount(&w.server)
            .await;
    }
    let here = w.server.uri();
    for (url, says) in [
        (format!("{here}/gone"), "doesn't have this"),
        (format!("{here}/broken"), "a problem of its own"),
        (format!("{here}/odd"), "couldn't be understood"),
        ("http://127.0.0.1:1/".into(), "Check your internet"),
    ] {
        let error = w.api.get::<Value>(url, &[]).await.unwrap_err().to_string();
        assert!(error.contains(says), "{error}");
    }
}

#[tokio::test]
async fn leaves_a_pack_alone_while_its_game_runs() {
    let _turn = GAMES.lock().await;
    let w = World::new().await;
    w.publish("a", json!([])).await;
    w.publish("b", json!([])).await;
    w.titles(&["a", "b"]).await;
    let pack = w.pack().await;
    let pack = w.add(&pack, "a").await.unwrap().pack;
    // A resource pack, listed by hand.
    let mut look = pack.files[0].clone();
    look.path = "resourcepacks/r.zip".into();
    fs::create_dir_all(w.file(&pack, "resourcepacks")).unwrap();
    fs::write(w.file(&pack, &look.path), "r").unwrap();
    let mut pack = pack;
    pack.files.push(look);
    let listed = w.dir.path().join("packs").join(&pack.id).join("pack.json");
    fs::write(listed, serde_json::to_vec(&pack).unwrap()).unwrap();
    let pack = w.store.get(&pack.id).unwrap();

    // Stands in for the game: it waits, with a game folder on its command line.
    let (shell, args): (_, &[&str]) = if cfg!(windows) {
        ("cmd", &["/k", "rem", "--gameDir"])
    } else {
        ("sh", &["-c", "read wait; true", "sh", "--gameDir"])
    };
    let mut game = std::process::Command::new(shell)
        .args(args)
        .arg(w.store.game_folder(&pack.id).unwrap())
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    while !crate::playing().contains(&pack.id) {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let refused = [
        w.store.delete(&pack.id).unwrap_err(),
        w.store.remove_file(&pack.id, "mods/a.jar").unwrap_err(),
        w.add(&pack, "b").await.unwrap_err(),
    ];
    for error in refused {
        assert!(error.to_string().contains("Close Minecraft first"));
    }
    assert_eq!(w.store.get(&pack.id).unwrap(), pack);
    assert!(w.file(&pack, "mods/a.jar").exists());

    // Resource packs and shaders aren't needed to run, so those can change.
    let look = "resourcepacks/r.zip".to_owned();
    let on = std::slice::from_ref(&look);
    w.store.switch(&pack.id, on, true).unwrap();
    w.store.switch(&pack.id, on, false).unwrap();
    assert!(w.file(&pack, "resourcepacks/r.zip.disabled").exists());
    let off = "resourcepacks/r.zip.disabled".to_owned();
    w.store.switch(&pack.id, &[off], true).unwrap();
    w.store
        .remove_file(&pack.id, "resourcepacks/r.zip")
        .unwrap();
    assert!(!w.file(&pack, "resourcepacks/r.zip").exists());

    game.kill().unwrap();
    game.wait().unwrap();
    w.store.delete(&pack.id).unwrap();
}

#[tokio::test]
async fn prefers_releases_over_newer_betas() {
    let w = World::new().await;
    let mut beta = w.version("a", json!([]));
    beta["version_type"] = json!("beta");
    beta["date_published"] = json!("2026-06-01T00:00:00Z");
    beta["id"] = json!("a-beta");
    w.get(
        "/project/a/version",
        json!([beta, w.version("a", json!([]))]),
    )
    .await;
    let best = w
        .api
        .best_version("a", "1.21.1", &["fabric"])
        .await
        .unwrap();
    assert_eq!(best.unwrap().id, "a-v1");
}

#[tokio::test]
async fn searches_for_the_packs_version_and_loader() {
    let w = World::new().await;
    Mock::given(path("/search"))
        .and(query_param("query", "sodium"))
        .and(query_param(
            "facets",
            r#"[["project_type:mod"],["versions:1.21.1"],["categories:quilt","categories:fabric"]]"#,
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({ "hits": [], "offset": 0, "limit": 20, "total_hits": 0 }),
        ))
        .expect(1)
        .mount(&w.server)
        .await;
    w.api
        .search(Kind::Mod, "sodium", "1.21.1", Loader::Quilt, 0)
        .await
        .unwrap();
}

#[tokio::test]
async fn survives_an_export_and_import() {
    let w = World::new().await;
    w.publish("a", json!([])).await;
    w.publish("b", json!([])).await;
    w.titles(&["a", "b"]).await;
    let pack = w.pack().await;
    w.add(&pack, "a").await.unwrap();
    w.add(&pack, "b").await.unwrap();
    // One mod is edited by hand, there is a setting to share, and a private world.
    fs::write(w.file(&pack, "mods/b.jar"), "patched").unwrap();
    for (at, body) in [
        ("config/a.toml", "x = 1"),
        ("saves/World/level.dat", "private"),
    ] {
        fs::create_dir_all(w.file(&pack, at).parent().unwrap()).unwrap();
        fs::write(w.file(&pack, at), body).unwrap();
    }
    let version = w.version("a", json!([]));
    let hash = version["files"][0]["hashes"]["sha512"]
        .as_str()
        .unwrap()
        .to_owned();
    Mock::given(method("POST"))
        .and(path("/version_files"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ hash: version })))
        .mount(&w.server)
        .await;

    let out = w.dir.path().join("out.mrpack");
    w.store.export(&w.api, &pack.id, &out).unwrap();
    let copy = w.store.import(&w.api, &out, &quiet).await.unwrap();

    assert_ne!(copy.id, pack.id);
    assert_eq!(
        (copy.name.as_str(), copy.loader),
        ("My pack", Loader::Fabric)
    );
    let titles: Vec<_> = copy.files.iter().map(|f| f.title.as_str()).collect();
    assert_eq!(titles, ["A", "b.jar"]);
    let read = |at| fs::read_to_string(w.file(&copy, at)).ok();
    assert_eq!(read("mods/a.jar").as_deref(), Some("jar of a"));
    assert_eq!(read("mods/b.jar").as_deref(), Some("patched"));
    assert_eq!(read("config/a.toml").as_deref(), Some("x = 1"));
    assert_eq!(read("saves/World/level.dat"), None);
    w.assert_tidy();
}

#[tokio::test]
async fn import_works_when_mods_cannot_be_identified() {
    let w = World::new().await;
    w.publish("a", json!([])).await;
    let mut server_only = w.index_file("b", "mods/b.jar");
    server_only["env"] = json!({ "client": "unsupported", "server": "required" });
    let index = w.index(json!([w.index_file("a", "mods/a.jar"), server_only]));
    let file = w.zip(
        &index,
        &[
            ("overrides/options.txt", "old"),
            ("client-overrides/options.txt", "new"),
            ("server-overrides/server.txt", "no"),
        ],
    );
    let pack = w.store.import(&w.api, &file, &quiet).await.unwrap();
    assert_eq!(pack.version, "2.3");
    assert_eq!(
        pack.files
            .iter()
            .map(|f| f.title.as_str())
            .collect::<Vec<_>>(),
        ["a.jar"]
    );
    assert_eq!(
        fs::read_to_string(w.file(&pack, "options.txt")).unwrap(),
        "new"
    );
    assert!(!w.file(&pack, "server.txt").exists());
}

#[tokio::test]
async fn refuses_harmful_packs_and_leaves_nothing_behind() {
    let w = World::new().await;
    w.publish("a", json!([])).await;
    let mut elsewhere = w.index_file("a", "mods/a.jar");
    elsewhere["downloads"] = json!(["https://evil.example/a.jar"]);
    let good = w.index_file("a", "mods/a.jar");
    let cases = [
        (json!([w.index_file("a", "../../evil.jar")]), "overrides/x"),
        (json!([elsewhere]), "overrides/x"),
        (
            json!([good.clone(), w.index_file("a", "mods/A.jar")]),
            "overrides/x",
        ),
        (json!([good]), "overrides/../../evil.txt"),
    ];
    for (files, extra) in cases {
        let file = w.zip(&w.index(files.clone()), &[(extra, "evil")]);
        assert!(
            w.store.import(&w.api, &file, &quiet).await.is_err(),
            "{files} {extra}"
        );
        assert!(w.store.list().unwrap().packs.is_empty());
        w.assert_tidy();
    }
    fs::write(w.dir.path().join("not.mrpack"), "hello").unwrap();
    let not = w.dir.path().join("not.mrpack");
    assert!(w.store.import(&w.api, &not, &quiet).await.is_err());
}

#[tokio::test]
async fn hands_a_pack_to_the_official_launcher() {
    let w = World::new().await;
    let pack = w.pack().await;
    let game = w.store.game_folder(&pack.id).unwrap();
    let id = "fabric-loader-0.16.14-1.21.1";
    w.get(
        "/versions/loader/1.21.1/0.16.14/profile/json",
        json!({ "id": id, "inheritsFrom": "1.21.1" }),
    )
    .await;
    let folder = w.dir.path().join(".minecraft");
    fs::create_dir(&folder).unwrap();
    for (installed, says) in [(false, "isn't installed"), (true, "hasn't been set up")] {
        let launcher = Launcher::at(folder.clone(), installed);
        let error = launcher
            .add(
                &w.api,
                &pack,
                &game,
                &w.store.launch_options(&pack.id).unwrap(),
            )
            .await
            .unwrap_err();
        assert!(error.to_string().contains(says), "{error}");
    }
    let launcher = Launcher::at(folder.clone(), true);

    let list = folder.join("launcher_profiles_microsoft_store.json");
    let before = json!({ "profiles": { "mine": { "name": "Mine" } }, "settings": { "a": 1 } });
    fs::write(&list, before.to_string()).unwrap();
    let read = || -> Value { serde_json::from_slice(&fs::read(&list).unwrap()).unwrap() };

    launcher
        .add(
            &w.api,
            &pack,
            &game,
            &w.store.launch_options(&pack.id).unwrap(),
        )
        .await
        .unwrap();
    let key = format!("modwright-{}", pack.id);
    let mut edited = read();
    let profile = &mut edited["profiles"][&key];
    assert_eq!(profile["name"], "My pack");
    assert_eq!(profile["lastVersionId"], id);
    assert_eq!(profile["gameDir"], json!(game));
    assert!(folder.join(format!("versions/{id}/{id}.json")).is_file());

    // What the player changed in the launcher survives playing again.
    profile["javaArgs"] = json!("-Xmx8G");
    fs::write(&list, edited.to_string()).unwrap();
    launcher
        .add(
            &w.api,
            &pack,
            &game,
            &w.store.launch_options(&pack.id).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(read()["profiles"][&key]["javaArgs"], "-Xmx8G");

    // Playing again needs no server, unless a crash left half a version file.
    w.server.reset().await;
    let options = w.store.launch_options(&pack.id).unwrap();
    let again = launcher.add(&w.api, &pack, &game, &options);
    again.await.unwrap();
    fs::write(folder.join(format!("versions/{id}/{id}.json")), "{").unwrap();
    assert!(launcher.add(&w.api, &pack, &game, &options).await.is_err());

    // An open launcher only has to start again for what it doesn't know yet.
    let version = json!({ "id": id, "inheritsFrom": "1.21.1" });
    fs::write(
        folder.join(format!("versions/{id}/{id}.json")),
        version.to_string(),
    )
    .unwrap();
    assert!(launcher.knows(&pack, &game, &options));
    let mut played = read();
    played["profiles"][&key]["lastUsed"] = json!("2030-01-01T00:00:00Z");
    fs::write(&list, played.to_string()).unwrap();
    assert!(launcher.knows(&pack, &game, &options), "only played since");
    let mut renamed = pack.clone();
    renamed.name = "Other".into();
    assert!(!launcher.knows(&renamed, &game, &options));
    let mut updated = pack.clone();
    updated.loader_version = "0.17.0".into();
    assert!(!launcher.knows(&updated, &game, &options));
    let second = folder.join("launcher_profiles.json");
    fs::write(&second, r#"{"profiles":{}}"#).unwrap();
    assert!(!launcher.knows(&pack, &game, &options), "not in every list");
    fs::remove_file(second).unwrap();

    launcher.remove(&pack.id).unwrap();
    assert_eq!(read(), before);
    assert!(!launcher.knows(&pack, &game, &options));

    fs::write(&list, "not json").unwrap();
    assert!(
        launcher
            .add(
                &w.api,
                &pack,
                &game,
                &w.store.launch_options(&pack.id).unwrap()
            )
            .await
            .is_err()
    );
    assert_eq!(fs::read_to_string(&list).unwrap(), "not json");
}

/// Talks to the real services. Run with `cargo test -- --ignored live`.
#[tokio::test]
#[ignore = "needs the internet"]
async fn live_make_share_and_import_a_pack() {
    let dir = TempDir::new().unwrap();
    let api = Api::new(Endpoints::default()).unwrap();
    let store = Store::open(dir.path().join("packs")).unwrap();
    assert!(
        api.minecraft_versions()
            .await
            .unwrap()
            .contains(&"1.21.1".to_owned())
    );
    for (loader, wanted) in [(Loader::Fabric, "Mod Menu"), (Loader::NeoForge, "Jade")] {
        let pack = store
            .create(&api, "Live", "1.21.1", loader, None)
            .await
            .unwrap();
        let page = api
            .search(Kind::Mod, wanted, "1.21.1", loader, 0)
            .await
            .unwrap();
        let hit = page
            .hits
            .iter()
            .find(|h| h.title.starts_with(wanted))
            .unwrap();
        let added = store
            .add(&api, &pack.id, Kind::Mod, &hit.project_id, false, &quiet)
            .await
            .unwrap();
        println!(
            "{} {}: added {} and {:?}",
            loader.name(),
            pack.loader_version,
            hit.title,
            added.also_added
        );
        let out = dir.path().join("live.mrpack");
        store.export(&api, &pack.id, &out).unwrap();
        let copy = store.import(&api, &out, &quiet).await.unwrap();
        assert_eq!(copy.files.len(), added.pack.files.len());
        assert!(copy.files.iter().all(|f| f.project_id.is_some()));
        let shared = store.share(&api, &pack.id).await.unwrap();
        assert!(shared.left_out.is_empty(), "{:?}", shared.left_out);
        let found = api.read_code(&shared.code).await.unwrap();
        assert_eq!((found.files.len(), found.missing), (copy.files.len(), 0));

        let folder = dir.path().join(format!("minecraft-{}", loader.name()));
        fs::create_dir(&folder).unwrap();
        let list = folder.join("launcher_profiles.json");
        fs::write(&list, r#"{"profiles":{}}"#).unwrap();
        let game = store.game_folder(&pack.id).unwrap();
        Launcher::at(folder.clone(), true)
            .add(&api, &pack, &game, &store.launch_options(&pack.id).unwrap())
            .await
            .unwrap();
        let list: Value = serde_json::from_slice(&fs::read(list).unwrap()).unwrap();
        let version = list["profiles"][format!("modwright-{}", pack.id)]["lastVersionId"].clone();
        let version = version.as_str().unwrap();
        assert!(
            folder
                .join(format!("versions/{version}/{version}.json"))
                .is_file()
        );
        println!("The official launcher would start {version}");
    }

    let find = |text| api.search_modpacks(text, Some("1.21.1"), 0);
    let popular = find("").await.unwrap();
    assert_eq!(popular.hits.len(), 20);
    let page = find("Fabulously Optimized").await.unwrap();
    let hit = page
        .hits
        .iter()
        .find(|h| h.title == "Fabulously Optimized")
        .unwrap();
    let pack = store
        .install_modpack(&api, &hit.project_id, Some("1.21.1"), &quiet)
        .await
        .unwrap();
    assert_eq!(pack.minecraft, "1.21.1");
    assert!(pack.files.iter().any(|f| f.title == "Sodium"));
    println!("Installed {} {}", pack.name, pack.version);
}

#[test]
fn says_how_much_room_is_missing() {
    assert!(room_for(1_000_000, SPARE + 1_000_000).is_ok());
    let said = |needed, free| room_for(needed, free).unwrap_err().to_string();
    assert!(said(400_000_000, 250_000_000).contains("Free up 250 MB more"));
    assert!(said(3_000_000_000, 650_000_000).contains("Free up 2.5 GB more"));
}
