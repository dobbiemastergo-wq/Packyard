use std::{collections::HashMap, time::Duration};

use wiremock::matchers::body_partial_json;

use super::*;

/// A mod file with these texts in it.
pub(super) fn jar(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(body).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// A Fabric mod. `rules` is merged into its `fabric.mod.json`.
pub(super) fn fabric(id: &str, version: &str, rules: Value) -> Vec<u8> {
    let mut info = json!({ "schemaVersion": 1, "id": id, "version": version });
    let info_map = info.as_object_mut().unwrap();
    info_map.extend(rules.as_object().unwrap().clone());
    let class = format!("com/{id}/Main.class");
    jar(&[
        ("fabric.mod.json", info.to_string().as_bytes()),
        (&class, b""),
    ])
}

pub(super) fn sha(body: &[u8]) -> String {
    hex::encode(Sha512::digest(body))
}

/// A fake Modrinth on which mods can have several versions.
pub(super) struct Shop {
    pub(super) w: World,
    loader: Loader,
    /// Versions by the hash of their file, and the newest release of each project.
    versions: HashMap<String, Value>,
    newest: HashMap<String, Value>,
}

impl Shop {
    pub(super) async fn new(loader: Loader) -> Self {
        let w = World::new().await;
        w.titles(&["a", "b", "c", "d"]).await;
        w.get(
            "/versions/releases/net/neoforged/neoforge",
            json!({ "versions": ["21.1.77"] }),
        )
        .await;
        Self {
            w,
            loader,
            versions: HashMap::new(),
            newest: HashMap::new(),
        }
    }

    /// Later calls for the same mod make newer versions.
    pub(super) async fn sell(
        &mut self,
        project: &str,
        number: u32,
        body: Vec<u8>,
        deps: Value,
    ) -> Value {
        let name = format!("{project}-{number}.jar");
        let loader = self.loader.accepted_tags();
        let version = json!({
            "id": format!("{project}-v{number}"), "project_id": project,
            "version_number": format!("{number}.0"), "version_type": "release",
            "date_published": format!("2026-01-{number:02}T00:00:00Z"),
            "game_versions": ["1.21.1"], "loaders": loader, "dependencies": deps,
            "files": [{
                "url": format!("{}/files/{name}", self.w.server.uri()), "filename": name,
                "primary": true, "size": body.len(),
                "hashes": { "sha1": "", "sha512": sha(&body) },
            }],
        });
        self.versions.insert(sha(&body), version.clone());
        self.newest.insert(project.into(), version.clone());
        Mock::given(path(format!("/files/{name}")))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(body))
            .mount(&self.w.server)
            .await;
        version
    }

    fn version(&self, project: &str, number: u32) -> Value {
        let id = format!("{project}-v{number}");
        let mut all = self.versions.values();
        all.find(|v| v["id"] == id).unwrap().clone()
    }

    /// Makes the versions so far known to the server and puts them in a new pack.
    pub(super) async fn pack_with(&self, projects: &[&str]) -> Pack {
        let mut pack = self
            .w
            .store
            .create(&self.w.api, "Pack", "1.21.1", Loader::Fabric, None)
            .await
            .unwrap();
        pack.loader = self.loader;
        if self.loader == Loader::NeoForge {
            pack.loader_version = "21.1.77".into();
        }
        for project in projects {
            let version = self.newest[*project].clone();
            let file = &version["files"][0];
            let name = file["filename"].as_str().unwrap();
            let target = self.w.file(&pack, &format!("mods/{name}"));
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            let body = reqwest::get(file["url"].as_str().unwrap()).await.unwrap();
            fs::write(target, body.bytes().await.unwrap()).unwrap();
            pack.files.push(PackFile {
                path: format!("mods/{name}"),
                title: project.to_uppercase(),
                version_number: Some(version["version_number"].as_str().unwrap().into()),
                project_id: Some((*project).into()),
                version_id: Some(version["id"].as_str().unwrap().into()),
                icon_url: None,
                url: file["url"].as_str().unwrap().into(),
                sha1: String::new(),
                sha512: file["hashes"]["sha512"].as_str().unwrap().into(),
                size: file["size"].as_u64().unwrap(),
                automatic: false,
                pinned: false,
                dependencies: serde_json::from_value(version["dependencies"].clone()).unwrap(),
            });
        }
        write_pack(&self.w.store.folder(&pack.id).unwrap(), &pack).unwrap();
        pack
    }

    pub(super) async fn open(&self) {
        let by_hash = |pick: &dyn Fn(&Value) -> Value| -> Value {
            let all = self.versions.iter();
            all.map(|(hash, v)| (hash.clone(), pick(v))).collect()
        };
        let newest = |v: &Value| self.newest[v["project_id"].as_str().unwrap()].clone();
        for (at, body) in [
            ("/version_files", by_hash(&Value::clone)),
            ("/version_files/update", by_hash(&newest)),
        ] {
            Mock::given(method("POST"))
                .and(path(at))
                .respond_with(ResponseTemplate::new(200).set_body_json(body))
                .mount(&self.w.server)
                .await;
        }
        for project in self.newest.keys() {
            let all = self.versions.values();
            let own: Vec<&Value> = all.filter(|v| v["project_id"] == *project).collect();
            let at = format!("/project/{project}/version");
            self.w.get(&at, json!(own)).await;
        }
    }

    pub(super) async fn check(&self, pack: &Pack) -> UpdateReport {
        let check = self.w.store.check_updates(&self.w.api, &pack.id, &quiet);
        check.await.unwrap()
    }

    pub(super) fn apply(&self, pack: &Pack, keys: &[&str]) -> Result<Applied> {
        let keys: Vec<String> = keys.iter().map(|k| k.to_string()).collect();
        self.w.store.apply_updates(&pack.id, &keys)
    }

    pub(super) fn mods(&self, pack: &Pack) -> Vec<String> {
        let folder = fs::read_dir(self.w.file(pack, "mods")).unwrap();
        let mut names: Vec<String> = folder
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    pub(super) fn write(&self, pack: &Pack, at: &str, body: &str) {
        let file = self.w.file(pack, at);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, body).unwrap();
    }

    pub(super) fn read(&self, pack: &Pack, at: &str) -> Option<String> {
        fs::read_to_string(self.w.file(pack, at)).ok()
    }

    pub(super) fn folder(&self, pack: &Pack) -> PathBuf {
        self.w.store.folder(&pack.id).unwrap()
    }
}

fn risks(report: &UpdateReport) -> Vec<(&str, Risk)> {
    let updates = report.updates.iter();
    updates.map(|u| (u.title.as_str(), u.risk)).collect()
}

