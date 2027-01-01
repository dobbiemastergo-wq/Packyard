use std::collections::HashMap;

use wiremock::matchers::body_partial_json;

use crate::store::origin::Known;

use super::{
    updates::{fabric, sha},
    *,
};

const OLD: &str = "1.21.1";
const NEW: &str = "1.21.4";

/// A fake Modrinth with mods for two Minecraft versions.
struct Shop {
    w: World,
    pack: Pack,
    /// Every version, with the project it belongs to and its file's hash.
    versions: Vec<(String, String, Value)>,
}

impl Shop {
    async fn new() -> Self {
        let w = World::new().await;
        w.titles(&["a", "b", "c", "lib", "port"]).await;
        let builds = json!([{ "loader": { "version": "0.16.14", "stable": true } }]);
        w.get("/versions/loader/1.21.4", builds).await;
        let pack = w.pack().await;
        fs::create_dir_all(w.file(&pack, "mods")).unwrap();
        Self {
            w,
            pack,
            versions: Vec::new(),
        }
    }

    /// Publishes a version. Each next one is newer.
    async fn sell(&mut self, project: &str, minecraft: &[&str], rules: Value, deps: Value) {
        let number = self.versions.len() + 1;
        let body = fabric(project, &format!("{number}.0"), rules);
        let name = format!("{project}-{number}.jar");
        let version = json!({
            "id": format!("{project}-v{number}"), "project_id": project,
            "version_number": format!("{number}.0"), "version_type": "release",
            "date_published": format!("2026-01-{number:02}T00:00:00Z"),
            "game_versions": minecraft, "loaders": ["fabric"], "dependencies": deps,
            "files": [{
                "url": format!("{}/files/{name}", self.w.server.uri()), "filename": name,
                "primary": true, "size": body.len(),
                "hashes": { "sha1": "", "sha512": sha(&body) },
            }],
        });
        self.versions.push((project.into(), sha(&body), version));
        Mock::given(path(format!("/files/{name}")))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(body))
            .mount(&self.w.server)
            .await;
    }

    /// Puts the version that was published last in the pack.
    async fn have(&mut self, automatic: bool) {
        let (project, hash, version) = self.versions.last().unwrap().clone();
        let file = &version["files"][0];
        let name = file["filename"].as_str().unwrap();
        let url = file["url"].as_str().unwrap();
        let body = reqwest::get(url).await.unwrap().bytes().await.unwrap();
        self.write(&format!("mods/{name}"), &body);
        self.pack.files.push(PackFile {
            path: format!("mods/{name}"),
            title: project.to_uppercase(),
            version_number: Some(version["version_number"].as_str().unwrap().into()),
            project_id: Some(project),
            version_id: Some(version["id"].as_str().unwrap().into()),
            icon_url: None,
            url: url.into(),
            sha1: String::new(),
            sha512: hash,
            size: file["size"].as_u64().unwrap(),
            automatic,
            pinned: false,
            dependencies: serde_json::from_value(version["dependencies"].clone()).unwrap(),
        });
        write_pack(&self.w.store.folder(&self.pack.id).unwrap(), &self.pack).unwrap();
    }

    fn write(&self, at: &str, body: &[u8]) {
        let file = self.w.file(&self.pack, at);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, body).unwrap();
    }

    async fn open(&self) {
        let all: HashMap<&String, &Value> = self.versions.iter().map(|(_, h, v)| (h, v)).collect();
        self.post("/version_files", json!({}), json!(all)).await;
        for minecraft in [OLD, NEW] {
            let fits = |v: &Value| {
                v["game_versions"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(minecraft))
            };
            let newest: HashMap<&String, &Value> = self
                .versions
                .iter()
                .filter_map(|(project, hash, _)| {
                    let mut all = self.versions.iter().rev();
                    let found = all.find(|(p, _, v)| p == project && fits(v))?;
                    Some((hash, &found.2))
                })
                .collect();
            let asked = json!({ "game_versions": [minecraft] });
            self.post("/version_files/update", asked, json!(newest))
                .await;
        }
        for project in ["a", "b", "c", "lib", "port"] {
            let all = self.versions.iter().filter(|(p, ..)| p == project);
            let all: Vec<&Value> = all.map(|(_, _, v)| v).collect();
            self.w
                .get(&format!("/project/{project}/version"), json!(all))
                .await;
        }
    }

    async fn post(&self, at: &str, asked: Value, body: Value) {
        Mock::given(method("POST"))
            .and(path(at))
            .and(body_partial_json(asked))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&self.w.server)
            .await;
    }

    async fn check(&self) -> MoveReport {
        let store = &self.w.store;
        let check = store.check_move(
            &self.w.api,
            &self.pack.id,
            (NEW, Loader::Fabric),
            None,
            Default::default(),
            &quiet,
        );
        check.await.unwrap()
    }

    fn go(&self) -> Result<Applied> {
        let store = &self.w.store;
        store.move_pack(&self.pack.id, NEW, Loader::Fabric, true)
    }

    fn mods(&self, pack: &Pack) -> Vec<String> {
        let folder = fs::read_dir(self.w.file(pack, "mods")).unwrap();
        let mut names: Vec<String> = folder
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

fn fates(report: &MoveReport) -> Vec<(&str, Fate)> {
    let mods = report.mods.iter();
    mods.map(|m| (m.title.as_str(), m.fate)).collect()
}

fn needs(project: &str) -> Value {
    json!({ "project_id": project, "version_id": null, "dependency_type": "required" })
}

fn on(minecraft: &str) -> Value {
    json!({ "depends": { "minecraft": minecraft } })
}

/// A moves to a new file, B works on both, and C has nothing for the new version.
async fn three_mods() -> Shop {
    let mut s = Shop::new().await;
    s.sell("a", &[OLD], on(OLD), json!([])).await;
    s.have(false).await;
    s.sell("b", &[OLD, NEW], on("~1.21"), json!([])).await;
    s.have(false).await;
    s.sell("c", &[OLD], on(OLD), json!([])).await;
    s.have(false).await;
    s.sell("a", &[NEW], on(NEW), json!([])).await;
    s.open().await;
    s.write("config/a.txt", b"mine");
    s.write("saves/Home/level.dat", b"day 1");
    s
}

#[tokio::test]
async fn moves_a_pack_and_back() {
    let s = three_mods().await;
    let report = s.check().await;
    assert_eq!(
        fates(&report),
        [("A", Fate::Works), ("B", Fate::Works), ("C", Fate::LeftOut)]
    );
    assert_eq!(report.mods[0].to.as_deref(), Some("4.0"));
    assert_eq!(report.mods[1].to.as_deref(), Some("2.0"));
    assert_eq!(
        report.mods[2].reasons,
        ["It has no version for Fabric 1.21.4."]
    );
    assert!(!report.older);
    assert_eq!(report.worlds, ["Home"]);
    let before = ["a-1.jar", "b-2.jar", "c-3.jar"];
    assert_eq!(s.mods(&s.pack), before, "a check changes nothing");

    let moved = s.go().unwrap();
    assert_eq!(s.mods(&s.pack), ["a-4.jar", "b-2.jar"]);
    assert_eq!(moved.pack.minecraft, NEW);
    assert_eq!(s.w.store.get(&s.pack.id).unwrap(), moved.pack);
    assert_eq!(moved.backup.reason, "Before changing to Fabric 1.21.4");
    assert_eq!(moved.backup.minecraft.as_deref(), Some(OLD));
    assert!(s.w.store.last_run(&s.pack.id).unwrap().is_some());
    assert!(s.go().is_err(), "a check can only be used once");

    s.write("saves/Home/level.dat", b"changed by the new version");
    let back = s.w.store.restore(&s.pack.id, &moved.backup.id, true);
    assert_eq!(back.unwrap(), s.pack);
    assert_eq!(s.mods(&s.pack), before);
    let world = fs::read(s.w.file(&s.pack, "saves/Home/level.dat")).unwrap();
    assert_eq!(world, b"day 1");
}

/// A Java folder of this version, as far as Packyard looks.
fn java(root: &std::path::Path, version: &str) -> std::path::PathBuf {
    let home = root.join(format!("java-{version}"));
    fs::create_dir_all(home.join("bin")).unwrap();
    fs::write(
        home.join("release"),
        format!("JAVA_VERSION=\"{version}.0.1\"\n"),
    )
    .unwrap();
    home.join("bin").join("javaw.exe")
}

#[tokio::test]
async fn stops_using_its_own_java_when_that_cannot_run_the_new_version() {
    for (own, kept) in [("17", false), ("21", true), ("25", true)] {
        let s = three_mods().await;
        let (store, id) = (&s.w.store, s.pack.id.as_str());
        let settings = crate::PackSettings {
            java: Some(java(&s.w.store.root, own)),
            ..Default::default()
        };
        store.save_settings(id, &settings).unwrap();
        let check = store.check_move(
            &s.w.api,
            id,
            (NEW, Loader::Fabric),
            None,
            Default::default(),
            &|_, _| {},
        );
        let report = check.await.unwrap();
        assert_eq!(report.old_java, (!kept).then_some(17), "Java {own}");
        let copy = store.move_copy(id, (NEW, Loader::Fabric), "Copy", false, false, &|_, _| {});
        let copy = copy.await.unwrap();
        let of_copy = store.launch_options(&copy.id).unwrap().java;
        assert_eq!(of_copy.is_some(), kept, "Java {own}");
        assert!(store.launch_options(id).unwrap().java.is_some());
    }
}

#[tokio::test]
async fn forgets_its_own_java_when_the_pack_itself_changes() {
    let s = three_mods().await;
    let (store, id) = (&s.w.store, s.pack.id.as_str());
    let settings = crate::PackSettings {
        java: Some(java(&store.root, "17")),
        ..Default::default()
    };
    store.save_settings(id, &settings).unwrap();
    let check = store.check_move(
        &s.w.api,
        id,
        (NEW, Loader::Fabric),
        None,
        Default::default(),
        &|_, _| {},
    );
    check.await.unwrap();
    store.move_pack(id, NEW, Loader::Fabric, false).unwrap();
    assert_eq!(store.launch_options(id).unwrap().java, None);
}

#[tokio::test]
async fn makes_a_changed_copy() {
    let mut s = three_mods().await;
    let beside = ["settings.json", "picture.jpg", "icon.png", "origins/x.json"];
    let folder = s.w.store.folder(&s.pack.id).unwrap();
    fs::create_dir_all(folder.join("origins")).unwrap();
    for name in beside {
        fs::write(folder.join(name), "{}").unwrap();
    }
    let source = Source::Code { code: "x".into() };
    s.pack.origin = Some(
        Origin::save(&folder, source, Known::default())
            .await
            .unwrap(),
    );
    write_pack(&folder, &s.pack).unwrap();
    let copy = |worlds| {
        s.w.store.move_copy(
            &s.pack.id,
            (NEW, Loader::Fabric),
            " Newer ",
            worlds,
            true,
            &quiet,
        )
    };
    s.check().await;
    let with = copy(true).await.unwrap();
    assert_eq!(
        (with.name.as_str(), with.minecraft.as_str()),
        ("Newer", NEW)
    );
    assert_eq!(s.mods(&with), ["a-4.jar", "b-2.jar"]);
    assert_eq!(s.w.store.get(&with.id).unwrap(), with);
    let record = &with.origin.as_ref().unwrap().record;
    let record = format!("{}/origins/{record}.json", with.id);
    assert!(s.w.dir.path().join("packs").join(record).is_file());
    let has = |pack: &Pack, at: &str| s.w.file(pack, at).is_file();
    assert!(has(&with, "config/a.txt") && has(&with, "saves/Home/level.dat"));
    let copied = s.w.store.folder(&with.id).unwrap();
    assert!(beside.iter().all(|name| copied.join(name).is_file()));

    s.check().await;
    let without = copy(false).await.unwrap();
    assert!(has(&without, "config/a.txt") && !has(&without, "saves/Home/level.dat"));

    // The original is as it was, down to its worlds.
    assert_eq!(s.w.store.get(&s.pack.id).unwrap(), s.pack);
    assert_eq!(s.mods(&s.pack), ["a-1.jar", "b-2.jar", "c-3.jar"]);
    assert!(has(&s.pack, "saves/Home/level.dat"));
}

#[tokio::test]
async fn follows_what_mods_need() {
    let mut s = Shop::new().await;
    // B needs C, which has no new version. A starts needing LIB. The old LIB of
    // C isn't needed any more.
    s.sell("a", &[OLD], on(OLD), json!([])).await;
    s.have(false).await;
    s.sell("b", &[OLD], on(OLD), json!([needs("c")])).await;
    s.have(false).await;
    s.sell("c", &[OLD], on(OLD), json!([])).await;
    s.have(true).await;
    s.sell("a", &[NEW], on(NEW), json!([needs("lib")])).await;
    s.sell("b", &[NEW], on(NEW), json!([needs("c")])).await;
    s.sell("lib", &[NEW], on(NEW), json!([])).await;
    s.open().await;

    let report = s.check().await;
    assert_eq!(
        fates(&report),
        [
            ("A", Fate::Works),
            ("B", Fate::LeftOut),
            ("C", Fate::NotNeeded)
        ]
    );
    let why = &report.mods[1].reasons[0];
    assert_eq!(why, "B needs C, which has no version for Fabric 1.21.4.");
    assert_eq!(report.also_adds, ["LIB"]);
    let moved = s.go().unwrap();
    assert_eq!(s.mods(&s.pack), ["a-4.jar", "lib-6.jar"]);
    assert!(moved.pack.files[1].automatic);
}

#[tokio::test]
async fn believes_the_files_over_modrinth() {
    let mut s = Shop::new().await;
    // B says on Modrinth that it works, but its own rules don't agree.
    s.sell("a", &[OLD, NEW], json!({}), json!([])).await;
    s.have(false).await;
    s.sell("b", &[OLD, NEW], on(OLD), json!([])).await;
    s.have(false).await;
    // Two files Modrinth doesn't know. Only one works.
    s.write("mods/good.jar", &fabric("good", "1", on("*")));
    s.write("mods/bad.jar", &fabric("bad", "1", on("<1.21.4")));
    s.write("mods/junk.jar", b"not even a jar");
    s.open().await;

    let report = s.check().await;
    assert_eq!(
        fates(&report),
        [
            ("A", Fate::Works),
            ("B", Fate::LeftOut),
            ("bad", Fate::LeftOut),
            ("good", Fate::NeedsALook),
            ("junk.jar", Fate::LeftOut)
        ]
    );
    let why = &report.mods[1].reasons[0];
    assert_eq!(
        why,
        "B needs Minecraft 1.21.1. This pack would have 1.21.4."
    );
    s.go().unwrap();
    assert_eq!(s.mods(&s.pack), ["a-1.jar", "good.jar"]);
}

#[tokio::test]
async fn keeps_mods_that_are_switched_off_that_way() {
    let mut s = three_mods().await;
    let folder = s.w.store.folder(&s.pack.id).unwrap();
    let off = "mods/a-1.jar.disabled";
    fs::rename(s.w.file(&s.pack, "mods/a-1.jar"), s.w.file(&s.pack, off)).unwrap();
    s.pack.files[0].path = off.into();
    write_pack(&folder, &s.pack).unwrap();
    s.check().await;
    s.go().unwrap();
    assert_eq!(s.mods(&s.pack), ["a-4.jar.disabled", "b-2.jar"]);
}

#[tokio::test]
async fn refuses_an_outdated_check() {
    let s = three_mods().await;
    s.check().await;
    let other = s.w.store.move_pack(&s.pack.id, NEW, Loader::Quilt, true);
    assert!(other.is_err(), "the check was for something else");
    s.write("mods/late.jar", b"");
    let error = s.go().unwrap_err().to_string();
    assert!(error.contains("changed since the check"), "{error}");
    assert_eq!(s.mods(&s.pack).len(), 4);
    let same = s.w.store.check_move(
        &s.w.api,
        &s.pack.id,
        (OLD, Loader::Fabric),
        None,
        Default::default(),
        &quiet,
    );
    assert!(same.await.is_err());
}

/// Talks to the real services. Run with `cargo test -- --ignored live`.
#[tokio::test]
#[ignore = "needs the internet"]
async fn live_move_a_pack() {
    let dir = TempDir::new().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let api = Api::new(Endpoints::default()).unwrap();
    let pack = store.create(&api, "Live", OLD, Loader::Fabric, None);
    let pack = pack.await.unwrap();
    for project in ["mOgUt4GM", "AANobbMI"] {
        store
            .add(&api, &pack.id, Kind::Mod, project, false, &quiet)
            .await
            .unwrap();
    }
    for (minecraft, loader) in [(NEW, Loader::Fabric), (OLD, Loader::NeoForge)] {
        let check = store.check_move(
            &api,
            &pack.id,
            (minecraft, loader),
            None,
            Default::default(),
            &quiet,
        );
        let report = check.await.unwrap();
        println!("{report:#?}");
        let sodium = report.mods.iter().find(|m| m.title == "Sodium").unwrap();
        assert!(sodium.to.is_some());
        let moved = store.move_pack(&pack.id, minecraft, loader, true).unwrap();
        assert_eq!(
            (moved.pack.minecraft.as_str(), moved.pack.loader),
            (minecraft, loader)
        );
    }
}

#[tokio::test]
async fn changes_only_the_loader_version() {
    let shop = Shop::new().await;
    let (w, pack) = (&shop.w, &shop.pack);
    let check = |version| {
        w.store.check_move(
            &w.api,
            &pack.id,
            (&pack.minecraft, Loader::Fabric),
            version,
            Default::default(),
            &quiet,
        )
    };
    let has = pack.loader_version.as_str();
    let says = check(Some(has)).await.unwrap_err().to_string();
    assert_eq!(says, "The pack already uses these");

    let builds = json!([
        { "loader": { "version": has, "stable": true } },
        { "loader": { "version": "0.15.0", "stable": false } },
    ]);
    w.server.reset().await;
    w.get(&format!("/versions/loader/{}", pack.minecraft), builds)
        .await;
    let report = check(Some("0.15.0")).await.unwrap();
    assert_eq!(report.loader_version, "0.15.0");
    let moved = w
        .store
        .move_pack(&pack.id, &pack.minecraft, Loader::Fabric, true);
    assert_eq!(moved.unwrap().pack.loader_version, "0.15.0");
}

#[tokio::test]
async fn puts_a_chosen_community_version_in_place_of_a_mod_without_one() {
    let mut s = Shop::new().await;
    s.sell("c", &[OLD], on(OLD), json!([])).await;
    s.have(false).await;
    s.sell("port", &[NEW], on(NEW), json!([])).await;
    s.open().await;
    let without = s.check().await;
    assert_eq!(without.mods[0].missing.as_deref(), Some("c"));

    let chosen = std::collections::BTreeMap::from([("c".to_owned(), "port".to_owned())]);
    let check = s.w.store.check_move(
        &s.w.api,
        &s.pack.id,
        (NEW, Loader::Fabric),
        None,
        chosen.clone(),
        &quiet,
    );
    let report = check.await.unwrap();
    assert_eq!(report.mods[0].fate, Fate::NeedsALook);
    assert_eq!(
        report.mods[0].reasons,
        ["A community version takes its place."]
    );

    let moved = s.go().unwrap();
    assert_eq!(s.mods(&s.pack), ["port-2.jar"]);
    assert_eq!(moved.pack.stand_ins, chosen);
}

/// Puts a resource pack or shader in the pack that `sell` published last.
async fn have_other(s: &mut Shop, folder: &str) {
    s.have(false).await;
    let from = s.w.file(&s.pack, &s.pack.files.last().unwrap().path);
    let file_name = from.file_name().unwrap().to_string_lossy().into_owned();
    let path = format!("{folder}/{file_name}");
    s.pack.files.last_mut().unwrap().path = path.clone();
    let to = s.w.file(&s.pack, &path);
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    fs::rename(from, to).unwrap();
    write_pack(&s.w.store.folder(&s.pack.id).unwrap(), &s.pack).unwrap();
}

/// The version that was published last is a resource pack, not a mod.
fn as_resource_pack(s: &mut Shop) {
    let version = s.versions.last_mut().unwrap();
    version.2["loaders"] = json!(["minecraft"]);
}

#[tokio::test]
async fn brings_resource_packs_up_to_date_under_the_same_name() {
    let mut s = Shop::new().await;
    s.sell("b", &[OLD], on(OLD), json!([])).await;
    as_resource_pack(&mut s);
    have_other(&mut s, "resourcepacks").await;
    s.sell("c", &[OLD], on(OLD), json!([])).await;
    as_resource_pack(&mut s);
    have_other(&mut s, "resourcepacks").await;
    s.sell("b", &[NEW], on(NEW), json!([])).await;
    as_resource_pack(&mut s);
    s.open().await;
    let before = s.pack.clone();

    let report = s.check().await;
    let packs: Vec<_> = report
        .packs
        .iter()
        .map(|p| (p.title.as_str(), p.fate))
        .collect();
    assert_eq!(packs, [("B", Fate::Works), ("C", Fate::NeedsALook)]);
    assert_eq!(report.packs[0].to.as_deref(), Some("3.0"));
    assert!(report.packs[1].reasons[0].contains("no version for Minecraft 1.21.4"));

    let moved = s.go().unwrap();
    assert_eq!(moved.pack.files[0].path, before.files[0].path, "same name");
    assert_eq!(moved.pack.files[0].version_number.as_deref(), Some("3.0"));
    let now = fs::read(s.w.file(&s.pack, &before.files[0].path)).unwrap();
    assert_eq!(super::updates::sha(&now), moved.pack.files[0].sha512);

    s.w.store
        .restore(&s.pack.id, &moved.backup.id, true)
        .unwrap();
    let back = fs::read(s.w.file(&s.pack, &before.files[0].path)).unwrap();
    assert_eq!(super::updates::sha(&back), before.files[0].sha512);
}

/// A check, and then what a test start would have found.
async fn checked_with_fixes() -> Shop {
    let s = three_mods().await;
    s.check().await;
    let store = &s.w.store;
    let folder = store.folder(&s.pack.id).unwrap();
    let (mut plan, cache) = store
        .move_plan(&s.pack.id, &folder, NEW, Loader::Fabric)
        .unwrap();
    plan.off = vec!["mods/b-2.jar".into()];
    // Only settings can be reset, whatever the list says.
    plan.reset = vec!["config/a.txt".into(), "saves/Home/level.dat".into()];
    store.keep_fixes(&cache, &plan).unwrap();
    s
}

#[tokio::test]
async fn makes_the_changes_that_a_test_start_found() {
    let s = checked_with_fixes().await;
    let moved = s.go().unwrap();
    assert_eq!(s.mods(&s.pack), ["a-4.jar", "b-2.jar.disabled"]);
    assert!(
        moved
            .pack
            .files
            .iter()
            .any(|f| f.path == "mods/b-2.jar.disabled")
    );
    assert!(!s.w.file(&s.pack, "config/a.txt").exists());
    assert!(s.w.file(&s.pack, "saves/Home/level.dat").exists());

    s.w.store
        .restore(&s.pack.id, &moved.backup.id, true)
        .unwrap();
    assert_eq!(
        fs::read(s.w.file(&s.pack, "config/a.txt")).unwrap(),
        b"mine"
    );
    assert_eq!(s.mods(&s.pack), ["a-1.jar", "b-2.jar", "c-3.jar"]);
}

#[tokio::test]
async fn leaves_out_what_a_test_start_found_if_asked() {
    let s = checked_with_fixes().await;
    s.w.store
        .move_pack(&s.pack.id, NEW, Loader::Fabric, false)
        .unwrap();
    assert_eq!(s.mods(&s.pack), ["a-4.jar", "b-2.jar"]);
    assert!(s.w.file(&s.pack, "config/a.txt").exists());
}

#[tokio::test]
async fn makes_those_changes_in_a_copy_and_leaves_the_pack_alone() {
    let s = checked_with_fixes().await;
    let copy =
        s.w.store
            .move_copy(
                &s.pack.id,
                (NEW, Loader::Fabric),
                "Copy",
                true,
                true,
                &quiet,
            )
            .await
            .unwrap();
    assert_eq!(s.mods(&copy), ["a-4.jar", "b-2.jar.disabled"]);
    assert!(!s.w.file(&copy, "config/a.txt").exists());
    assert_eq!(s.mods(&s.pack), ["a-1.jar", "b-2.jar", "c-3.jar"]);
    assert!(s.w.file(&s.pack, "config/a.txt").exists());
}

#[tokio::test]
async fn a_download_that_fails_halfway_changes_nothing() {
    let s = three_mods().await;
    // The new version of A can't be had any more.
    let refuse = Mock::given(path("/files/a-4.jar"))
        .respond_with(ResponseTemplate::new(404))
        .with_priority(1);
    refuse.mount(&s.w.server).await;
    let check = s.w.store.check_move(
        &s.w.api,
        &s.pack.id,
        (NEW, Loader::Fabric),
        None,
        Default::default(),
        &quiet,
    );
    assert!(check.await.is_err());
    assert_eq!(s.mods(&s.pack), ["a-1.jar", "b-2.jar", "c-3.jar"]);
    assert_eq!(s.w.store.get(&s.pack.id).unwrap(), s.pack);
    assert!(s.go().is_err(), "there is nothing to apply");
}