#[tokio::test]
async fn updates_and_undoes_without_touching_worlds() {
    let mut s = Shop::new(Loader::Fabric).await;
    s.sell("a", 1, fabric("a", "1.0", json!({})), json!([]))
        .await;
    s.sell("b", 1, fabric("b", "1.0", json!({})), json!([]))
        .await;
    let pack = s.pack_with(&["a", "b"]).await;
    s.sell("a", 2, fabric("a", "2.0", json!({})), json!([]))
        .await;
    s.open().await;
    s.write(&pack, "config/a.txt", "old settings");
    s.write(&pack, "saves/Home/level.dat", "day 1");
    s.write(&pack, "mods/extra.jar", "not even a jar");

    let report = s.check(&pack).await;
    assert_eq!(risks(&report), [("A", Risk::Safe)]);
    assert_eq!(report.updates[0].from.as_deref(), Some("1.0"));
    assert_eq!(report.updates[0].to, "2.0");
    assert_eq!(report.unchecked[0].title, "extra.jar");
    assert_eq!(s.mods(&pack), ["a-1.jar", "b-1.jar", "extra.jar"]);

    let applied = s.apply(&pack, &["mods/a-1.jar"]).unwrap();
    assert_eq!(s.mods(&pack), ["a-2.jar", "b-1.jar", "extra.jar"]);
    assert_eq!(s.w.store.get(&pack.id).unwrap(), applied.pack);
    assert_eq!(applied.pack.files[0].path, "mods/a-2.jar");
    assert_eq!(applied.backup.worlds, ["Home"]);
    assert_eq!(applied.backup.reason, "Before updating A");
    assert!(
        s.apply(&pack, &["mods/a-1.jar"]).is_err(),
        "a check can only be used once"
    );

    s.write(&pack, "config/a.txt", "new settings");
    s.write(&pack, "saves/Home/level.dat", "day 9");
    s.write(&pack, "saves/New/level.dat", "new");
    let back = s.w.store.restore(&pack.id, &applied.backup.id, false);
    assert_eq!(back.unwrap(), pack);
    assert_eq!(s.mods(&pack), ["a-1.jar", "b-1.jar", "extra.jar"]);
    let read = |at| s.read(&pack, at).unwrap();
    assert_eq!(read("config/a.txt"), "old settings");
    assert_eq!(read("saves/Home/level.dat"), "day 9");

    // Going back also puts worlds back if asked, but never loses a newer one.
    s.w.store
        .restore(&pack.id, &applied.backup.id, true)
        .unwrap();
    assert_eq!(read("saves/Home/level.dat"), "day 1");
    assert_eq!(read("saves/New/level.dat"), "new");

    // And that can be undone too.
    let latest = s.w.store.backups(&pack.id).unwrap()[0].clone();
    s.w.store.restore(&pack.id, &latest.id, true).unwrap();
    assert_eq!(read("saves/Home/level.dat"), "day 9");
}

#[tokio::test]
async fn holds_back_only_the_update_that_breaks_the_pack() {
    let mut s = Shop::new(Loader::Fabric).await;
    let needs_a = |range: &str| json!({ "depends": { "a": range, "minecraft": "~1.21" } });
    s.sell("a", 1, fabric("a", "1.0", json!({})), json!([]))
        .await;
    s.sell("b", 1, fabric("b", "1.0", needs_a("1.x")), json!([]))
        .await;
    s.sell("c", 1, fabric("c", "1.0", json!({})), json!([]))
        .await;
    let pack = s.pack_with(&["a", "b", "c"]).await;
    s.sell("a", 2, fabric("a", "2.0", json!({})), json!([]))
        .await;
    s.sell("c", 2, fabric("c", "2.0", json!({})), json!([]))
        .await;
    s.open().await;

    let report = s.check(&pack).await;
    assert_eq!(risks(&report), [("A", Risk::WouldBreak), ("C", Risk::Safe)]);
    assert_eq!(
        report.updates[0].reasons,
        ["B needs A 1.x. This pack would have 2.0."]
    );
    let error = s.apply(&pack, &["mods/a-1.jar", "mods/c-1.jar"]);
    assert!(error.unwrap_err().to_string().contains("B needs A 1.x"));
    assert_eq!(s.mods(&pack), ["a-1.jar", "b-1.jar", "c-1.jar"]);
    assert!(s.w.store.backups(&pack.id).unwrap().is_empty());
    s.apply(&pack, &["mods/c-1.jar"]).unwrap();
    assert_eq!(s.mods(&pack), ["a-1.jar", "b-1.jar", "c-2.jar"]);
}

fn needs_mod(id: &str, range: &str) -> Value {
    json!({ "depends": { id: range } })
}

fn versions(report: &UpdateReport) -> Vec<(&str, &str, Risk)> {
    let updates = report.updates.iter();
    updates
        .map(|u| (u.title.as_str(), u.to.as_str(), u.risk))
        .collect()
}

#[tokio::test]
async fn offers_the_newest_version_that_works() {
    let mut s = Shop::new(Loader::Fabric).await;
    let plain = || json!({});
    s.sell("a", 1, fabric("a", "1.0", plain()), json!([])).await;
    let b = fabric("b", "1.0", needs_mod("a", "<4"));
    s.sell("b", 1, b, json!([])).await;
    let pack = s.pack_with(&["a", "b"]).await;
    s.sell("a", 2, fabric("a", "2.0", plain()), json!([])).await;
    s.sell("a", 3, fabric("a", "3.0", plain()), json!([])).await;
    // A fix for people who stay on an old version.
    s.sell("a", 4, fabric("a", "0.9", plain()), json!([])).await;
    s.sell("a", 5, fabric("a", "4.0", plain()), json!([])).await;
    s.sell("a", 6, fabric("a", "5.0", plain()), json!([])).await;
    s.open().await;

    let report = s.check(&pack).await;
    assert_eq!(versions(&report), [("A", "3.0", Risk::Safe)]);
    let newer = report.updates[0].newer.as_ref().unwrap();
    assert_eq!(newer.version, "6.0");
    assert_eq!(
        newer.reason,
        "B needs A older than 4. This pack would have 5.0."
    );
    s.apply(&pack, &["mods/a-1.jar"]).unwrap();
    assert_eq!(s.mods(&pack), ["a-3.jar", "b-1.jar"]);
}

#[tokio::test]
async fn finds_versions_for_mods_that_limit_each_other() {
    let mut s = Shop::new(Loader::Fabric).await;
    let plain = || json!({});
    for project in ["a", "b", "c"] {
        let body = fabric(project, "1.0", plain());
        s.sell(project, 1, body, json!([])).await;
    }
    let pack = s.pack_with(&["a", "b", "c"]).await;
    // Every B needs its own A, and C needs a B that isn't the newest.
    for n in 2..=5 {
        let version = format!("{n}.0");
        let a = fabric("a", &version, plain());
        s.sell("a", n, a, json!([])).await;
        let b = fabric("b", &version, needs_mod("a", &format!("{n}.x")));
        s.sell("b", n, b, json!([])).await;
    }
    let c = fabric("c", "2.0", needs_mod("b", ">=2 <4"));
    s.sell("c", 2, c, json!([])).await;
    s.open().await;

    let report = s.check(&pack).await;
    assert_eq!(
        versions(&report),
        [
            ("A", "3.0", Risk::Safe),
            ("B", "3.0", Risk::Safe),
            ("C", "2.0", Risk::Safe),
        ]
    );
    assert!(report.updates[2].newer.is_none());
    let keys = ["mods/a-1.jar", "mods/b-1.jar", "mods/c-1.jar"];
    s.apply(&pack, &keys).unwrap();
    assert_eq!(s.mods(&pack), ["a-3.jar", "b-3.jar", "c-2.jar"]);
}

#[tokio::test]
async fn goes_back_when_the_newest_needs_something_that_is_gone() {
    let mut s = Shop::new(Loader::Fabric).await;
    for n in 1..=3 {
        let deps = if n == 3 {
            json!([needs("gone")])
        } else {
            json!([])
        };
        let rules = if n == 3 {
            needs_mod("gone", "*")
        } else {
            json!({})
        };
        let body = fabric("a", &format!("{n}.0"), rules);
        s.sell("a", n, body, deps).await;
        if n == 1 {
            s.w.get("/project/gone/version", json!([])).await;
        }
    }
    s.newest.insert("a".into(), s.version("a", 1));
    let pack = s.pack_with(&["a"]).await;
    s.newest.insert("a".into(), s.version("a", 3));
    s.open().await;
    let report = s.check(&pack).await;
    assert_eq!(versions(&report), [("A", "2.0", Risk::Safe)]);
    let newer = report.updates[0].newer.as_ref().unwrap();
    assert!(newer.reason.contains("A needs gone"));
}

#[tokio::test]
async fn says_so_when_older_versions_do_not_work_either() {
    let mut s = Shop::new(Loader::Fabric).await;
    s.sell("a", 1, fabric("a", "1.0", json!({})), json!([]))
        .await;
    s.sell("b", 1, fabric("b", "1.0", needs_mod("a", "1.x")), json!([]))
        .await;
    let pack = s.pack_with(&["a", "b"]).await;
    for n in 2..=8 {
        let body = fabric("a", &format!("{n}.0"), json!({}));
        s.sell("a", n, body, json!([])).await;
    }
    s.open().await;
    let report = s.check(&pack).await;
    assert_eq!(versions(&report), [("A", "8.0", Risk::WouldBreak)]);
    assert_eq!(
        report.updates[0].reasons,
        [
            "B needs A 1.x. This pack would have 8.0.",
            "The 6 versions before it don't work either.",
        ]
    );
}

/// Like Sodium, Iris and their addons, which only accept each other's newest
/// versions, and Voxy, which doesn't accept the newest Iris.
#[tokio::test]
async fn names_the_mod_that_holds_back_the_others() {
    let mut s = Shop::new(Loader::Fabric).await;
    let rules = |needs: Value, breaks: Value| json!({ "depends": needs, "breaks": breaks });
    let old = [
        ("a", rules(json!({}), json!({}))),
        ("b", rules(json!({ "a": "1.x" }), json!({}))),
        ("c", rules(json!({ "a": "=1.0" }), json!({}))),
        ("d", rules(json!({ "a": "<3" }), json!({ "b": ">=2" }))),
    ];
    for (id, rules) in old {
        s.sell(id, 1, fabric(id, "1.0", rules), json!([])).await;
    }
    let pack = s.pack_with(&["a", "b", "c", "d"]).await;
    let new = [
        ("a", rules(json!({}), json!({ "b": "<2", "c": "<2" }))),
        ("b", rules(json!({ "a": ">=2" }), json!({}))),
        ("c", rules(json!({ "a": "=2.0" }), json!({}))),
        ("d", rules(json!({ "a": "2.x" }), json!({ "b": ">=2" }))),
    ];
    for (id, rules) in new {
        s.sell(id, 2, fabric(id, "2.0", rules), json!([])).await;
    }
    s.open().await;

    let report = s.check(&pack).await;
    assert_eq!(risks(&report), []);
    let [held] = &report.held_back[..] else {
        panic!("{:?}", report.held_back);
    };
    assert_eq!(held.by, ["D"]);
    assert_eq!(
        held.reasons,
        ["D doesn't work with the new version of B yet (2.0)."]
    );
    let titles: Vec<&str> = held.updates.iter().map(|u| u.title.as_str()).collect();
    assert_eq!(titles, ["A", "B", "C"]);
    assert!(held.can_switch_off);
    assert_eq!(held.off, ["D"]);
    // It takes two to clash.
    let [other] = &held.instead[..] else {
        panic!("{:?}", held.instead);
    };
    assert_eq!((&other.off[..], other.group), (&["B".to_owned()][..], 1));
    let titles: Vec<&str> = other.updates.iter().map(|u| u.title.as_str()).collect();
    assert_eq!(titles, ["A", "C", "D"]);

    let applied = s.w.store.apply_held_back(&pack.id, other.group).unwrap();
    let now = ["a-2.jar", "b-1.jar.disabled", "c-2.jar", "d-2.jar"];
    assert_eq!(s.mods(&pack), now);
    s.w.store
        .restore(&pack.id, &applied.backup.id, false)
        .unwrap();
    s.check(&pack).await;

    let applied = s.w.store.apply_held_back(&pack.id, 0).unwrap();
    let now = ["a-2.jar", "b-2.jar", "c-2.jar", "d-1.jar.disabled"];
    assert_eq!(s.mods(&pack), now);
    let paths: Vec<&str> = applied.pack.files.iter().map(|f| &*f.path).collect();
    assert_eq!(paths, now.map(|name| format!("mods/{name}")));
    s.w.store
        .restore(&pack.id, &applied.backup.id, false)
        .unwrap();
    assert_eq!(s.mods(&pack), ["a-1.jar", "b-1.jar", "c-1.jar", "d-1.jar"]);
}

/// Without D, its addon E doesn't work either.
#[tokio::test]
async fn switches_off_what_needs_the_mod_that_holds_back() {
    let mut s = Shop::new(Loader::Fabric).await;
    let rules = |needs: Value, breaks: Value| json!({ "depends": needs, "breaks": breaks });
    let old = [
        ("a", rules(json!({}), json!({}))),
        ("b", rules(json!({ "a": "1.x" }), json!({}))),
        ("d", rules(json!({}), json!({ "b": ">=2" }))),
        ("e", rules(json!({ "d": "*" }), json!({}))),
    ];
    for (id, rules) in old {
        s.sell(id, 1, fabric(id, "1.0", rules), json!([])).await;
    }
    let pack = s.pack_with(&["a", "b", "d", "e"]).await;
    let new = [
        ("a", rules(json!({}), json!({ "b": "<2" }))),
        ("b", rules(json!({ "a": ">=2" }), json!({}))),
        ("d", rules(json!({ "a": "2.x" }), json!({ "b": ">=2" }))),
    ];
    for (id, rules) in new {
        s.sell(id, 2, fabric(id, "2.0", rules), json!([])).await;
    }
    s.open().await;

    let report = s.check(&pack).await;
    let [held] = &report.held_back[..] else {
        panic!("{:?}", report.held_back);
    };
    assert_eq!(held.by, ["D"]);
    assert_eq!(held.off, ["D", "E"]);
    assert_eq!(held.instead.len(), 1);
    assert_eq!(held.instead[0].off, ["B"]);

    s.w.store.apply_held_back(&pack.id, 0).unwrap();
    let now = ["a-2.jar", "b-2.jar", "d-1.jar.disabled", "e-1.jar.disabled"];
    assert_eq!(s.mods(&pack), now);
}

#[tokio::test]
async fn updates_mods_that_all_have_to_move_together() {
    let mut s = Shop::new(Loader::Fabric).await;
    let ids = ["a", "b", "c", "d"];
    let body = |id: &str, n: u32| {
        // Each needs all others to have the same version.
        let others = ids.iter().filter(|other| **other != id);
        let needs: Value = others
            .map(|o| (o.to_string(), json!(format!("={n}.0"))))
            .collect();
        fabric(id, &format!("{n}.0"), json!({ "depends": needs }))
    };
    for id in ids {
        s.sell(id, 1, body(id, 1), json!([])).await;
    }
    let pack = s.pack_with(&ids).await;
    for id in ids {
        s.sell(id, 2, body(id, 2), json!([])).await;
    }
    s.open().await;
    let report = s.check(&pack).await;
    assert_eq!(
        risks(&report),
        ["A", "B", "C", "D"].map(|t| (t, Risk::Safe))
    );
}

#[tokio::test]
async fn believes_the_file_about_what_it_needs() {
    let mut s = Shop::new(Loader::Fabric).await;
    s.sell("a", 1, fabric("a", "1.0", json!({})), json!([]))
        .await;
    let pack = s.pack_with(&["a"]).await;
    // Only its version for another mod loader needs this.
    let deps = json!([needs("gone")]);
    s.sell("a", 2, fabric("a", "2.0", json!({})), deps).await;
    s.w.get("/project/gone/version", json!([])).await;
    s.open().await;
    let report = s.check(&pack).await;
    assert_eq!(versions(&report), [("A", "2.0", Risk::Safe)]);
}

/// Everything goes together here except for Voxy.
#[tokio::test]
#[ignore = "needs the internet"]
async fn live_updates_mods_that_depend_on_each_other() {
    let w = World::new().await;
    let loaders = json!([{ "loader": { "version": "0.20.5", "stable": true } }]);
    w.get("/versions/loader/26.3", loaders).await;
    let endpoints = Endpoints {
        fabric: w.server.uri(),
        allow_http: true,
        ..Endpoints::default()
    };
    let (api, store) = (Api::new(endpoints).unwrap(), &w.store);
    let mut pack = store
        .create(&api, "Old", "26.3", Loader::Fabric, None)
        .await
        .unwrap();
    let folder = store.folder(&pack.id).unwrap();
    for (title, id) in [
        ("Sodium", "bAZQdGpg"),
        ("Iris", "vTN4NRGW"),
        ("Voxy", "iIrM8ZKQ"),
        ("Reese's Sodium Options", "EfchygKx"),
        ("Sodium Extra", "fs5l9Q1U"),
        ("More Culling", "5jIORlSK"),
        ("Better Block Entities", "FU2tstk7"),
        ("Zoomify", "bvz5KJLQ"),
    ] {
        let url = format!("https://api.modrinth.com/v2/version/{id}");
        let client = reqwest::Client::builder().user_agent("Packyard tests");
        let version = client.build().unwrap().get(url).send().await.unwrap();
        let version = version.json().await.unwrap();
        pack.files.push(live_file(title, &version));
    }
    download_all(&api, &pack.files, &folder.join("files"), &quiet)
        .await
        .unwrap();
    write_pack(&folder, &pack).unwrap();
    for needed in [
        "fabric-api",
        "cloth-config",
        "yacl",
        "fabric-language-kotlin",
        "voxy-extra",
    ] {
        let project = api.projects(&[needed.to_owned()]).await.unwrap();
        let project = project.keys().next().unwrap();
        let add = store.add(&api, &pack.id, Kind::Mod, project, false, &quiet);
        add.await.unwrap();
    }

    let started = std::time::Instant::now();
    let report = store.check_updates(&api, &pack.id, &quiet).await.unwrap();
    println!("{:?}", started.elapsed());
    for u in &report.updates {
        println!("  {} {:?} -> {}: {:?}", u.title, u.from, u.to, u.risk);
        println!("    {:?} {:?}", u.reasons, u.newer);
    }
    for held in &report.held_back {
        let updates = held.updates.iter();
        let updates: Vec<String> = updates.map(|u| format!("{} {}", u.title, u.to)).collect();
        println!("  {:?} holds back {updates:?}: {:?}", held.by, held.reasons);
        for other in &held.instead {
            let updates = other.updates.iter();
            let updates: Vec<String> = updates.map(|u| format!("{} {}", u.title, u.to)).collect();
            println!("    or {:?} off: {updates:?}", other.off);
        }
    }
    // Until Voxy works with the newest Iris.
    if let [held] = &report.held_back[..] {
        assert_eq!(
            (held.by.concat(), held.off.concat()),
            ("Voxy".into(), "VoxyVoxy Extra".into())
        );
        assert_eq!(held.instead[0].off, ["Iris"]);
    }
    let started = std::time::Instant::now();
    let waiting = store.waiting_updates(&api, &pack.id).await.unwrap();
    println!("  the library says {waiting:?}, {:?}", started.elapsed());
    let started = std::time::Instant::now();
    assert_eq!(
        store.waiting_updates(&api, &pack.id).await.unwrap(),
        waiting
    );
    println!("  and again after {:?}", started.elapsed());
    assert_eq!(waiting.files, report.updates.len());
    assert_eq!(report.already_broken, [""; 0]);
    let stuck = report.updates.iter().find(|u| u.risk == Risk::WouldBreak);
    assert!(stuck.is_none(), "{stuck:?}");
    for i in 0..report.held_back.len().min(1) {
        store.apply_held_back(&pack.id, i).unwrap();
        let again = store.check_updates(&api, &pack.id, &quiet).await.unwrap();
        assert_eq!(again.already_broken, [""; 0]);
        assert!(again.held_back.is_empty());
        println!("  afterwards: {:?}", again.updates);
    }
}

#[tokio::test]
async fn sees_updates_that_only_work_together() {
    let mut s = Shop::new(Loader::Fabric).await;
    let needs_a = |range: &str| json!({ "depends": { "a": range } });
    s.sell("a", 1, fabric("a", "1.0", json!({})), json!([]))
        .await;
    s.sell("b", 1, fabric("b", "1.0", needs_a("<2.0")), json!([]))
        .await;
    let pack = s.pack_with(&["a", "b"]).await;
    s.sell("a", 2, fabric("a", "2.0", json!({})), json!([]))
        .await;
    s.sell("b", 2, fabric("b", "2.0", needs_a(">=2.0")), json!([]))
        .await;
    s.open().await;

    let report = s.check(&pack).await;
    assert_eq!(risks(&report), [("A", Risk::Safe), ("B", Risk::Safe)]);
    let error = s.apply(&pack, &["mods/b-1.jar"]).unwrap_err().to_string();
    assert!(error.ends_with("B needs A 2.0 or newer. This pack would have 1.0."));
    s.apply(&pack, &["mods/a-1.jar", "mods/b-1.jar"]).unwrap();
    assert_eq!(s.mods(&pack), ["a-2.jar", "b-2.jar"]);
}

#[tokio::test]
async fn adds_what_a_new_version_needs() {
    let mut s = Shop::new(Loader::Fabric).await;
    let needs_b = json!({ "depends": { "b": "*" } });
    s.sell("a", 1, fabric("a", "1.0", json!({})), json!([]))
        .await;
    s.sell("c", 1, fabric("c", "1.0", json!({})), json!([]))
        .await;
    let pack = s.pack_with(&["a", "c"]).await;
    s.sell("a", 2, fabric("a", "2.0", needs_b), json!([needs("b")]))
        .await;
    s.sell("b", 1, fabric("b", "1.0", json!({})), json!([]))
        .await;
    s.sell(
        "c",
        2,
        fabric("c", "2.0", needs_mod("gone", "*")),
        json!([needs("gone")]),
    )
    .await;
    s.w.get("/project/gone/version", json!([])).await;
    s.open().await;

    let report = s.check(&pack).await;
    assert_eq!(risks(&report), [("A", Risk::Safe), ("C", Risk::WouldBreak)]);
    assert_eq!(report.updates[0].also_adds, ["B"]);
    assert!(report.updates[1].reasons[0].contains("C needs gone"));

    let applied = s.apply(&pack, &["mods/a-1.jar"]).unwrap();
    assert_eq!(s.mods(&pack), ["a-2.jar", "b-1.jar", "c-1.jar"]);
    assert!(applied.pack.files.last().unwrap().automatic);
    assert_eq!(applied.backup.reason, "Before updating A");
    let backup = applied.backup.id;
    s.w.store.restore(&pack.id, &backup, false).unwrap();
    assert_eq!(s.mods(&pack), ["a-1.jar", "c-1.jar"]);
}

#[tokio::test]
async fn updates_the_loader_when_a_mod_needs_it() {
    let mut s = Shop::new(Loader::Fabric).await;
    let needs_loader = json!({ "depends": { "fabricloader": ">=0.16.10" } });
    s.sell("a", 1, fabric("a", "1.0", json!({})), json!([]))
        .await;
    let mut pack = s.pack_with(&["a"]).await;
    pack.loader_version = "0.16.0".into();
    write_pack(&s.folder(&pack), &pack).unwrap();
    s.sell("a", 2, fabric("a", "2.0", needs_loader), json!([]))
        .await;
    s.open().await;

    let report = s.check(&pack).await;
    assert_eq!(risks(&report), [("A", Risk::Safe), ("Fabric", Risk::Safe)]);
    let error = s.apply(&pack, &["mods/a-1.jar"]).unwrap_err().to_string();
    assert!(
        error.contains("needs Fabric Loader 0.16.10 or newer"),
        "{error}"
    );
    let applied = s.apply(&pack, &["mods/a-1.jar", "loader"]).unwrap();
    assert_eq!(applied.pack.loader_version, "0.16.14");
}

#[tokio::test]
async fn does_not_blame_updates_for_older_trouble() {
    let mut s = Shop::new(Loader::Fabric).await;
    let needs_x = json!({ "depends": { "x": "*" }, "conflicts": { "b": "*" } });
    s.sell("a", 1, fabric("a", "1.0", needs_x.clone()), json!([]))
        .await;
    s.sell("b", 1, fabric("b", "1.0", json!({})), json!([]))
        .await;
    let pack = s.pack_with(&["a", "b"]).await;
    s.sell("a", 2, fabric("a", "2.0", needs_x), json!([])).await;
    s.sell(
        "b",
        2,
        fabric("b", "2.0", json!({ "conflicts": { "a": "2.x" } })),
        json!([]),
    )
    .await;
    s.open().await;
    let report = s.check(&pack).await;
    assert_eq!(
        report.already_broken,
        ["A needs x, which isn't in this pack."]
    );
    assert_eq!(
        risks(&report),
        [("A", Risk::NeedsALook), ("B", Risk::NeedsALook)]
    );
    assert_eq!(
        report.updates[1].reasons,
        ["B can have problems with A 2.x."]
    );
}

#[tokio::test]
async fn checks_neoforge_mods_and_the_mods_inside_them() {
    let mut s = Shop::new(Loader::NeoForge).await;
    let info = |id: &str, rules: &str| {
        format!(
            "modLoader = \"javafml\"\n[[mods]]\nmodId = \"{id}\"\n\
             version = \"${{file.jarVersion}}\"\n{rules}"
        )
    };
    let neoforge = |id: &str, version: &str, rules: &str, lib: &str| {
        let lib = jar(&[
            ("META-INF/neoforge.mods.toml", info("lib", "").as_bytes()),
            (
                "META-INF/MANIFEST.MF",
                format!("Implementation-Version: {lib}\r\n").as_bytes(),
            ),
        ]);
        jar(&[
            ("META-INF/neoforge.mods.toml", info(id, rules).as_bytes()),
            (
                "META-INF/MANIFEST.MF",
                format!("Implementation-Version: {version}\r\n").as_bytes(),
            ),
            (
                "META-INF/jarjar/metadata.json",
                br#"{"jars":[{"path":"META-INF/jarjar/lib.jar"}]}"#,
            ),
            ("META-INF/jarjar/lib.jar", &lib),
        ])
    };
    let rule = |target: &str, kind: &str, range: &str| {
        format!(
            "[[dependencies.b]]\nmodId = \"{target}\"\ntype = \"{kind}\"\nversionRange = \"{range}\"\n"
        )
    };
    s.sell("a", 1, neoforge("a", "1.0", "", "1.0"), json!([]))
        .await;
    s.sell("b", 1, neoforge("b", "1.0", "", "1.0"), json!([]))
        .await;
    let pack = s.pack_with(&["a", "b"]).await;
    s.sell("a", 2, neoforge("a", "2.0", "", "1.0"), json!([]))
        .await;
    s.open().await;
    assert_eq!(risks(&s.check(&pack).await), [("A", Risk::Safe)]);

    for (rules, reason) in [
        (rule("neoforge", "required", "[21.1.60,)"), None),
        (rule("lib", "required", "[1.0,)"), None),
        // NeoForge for 1.21.1 also takes mods made for 1.21.
        (rule("minecraft", "required", "[1.21,1.21.1)"), None),
        (
            rule("minecraft", "required", "[1.21.2,)"),
            Some("B needs Minecraft 1.21.2 or newer. This pack would have 1.21.1."),
        ),
        (rule("missing", "optional", "[1.0,)"), None),
        (
            rule("neoforge", "required", "[21.1.90,)"),
            Some("B needs NeoForge 21.1.90 or newer. This pack would have 21.1.77."),
        ),
        (
            rule("a", "optional", "[3.0,)"),
            Some("B needs A 3.0 or newer. This pack would have 2.0."),
        ),
        (
            rule("a", "incompatible", "[1.0,)"),
            Some("B doesn't work with A 1.0 or newer. This pack would have 2.0."),
        ),
    ] {
        let mut s = Shop::new(Loader::NeoForge).await;
        s.sell("a", 1, neoforge("a", "2.0", "", "1.0"), json!([]))
            .await;
        s.sell("b", 1, neoforge("b", "1.0", "", "1.0"), json!([]))
            .await;
        let pack = s.pack_with(&["a", "b"]).await;
        s.sell("b", 2, neoforge("b", "2.0", &rules, "1.0"), json!([]))
            .await;
        s.open().await;
        let report = s.check(&pack).await;
        let reasons: Vec<&str> = report.updates[0].reasons.iter().map(|r| &**r).collect();
        assert_eq!(reasons, reason.into_iter().collect::<Vec<_>>());
    }
}

#[tokio::test]
async fn checks_quilt_mods() {
    let quilt = |id: &str, version: &str, more: Value| {
        let mut info = json!({ "id": id, "version": version, "metadata": { "name": "Name" } });
        let map = info.as_object_mut().unwrap();
        map.extend(more.as_object().unwrap().clone());
        // Quilt ignores the Fabric file when there is one of its own.
        jar(&[
            (
                "quilt.mod.json",
                json!({ "quilt_loader": info }).to_string().as_bytes(),
            ),
            (
                "fabric.mod.json",
                br#"{"id":"x","version":"1","depends":{"nothing":"*"}}"#,
            ),
        ])
    };
    // Like Quilted Fabric API, "a" stands in for another mod with its own version.
    let provides = json!({ "provides": [{ "id": "fabric-api", "version": "0.100.0" }, "old_a"] });
    let missing = "B needs lost, which isn't in this pack.";
    for (depends, breaks, reason) in [
        (
            json!(["a", "org.example:old_a", "quilt_loader"]),
            json!([]),
            None,
        ),
        (
            json!([{ "id": "fabric-api", "versions": ">=0.99" }]),
            json!([]),
            None,
        ),
        (json!([{ "id": "a", "versions": "7.1" }]), json!([]), None),
        (
            json!([{ "id": "a", "versions": "6.0" }]),
            json!([]),
            Some("B needs A 6.x. This pack would have 7.5.0."),
        ),
        (
            json!([{ "id": "a", "versions": { "all": [">=7", { "any": ["<7.2", ">=7.5"] }] } }]),
            json!([]),
            None,
        ),
        (
            json!([{ "id": "fabric-api", "versions": { "all": [">=0.99", "<0.100"] } }]),
            json!([]),
            Some("B needs A 0.99 or newer and older than 0.100. This pack would have 0.100.0."),
        ),
        (json!(["lost"]), json!([]), Some(missing)),
        (json!([["lost", "a"]]), json!([]), None),
        (json!([{ "id": "lost", "unless": "a" }]), json!([]), None),
        (json!([{ "id": "lost", "optional": true }]), json!([]), None),
        (
            json!([]),
            json!([{ "id": "a", "versions": "<8" }]),
            Some("B doesn't work with A older than 8. This pack would have 7.5.0."),
        ),
        (json!([]), json!([{ "id": "a", "unless": "b" }]), None),
    ] {
        let mut s = Shop::new(Loader::Quilt).await;
        s.sell("a", 1, quilt("a", "7.5.0", provides.clone()), json!([]))
            .await;
        s.sell("b", 1, quilt("b", "1.0", json!({})), json!([]))
            .await;
        let pack = s.pack_with(&["a", "b"]).await;
        let rules = json!({ "depends": depends, "breaks": breaks });
        s.sell("b", 2, quilt("b", "2.0", rules.clone()), json!([]))
            .await;
        s.open().await;
        let report = s.check(&pack).await;
        assert_eq!(report.already_broken, [""; 0]);
        let reasons: Vec<&str> = report.updates[0].reasons.iter().map(|r| &**r).collect();
        assert_eq!(reasons, reason.into_iter().collect::<Vec<_>>(), "{rules}");
    }
}

#[tokio::test]
async fn says_so_when_a_mod_has_no_readable_rules() {
    let mut s = Shop::new(Loader::Fabric).await;
    s.sell("a", 1, jar(&[("mcmod.info", b"old")]), json!([]))
        .await;
    let pack = s.pack_with(&["a"]).await;
    s.sell("a", 2, jar(&[("mcmod.info", b"new")]), json!([]))
        .await;
    s.open().await;
    let report = s.check(&pack).await;
    assert_eq!(risks(&report), [("A", Risk::NeedsALook)]);
    assert!(report.updates[0].reasons[0].contains("wasn't checked"));
}

#[tokio::test]
async fn offers_test_versions_only_to_those_who_use_them() {
    let mut s = Shop::new(Loader::Fabric).await;
    let mut old = s
        .sell("a", 1, fabric("a", "1.0", json!({})), json!([]))
        .await;
    let pack = s.pack_with(&["a"]).await;
    let mut beta = s
        .sell("a", 2, fabric("a", "2.0", json!({})), json!([]))
        .await;
    beta["version_type"] = json!("beta");
    let hash = pack.files[0].sha512.clone();
    let answer = |body: Value| ResponseTemplate::new(200).set_body_json(body);
    let update = || Mock::given(path("/version_files/update"));
    update()
        .and(body_partial_json(json!({ "version_types": ["release"] })))
        .respond_with(answer(json!({ &hash: old })))
        .mount(&s.w.server)
        .await;
    update()
        .respond_with(answer(json!({ &hash: beta })))
        .mount(&s.w.server)
        .await;
    for (kind, expected) in [("release", 0), ("beta", 1)] {
        old["version_type"] = json!(kind);
        let current = Mock::given(path("/version_files"))
            .respond_with(answer(json!({ &hash: old })))
            .mount_as_scoped(&s.w.server)
            .await;
        assert_eq!(s.check(&pack).await.updates.len(), expected, "{kind}");
        drop(current);
    }
}

#[tokio::test]
async fn finishes_or_undoes_a_change_that_was_cut_short() {
    let mut s = Shop::new(Loader::Fabric).await;
    s.sell("a", 1, fabric("a", "1.0", json!({})), json!([]))
        .await;
    let pack = s.pack_with(&["a"]).await;
    let folder = s.folder(&pack);
    // As if the power went out after the new mods folder was put in place.
    fs::create_dir_all(folder.join(".swap/new")).unwrap();
    fs::create_dir_all(folder.join(".swap/old")).unwrap();
    fs::copy(folder.join("pack.json"), folder.join(".swap/pack.json")).unwrap();
    fs::rename(folder.join("files/mods"), folder.join(".swap/old/mods")).unwrap();
    s.write(&pack, "mods/half.jar", "");
    fs::write(folder.join("pack.json"), "{").unwrap();
    fs::create_dir_all(folder.join("backups/.tmp-x")).unwrap();

    let store = Store::open(s.w.dir.path().join("packs")).unwrap();
    assert_eq!(store.get(&pack.id).unwrap(), pack);
    assert_eq!(s.mods(&pack), ["a-1.jar"]);
    assert!(!folder.join(".swap").exists());
    assert!(!folder.join("backups/.tmp-x").exists());
}

#[tokio::test]
async fn keeps_five_automatic_backups_and_all_others() {
    let s = Shop::new(Loader::Fabric).await;
    let pack = s.pack_with(&[]).await;
    let first = s.w.store.back_up(&pack.id).unwrap();
    for _ in 0..7 {
        s.w.store.restore(&pack.id, &first.id, false).unwrap();
    }
    let all = s.w.store.backups(&pack.id).unwrap();
    assert_eq!(all.iter().filter(|b| !b.by_hand).count(), 5);
    assert_eq!(all.last(), Some(&first));
    assert!(s.w.store.restore(&pack.id, "../..", false).is_err());
}

#[tokio::test]
async fn names_the_mod_that_crashed_after_an_update() {
    let mut s = Shop::new(Loader::Fabric).await;
    s.sell("a", 1, fabric("a", "1.0", json!({})), json!([]))
        .await;
    s.sell("b", 1, fabric("b", "1.0", json!({})), json!([]))
        .await;
    let pack = s.pack_with(&["a", "b"]).await;
    s.sell("a", 2, fabric("a", "2.0", json!({})), json!([]))
        .await;
    s.open().await;
    assert!(s.w.store.last_run(&pack.id).unwrap().is_none());

    s.write(&pack, "logs/latest.log", "Sound engine started");
    let old = fs::File::options()
        .write(true)
        .open(s.w.file(&pack, "logs/latest.log"))
        .unwrap();
    let an_hour_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
    old.set_modified(an_hour_ago).unwrap();
    s.check(&pack).await;
    s.apply(&pack, &["mods/a-1.jar"]).unwrap();
    let run = || s.w.store.last_run(&pack.id).unwrap().unwrap();
    assert_eq!(run().state, RunState::NotPlayed);

    s.write(&pack, "logs/latest.log", "Sound engine started\nStopping!");
    assert_eq!(run().state, RunState::Fine);

    s.write(
        &pack,
        "logs/latest.log",
        "Loading\nCrash report saved to: x",
    );
    s.write(
        &pack,
        "crash-reports/crash-2026.txt",
        "Description: Initializing game\n\njava.lang.NullPointerException: oh no\n\
         \tat knot//com.a.Main.start(Main.java:3)\n\tat knot//com.b.Main.go(Main.java:9)\n\n\
         A detailed walkthrough of the error\n",
    );
    let crash = run();
    assert_eq!(
        (crash.state, crash.reached_menu),
        (RunState::Crashed, false)
    );
    let suspect = |title: &str, updated| Suspect {
        title: title.into(),
        updated,
    };
    assert_eq!(crash.suspects, [suspect("A", true), suspect("B", false)]);
    assert!(crash.details.contains("NullPointerException"));

    // Undoing the update also ends the watch.
    s.w.store
        .restore(&pack.id, &crash.backup.id, false)
        .unwrap();
    assert!(s.w.store.last_run(&pack.id).unwrap().is_none());
}

#[tokio::test]
async fn safe_updates_are_also_safe_without_the_others() {
    let mut s = Shop::new(Loader::Fabric).await;
    s.sell("a", 1, fabric("a", "1.0", json!({})), json!([]))
        .await;
    s.sell("b", 1, fabric("b", "1.0", json!({})), json!([]))
        .await;
    s.sell("c", 1, fabric("c", "1.0", json!({})), json!([]))
        .await;
    let pack = s.pack_with(&["a", "b", "c"]).await;
    let troubled = json!({ "conflicts": { "c": "*" } });
    s.sell("a", 2, fabric("a", "2.0", troubled), json!([]))
        .await;
    let needs_a = json!({ "depends": { "a": ">=2.0" } });
    s.sell("b", 2, fabric("b", "2.0", needs_a), json!([])).await;
    s.open().await;
    let report = s.check(&pack).await;
    assert_eq!(
        risks(&report),
        [("A", Risk::NeedsALook), ("B", Risk::NeedsALook)]
    );
    assert!(report.updates[1].reasons[0].contains("B needs A 2.0 or newer"));
}

/// Checks a real pack with old versions against the real Modrinth.
/// Everything Modrinth has of a mod for Minecraft 1.21.1, newest first.
async fn live_versions(project: &str, loader: Loader) -> Vec<Value> {
    let url = format!("https://api.modrinth.com/v2/project/{project}/version");
    let query = [
        ("loaders", format!("[\"{}\"]", loader.accepted_tags()[0])),
        ("game_versions", "[\"1.21.1\"]".to_owned()),
    ];
    let client = reqwest::Client::builder().user_agent("Packyard tests");
    let request = client.build().unwrap().get(url).query(&query);
    request.send().await.unwrap().json().await.unwrap()
}

fn live_file(title: &str, version: &Value) -> PackFile {
    let file = &version["files"][0];
    let text = |v: &Value| v.as_str().unwrap().to_owned();
    PackFile {
        path: format!("mods/{}", text(&file["filename"])),
        title: title.into(),
        version_number: Some(text(&version["version_number"])),
        project_id: Some(text(&version["project_id"])),
        version_id: Some(text(&version["id"])),
        icon_url: None,
        url: text(&file["url"]),
        sha1: text(&file["hashes"]["sha1"]),
        sha512: text(&file["hashes"]["sha512"]),
        size: file["size"].as_u64().unwrap(),
        automatic: false,
        pinned: false,
        dependencies: serde_json::from_value(version["dependencies"].clone()).unwrap(),
    }
}

/// Iris only works with some versions of Sodium. When the player keeps an old Iris,
/// Sodium may only go as far as that one allows.
#[tokio::test]
#[ignore = "needs the internet"]
async fn live_stops_at_the_newest_version_that_works() {
    let dir = TempDir::new().unwrap();
    let api = Api::new(Endpoints::default()).unwrap();
    let store = Store::open(dir.path().join("packs")).unwrap();
    let is_release = |v: &&Value| v["version_type"] == "release";
    let iris = live_versions("iris", Loader::Fabric).await;
    let sodium = live_versions("sodium", Loader::Fabric).await;
    let (mut packs, mut held_back) = (0, 0);
    for iris in iris.iter().filter(is_release).skip(1) {
        // The oldest Sodium that this Iris works with.
        for sodium in sodium.iter().filter(is_release).rev() {
            let mut pack = store
                .create(&api, "Old", "1.21.1", Loader::Fabric, None)
                .await
                .unwrap();
            let folder = store.folder(&pack.id).unwrap();
            pack.files = vec![live_file("iris", iris), live_file("sodium", sodium)];
            pack.files[0].pinned = true;
            download_all(&api, &pack.files, &folder.join("files"), &quiet)
                .await
                .unwrap();
            write_pack(&folder, &pack).unwrap();
            let started = std::time::Instant::now();
            let report = store.check_updates(&api, &pack.id, &quiet).await.unwrap();
            if !report.already_broken.is_empty() {
                continue;
            }
            packs += 1;
            println!("Iris {}, {:?}", iris["version_number"], started.elapsed());
            for u in &report.updates {
                println!("  {u:?}");
            }
            let update = report.updates.iter().find(|u| u.title == "sodium");
            if let Some(update) = update.filter(|u| u.risk != Risk::WouldBreak) {
                held_back += usize::from(update.newer.is_some());
                store
                    .apply_updates(&pack.id, std::slice::from_ref(&update.key))
                    .unwrap();
                let again = store.check_updates(&api, &pack.id, &quiet).await.unwrap();
                assert_eq!(again.already_broken, [""; 0]);
                let left = again.updates.iter().find(|u| u.title == "sodium");
                assert!(left.is_none_or(|u| u.risk == Risk::WouldBreak), "{left:?}");
            }
            break;
        }
    }
    println!("{held_back} of {packs} packs got an older Sodium than the newest");
    assert!(packs > 0);
}

#[tokio::test]
#[ignore = "needs the internet"]
async fn live_update_an_old_pack() {
    let dir = TempDir::new().unwrap();
    let api = Api::new(Endpoints::default()).unwrap();
    let store = Store::open(dir.path().join("packs")).unwrap();
    for (loader, projects) in [
        (Loader::Fabric, ["sodium", "iris", "modmenu", "lithium"]),
        (Loader::NeoForge, ["sodium", "iris", "jade", "jei"]),
    ] {
        let mut pack = store
            .create(&api, "Old", "1.21.1", loader, None)
            .await
            .unwrap();
        let folder = store.folder(&pack.id).unwrap();
        for project in projects {
            let all = live_versions(project, loader).await;
            let mut releases = all.iter().filter(|v| v["version_type"] == "release");
            // The oldest full release.
            let old = releases.next_back().or(all.last()).unwrap();
            pack.files.push(live_file(project, old));
        }
        download_all(&api, &pack.files, &folder.join("files"), &quiet)
            .await
            .unwrap();
        write_pack(&folder, &pack).unwrap();

        let report = store.check_updates(&api, &pack.id, &quiet).await.unwrap();
        println!("{} {}", loader.name(), pack.loader_version);
        for u in &report.updates {
            println!(
                "  {} {:?} -> {}: {:?} {:?}, adds {:?}",
                u.title, u.from, u.to, u.risk, u.reasons, u.also_adds
            );
        }
        println!("  already broken: {:?}", report.already_broken);
        println!("  not checked: {:?}", report.unchecked);
        assert!(!report.updates.is_empty());
        // These mods are known to work together, so anything found is a mistake.
        assert_eq!(report.already_broken, [""; 0]);
        let usable: Vec<String> = report
            .updates
            .iter()
            .filter(|u| u.risk != Risk::WouldBreak)
            .map(|u| u.key.clone())
            .collect();
        let applied = store.apply_updates(&pack.id, &usable).unwrap();
        let again = store.check_updates(&api, &pack.id, &quiet).await.unwrap();
        // Those that got an older version still have the newest one waiting.
        let left = |u: &&Update| u.risk == Risk::WouldBreak || u.newer.is_some();
        assert_eq!(
            again.updates.len(),
            report.updates.iter().filter(left).count()
        );
        let back = store.restore(&pack.id, &applied.backup.id, true).unwrap();
        assert_eq!(back, pack);
    }
}

#[tokio::test]
async fn updates_a_resource_pack_under_its_old_name() {
    let mut s = Shop::new(Loader::Fabric).await;
    let old = s.sell("a", 1, b"old look".to_vec(), json!([])).await;
    s.sell("b", 1, fabric("b", "1.0", json!({})), json!([]))
        .await;
    let mut pack = s.pack_with(&["a", "b"]).await;
    s.write(&pack, "resourcepacks/A 1.zip", "old look");
    s.write(&pack, "resourcepacks/by hand.zip", "mine");
    fs::remove_file(s.w.file(&pack, "mods/a-1.jar")).unwrap();
    pack.files[0].path = "resourcepacks/A 1.zip".into();
    write_pack(&s.folder(&pack), &pack).unwrap();
    s.sell("a", 2, b"new look".to_vec(), json!([])).await;
    s.sell("b", 2, fabric("b", "2.0", json!({})), json!([]))
        .await;
    for version in s.versions.values_mut().chain(s.newest.values_mut()) {
        if version["project_id"] == old["project_id"] {
            version["loaders"] = json!(["minecraft"]);
        }
    }
    s.open().await;
    let off = ["mods/b-1.jar".to_owned()];
    let pack = s.w.store.switch(&pack.id, &off, false).unwrap().pack;

    let report = s.check(&pack).await;
    assert_eq!(risks(&report), [("A", Risk::Safe)]);
    let unchecked = &report.unchecked[0];
    assert_eq!(
        (unchecked.title.as_str(), unchecked.reason.as_str()),
        ("B", "It is switched off")
    );

    let applied = s.apply(&pack, &["resourcepacks/A 1.zip"]).unwrap();
    let file = &applied.pack.files[0];
    assert_eq!(file.path, "resourcepacks/A 1.zip");
    assert_eq!(file.version_number.as_deref(), Some("2.0"));
    let read = |at| s.read(&pack, at).unwrap();
    assert_eq!(read("resourcepacks/A 1.zip"), "new look");
    assert_eq!(read("resourcepacks/by hand.zip"), "mine");
    assert_eq!(s.mods(&pack), ["b-1.jar.disabled"]);

    s.w.store
        .restore(&pack.id, &applied.backup.id, false)
        .unwrap();
    assert_eq!(read("resourcepacks/A 1.zip"), "old look");
}

/// A mod that is off can't break anything, and can't help anything either.
#[tokio::test]
async fn ignores_the_rules_of_mods_that_are_off() {
    let mut s = Shop::new(Loader::Fabric).await;
    let needs_b = json!({ "depends": { "b": "*" } });
    s.sell("a", 1, fabric("a", "1.0", needs_b), json!([])).await;
    s.sell("b", 1, fabric("b", "1.0", json!({})), json!([]))
        .await;
    let pack = s.pack_with(&["a", "b"]).await;
    s.open().await;
    let switch = |path: &str, on| {
        let paths = [path.to_owned()];
        s.w.store.switch(&pack.id, &paths, on).unwrap()
    };
    switch("mods/b-1.jar", false);
    assert_eq!(s.check(&pack).await.already_broken.len(), 1);
    switch("mods/a-1.jar", false);
    assert!(s.check(&pack).await.already_broken.is_empty());
}
