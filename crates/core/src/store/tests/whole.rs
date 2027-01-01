use std::collections::HashMap;

use super::*;
use crate::{ChangeKind, NewPack, Source, WholeChoices, WholeReport, share_code};

/// A fake Modrinth where every mod can have several versions, and pack files made
/// of those.
struct Shop {
    w: World,
    /// By a name such as `a1`: the version, and what is in its file.
    versions: HashMap<String, (Value, Vec<u8>)>,
}

/// Share codes only hold ids of eight characters.
fn long(name: &str) -> String {
    format!("{name:0>8}")
}

impl Shop {
    async fn new() -> Self {
        let w = World::new().await;
        w.titles(&["a", "b", "c", "d", "e"]).await;
        Self {
            w,
            versions: HashMap::new(),
        }
    }

    /// Sells version `number` of a mod, which came out on that day.
    async fn sell(&mut self, project: &str, number: u32, minecraft: &str, rules: Value) {
        let name = format!("{project}{number}");
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        let info = json!({
            "schemaVersion": 1, "id": project, "version": format!("{number}.0"), "depends": rules,
        });
        zip.write_all(info.to_string().as_bytes()).unwrap();
        let body = zip.finish().unwrap().into_inner();
        let version = json!({
            "id": long(&name), "project_id": project, "version_number": format!("{number}.0"),
            "version_type": "release", "date_published": format!("2026-01-{number:02}T00:00:00Z"),
            "game_versions": [minecraft], "loaders": ["fabric"], "dependencies": [],
            "files": [{
                "url": format!("{}/files/{name}.jar", self.w.server.uri()),
                "filename": format!("{name}.jar"), "primary": true, "size": body.len(),
                "hashes": { "sha1": "", "sha512": hex::encode(Sha512::digest(&body)) },
            }],
        });
        self.versions.insert(name, (version, body));
    }

    async fn open(&self) {
        let all = || self.versions.values();
        let by_hash: serde_json::Map<String, Value> = all()
            .map(|(v, _)| {
                let hash = v["files"][0]["hashes"]["sha512"].as_str().unwrap();
                (hash.to_owned(), v.clone())
            })
            .collect();
        Mock::given(method("POST"))
            .and(path("/version_files"))
            .respond_with(ResponseTemplate::new(200).set_body_json(by_hash))
            .mount(&self.w.server)
            .await;
        let list: Vec<&Value> = all().map(|(v, _)| v).collect();
        self.w.get("/versions", json!(list)).await;
        for project in ["a", "b", "c", "d", "e"] {
            let own: Vec<&&Value> = list.iter().filter(|v| v["project_id"] == project).collect();
            let at = format!("/project/{project}/version");
            self.w.get(&at, json!(own)).await;
        }
        for (name, (_, body)) in &self.versions {
            Mock::given(path(format!("/files/{name}.jar")))
                .respond_with(ResponseTemplate::new(200).set_body_bytes(body.clone()))
                .mount(&self.w.server)
                .await;
        }
    }

    /// A pack file with these mods and other files.
    fn file(&self, name: &str, minecraft: &str, mods: &[&str], other: &[(&str, &str)]) -> PathBuf {
        let files: Vec<Value> = mods
            .iter()
            .map(|m| {
                let f = &self.versions[*m].0["files"][0];
                json!({
                    "path": format!("mods/{m}.jar"), "hashes": f["hashes"],
                    "downloads": [f["url"]], "fileSize": f["size"],
                })
            })
            .collect();
        let index = json!({
            "formatVersion": 1, "game": "minecraft", "versionId": name, "name": "Pack",
            "dependencies": { "minecraft": minecraft, "fabric-loader": "0.16.14" },
            "files": files,
        });
        let index = index.to_string();
        let mut all = vec![("modrinth.index.json".to_owned(), index.as_bytes())];
        for (at, body) in other {
            all.push((format!("overrides/{at}"), body.as_bytes()));
        }
        let all: Vec<(&str, &[u8])> = all.iter().map(|(n, b)| (n.as_str(), *b)).collect();
        self.w.zip_of(&format!("{name}.mrpack"), &all)
    }

    async fn install(&self, file: &Path) -> Pack {
        self.w
            .store
            .import(&self.w.api, file, &quiet)
            .await
            .unwrap()
    }

    async fn check(&self, pack: &Pack, file: PathBuf) -> WholeReport {
        let new = NewPack::File(file);
        let check = self.w.store.check_whole(&self.w.api, &pack.id, new, &quiet);
        check.await.unwrap()
    }

    fn apply(&self, pack: &Pack, choices: WholeChoices) -> WholeAppliedPack {
        let applied = self.w.store.apply_whole(&pack.id, choices).unwrap();
        assert_eq!(self.w.store.get(&pack.id).unwrap(), applied.pack);
        // What the pack lists is what is there.
        let mut listed: Vec<String> = applied.pack.files.iter().map(|f| f.path.clone()).collect();
        listed.retain(|p| p.starts_with("mods/"));
        listed.sort();
        assert_eq!(listed, self.mods(&applied.pack));
        self.w.assert_no_work(pack);
        applied
    }

    fn mods(&self, pack: &Pack) -> Vec<String> {
        let folder = fs::read_dir(self.w.file(pack, "mods")).unwrap();
        let names = folder.map(|e| e.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<String> = names.map(|n| format!("mods/{n}")).collect();
        names.sort();
        names
    }

    fn write(&self, pack: &Pack, at: &str, body: impl AsRef<[u8]>) {
        let file = self.w.file(pack, at);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, body).unwrap();
    }

    fn read(&self, pack: &Pack, at: &str) -> Option<String> {
        fs::read_to_string(self.w.file(pack, at)).ok()
    }

    /// Puts a mod in the folder, as a player does.
    fn drop_in(&self, pack: &Pack, name: &str) {
        self.write(pack, &format!("mods/{name}.jar"), &self.versions[name].1);
    }

    fn take_out(&self, pack: &Pack, name: &str) {
        fs::remove_file(self.w.file(pack, &format!("mods/{name}.jar"))).unwrap();
    }
}

type WholeAppliedPack = crate::WholeApplied;

impl World {
    fn assert_no_work(&self, pack: &Pack) {
        let packs = self.dir.path().join("packs");
        assert!(!packs.join(format!(".updates/{}-whole", pack.id)).exists());
        assert!(!packs.join(&pack.id).join(".swap").exists());
    }
}

fn changes(report: &WholeReport) -> Vec<(ChangeKind, &str)> {
    let all = report.changes.iter();
    all.map(|c| (c.kind, c.title.as_str())).collect()
}

const MC: &str = "1.21.1";

#[tokio::test]
async fn updates_a_pack_and_keeps_what_the_player_did() {
    let mut s = Shop::new().await;
    for (project, number) in [("a", 1), ("a", 2), ("b", 1), ("c", 1), ("d", 1), ("e", 1)] {
        s.sell(project, number, MC, json!({})).await;
    }
    s.open().await;
    let old = s.file(
        "1",
        MC,
        &["a1", "b1", "c1"],
        &[
            ("config/same.txt", "1"),
            ("config/mine.txt", "1"),
            ("config/gone.txt", "1"),
            ("extra/deep/x.txt", "1"),
            ("options.txt", "pack"),
            ("saves/Map/level.dat", "map 1"),
        ],
    );
    let new = s.file(
        "2",
        MC,
        &["a2", "c1", "d1"],
        &[
            ("config/same.txt", "2"),
            ("config/mine.txt", "2"),
            ("config/new.txt", "2"),
            ("extra/deep/x.txt", "2"),
            ("options.txt", "pack 2"),
            ("saves/Map/level.dat", "map 2"),
        ],
    );
    let pack = s.install(&old).await;
    s.take_out(&pack, "c1");
    s.drop_in(&pack, "e1");
    s.write(&pack, "config/mine.txt", "mine");
    s.write(&pack, "config/own.txt", "own");
    s.write(&pack, "options.txt", "keys");
    s.write(&pack, "saves/Map/level.dat", "played");

    let before = s.mods(&pack);
    let report = s.check(&pack, new.clone()).await;
    assert_eq!(s.mods(&pack), before, "a check changes nothing");
    use ChangeKind::*;
    assert_eq!(
        changes(&report),
        [(Updated, "A"), (Removed, "B"), (Added, "D")]
    );
    assert_eq!(
        (report.from.version, report.to.version),
        ("1".into(), "2".into())
    );
    assert_eq!(
        (report.yours, report.stays_out),
        (vec!["E".into()], vec!["C".into()])
    );
    assert_eq!((report.settings, report.settings_kept), (4, 1));
    assert!(report.left_out.is_empty() && report.warnings.is_empty());

    let applied = s.apply(&pack, WholeChoices::default());
    assert_eq!(s.mods(&pack), ["mods/a2.jar", "mods/d1.jar", "mods/e1.jar"]);
    assert_eq!(
        (applied.pack.version.as_str(), &applied.pack.id),
        ("2", &pack.id)
    );
    let read = |at| s.read(&pack, at);
    for (at, body) in [
        ("config/same.txt", Some("2")),
        ("config/mine.txt", Some("mine")),
        ("config/gone.txt", None),
        ("config/new.txt", Some("2")),
        ("config/own.txt", Some("own")),
        ("extra/deep/x.txt", Some("2")),
        ("options.txt", Some("keys")),
        ("saves/Map/level.dat", Some("played")),
    ] {
        assert_eq!(read(at).as_deref(), body, "{at}");
    }

    // The same pack again has nothing new, and what was removed stays away.
    let again = s.check(&pack, new).await;
    assert!(again.changes.is_empty() && again.settings == 0, "{again:?}");
    assert_eq!(again.stays_out, ["C"]);

    // Undoing it puts everything back, also in folders backups usually skip.
    let back = s.w.store.restore(&pack.id, &applied.backup.id, false);
    assert_eq!(back.unwrap(), pack);
    assert_eq!(s.mods(&pack), before);
    assert_eq!(read("config/gone.txt").as_deref(), Some("1"));
    assert_eq!(read("extra/deep/x.txt").as_deref(), Some("1"));
    let latest = s.w.store.backups(&pack.id).unwrap()[0].clone();
    s.w.store.restore(&pack.id, &latest.id, false).unwrap();
    assert_eq!(read("extra/deep/x.txt").as_deref(), Some("2"));
}

#[tokio::test]
async fn can_take_the_settings_of_the_pack() {
    let s = Shop::new().await;
    s.open().await;
    let old = s.file("1", MC, &[], &[("config/a.txt", "1"), ("mods/x.txt", "")]);
    let new = s.file("2", MC, &[], &[("config/a.txt", "2"), ("mods/x.txt", "")]);
    let pack = s.install(&old).await;
    s.write(&pack, "config/a.txt", "mine");
    assert_eq!(s.check(&pack, new).await.settings_kept, 1);
    fs::remove_file(s.w.file(&pack, "mods/x.txt")).unwrap();
    let choices = WholeChoices {
        pack_settings: true,
        ..WholeChoices::default()
    };
    s.w.store.apply_whole(&pack.id, choices).unwrap();
    assert_eq!(s.read(&pack, "config/a.txt").as_deref(), Some("2"));
}

#[tokio::test]
async fn gives_up_only_the_choices_that_break_the_pack() {
    let mut s = Shop::new().await;
    s.sell("a", 1, MC, json!({})).await;
    s.sell("a", 3, MC, json!({})).await;
    s.sell("a", 5, MC, json!({})).await;
    s.sell("b", 1, MC, json!({})).await;
    s.sell("c", 1, MC, json!({})).await;
    // This one needs the mod the player removed, and an older one than they have.
    s.sell("c", 2, MC, json!({ "b": "*", "a": "<5" })).await;
    s.sell("d", 1, MC, json!({ "a": "<3" })).await;
    s.sell("e", 1, MC, json!({ "missing": "*" })).await;
    s.open().await;
    let pack = s.install(&s.file("1", MC, &["a1", "b1", "c1"], &[])).await;
    s.take_out(&pack, "a1");
    s.take_out(&pack, "b1");
    for name in ["a5", "e1"] {
        s.drop_in(&pack, name);
    }

    // A newer version of the player's own choice stays when it can.
    let calm = s
        .check(&pack, s.file("2", MC, &["a3", "b1", "c1"], &[]))
        .await;
    assert!(calm.changes.is_empty(), "{calm:?}");
    assert_eq!(calm.stays_out, ["B"]);
    // E was broken before, so the update isn't to blame.
    assert_eq!(calm.yours, ["E"]);

    let new = s.file("3", MC, &["a3", "b1", "c2"], &[]);
    let report = s.check(&pack, new).await;
    use ChangeKind::*;
    assert_eq!(
        changes(&report),
        [(Updated, "A"), (Added, "B"), (Updated, "C")]
    );
    s.apply(&pack, WholeChoices::default());
    assert_eq!(
        s.mods(&pack),
        ["mods/a3.jar", "mods/b1.jar", "mods/c2.jar", "mods/e1.jar"]
    );

    // A mod of the player that doesn't work with the new version is left out.
    let pack = s.install(&s.file("1", MC, &["a1"], &[])).await;
    s.drop_in(&pack, "d1");
    let report = s.check(&pack, s.file("2", MC, &["a3"], &[])).await;
    assert_eq!(report.left_out[0].title, "D");
    assert!(report.left_out[0].reason.contains("needs A"), "{report:?}");
    let applied = s.apply(&pack, WholeChoices::default());
    assert_eq!(applied.left_out.len(), 1);
    assert_eq!(s.mods(&pack), ["mods/a3.jar"]);
}

#[tokio::test]
async fn keeps_a_mod_the_pack_dropped_if_another_needs_it() {
    let mut s = Shop::new().await;
    s.sell("a", 1, MC, json!({})).await;
    s.sell("b", 1, MC, json!({ "a": "*" })).await;
    s.open().await;
    let pack = s.install(&s.file("1", MC, &["a1"], &[])).await;
    s.drop_in(&pack, "b1");
    let report = s.check(&pack, s.file("2", MC, &[], &[])).await;
    assert!(
        report.changes.is_empty() && report.left_out.is_empty(),
        "{report:?}"
    );
    assert_eq!(report.yours, ["A", "B"]);
}

#[tokio::test]
async fn finds_the_players_mods_for_a_new_minecraft() {
    let mut s = Shop::new().await;
    s.sell("a", 1, MC, json!({})).await;
    s.sell("a", 2, "26.1", json!({})).await;
    s.sell("b", 1, MC, json!({})).await;
    s.sell("b", 2, "26.1", json!({})).await;
    s.sell("c", 1, MC, json!({})).await;
    s.open().await;
    let pack = s.install(&s.file("1", MC, &["a1"], &[])).await;
    s.drop_in(&pack, "b1");
    s.drop_in(&pack, "c1");
    let report = s.check(&pack, s.file("2", "26.1", &["a2"], &[])).await;
    use ChangeKind::*;
    assert_eq!(changes(&report), [(Updated, "A"), (Updated, "B")]);
    assert_eq!(
        report.left_out[0].reason,
        "It has no version for Fabric 26.1"
    );
    let applied = s.apply(&pack, WholeChoices::default());
    assert_eq!(applied.pack.minecraft, "26.1");
    assert_eq!(s.mods(&pack), ["mods/a2.jar", "mods/b2.jar"]);
}

#[tokio::test]
async fn keeps_mods_switched_off() {
    let mut s = Shop::new().await;
    s.sell("a", 1, MC, json!({})).await;
    s.sell("a", 2, MC, json!({})).await;
    s.open().await;
    let pack = s.install(&s.file("1", MC, &["a1"], &[])).await;
    let pack = s.w.store.switch(&pack.id, &["mods/a1.jar".into()], false);
    let pack = pack.unwrap().pack;
    s.check(&pack, s.file("2", MC, &["a2"], &[])).await;
    s.apply(&pack, WholeChoices::default());
    assert_eq!(s.mods(&pack), ["mods/a2.jar.disabled"]);
}

#[tokio::test]
async fn compares_and_matches_with_a_friend() {
    let mut s = Shop::new().await;
    for (project, number) in [("a", 1), ("a", 2), ("b", 1), ("c", 1), ("d", 1)] {
        s.sell(project, number, MC, json!({})).await;
    }
    s.open().await;
    let friend = s.install(&s.file("2", MC, &["a1", "c1", "d1"], &[])).await;
    let code = s.w.store.share(&s.w.api, &friend.id).await.unwrap().code;
    let settings = [("config/a.txt", "1"), ("resourcepacks/p.zip", "p")];
    let pack = s
        .install(&s.file("1", MC, &["a2", "b1", "d1"], &settings))
        .await;
    s.write(&pack, "mods/private.jar", "not on Modrinth");
    let compare = || s.w.store.compare(&s.w.api, &pack.id, &code, &quiet);

    let report = compare().await.unwrap();
    use ChangeKind::*;
    assert_eq!(
        changes(&report),
        [(Updated, "A"), (Removed, "B"), (Added, "C")]
    );
    assert_eq!(report.changes[0].from.as_deref(), Some("2.0"));
    assert_eq!(report.changes[0].to.as_deref(), Some("1.0"));
    assert_eq!(report.unknown, ["private.jar"]);

    let choices = WholeChoices {
        keep_extra: true,
        ..WholeChoices::default()
    };
    let kept = s.apply(&pack, choices).pack;
    assert_eq!(kept.origin, pack.origin, "it is still the same modpack");
    assert!(s.mods(&pack).contains(&"mods/b1.jar".into()));
    compare().await.unwrap();
    s.apply(&pack, WholeChoices::default());
    assert_eq!(
        s.mods(&pack),
        [
            "mods/a1.jar",
            "mods/c1.jar",
            "mods/d1.jar",
            "mods/private.jar"
        ]
    );
    assert_eq!(s.read(&pack, "config/a.txt").as_deref(), Some("1"));
    assert!(s.w.file(&pack, "resourcepacks/p.zip").is_file());
    let report = compare().await.unwrap();
    assert!(report.changes.is_empty(), "{report:?}");
}

#[tokio::test]
async fn a_code_updates_the_mods_and_leaves_the_rest() {
    let mut s = Shop::new().await;
    for (project, number) in [("a", 1), ("a", 2), ("b", 1)] {
        s.sell(project, number, MC, json!({})).await;
    }
    s.open().await;
    let files = [("config/a.txt", "1"), ("mods/private.jar", "x")];
    let pack = s.install(&s.file("1", MC, &["a1", "b1"], &files)).await;
    let entry = |id: &str| share_code::Entry::new("mods", false, &long(id)).unwrap();
    let code = share_code::write(&share_code::Contents {
        name: "Pack".into(),
        minecraft: MC.into(),
        loader: Loader::Fabric,
        loader_version: "0.16.14".into(),
        files: vec![entry("a2")],
    });
    let new = NewPack::Code(code.unwrap());
    let check = s.w.store.check_whole(&s.w.api, &pack.id, new, &quiet);
    let report = check.await.unwrap();
    use ChangeKind::*;
    assert_eq!(changes(&report), [(Updated, "A"), (Removed, "B")]);
    assert_eq!((report.settings, report.settings_kept), (0, 0));
    let updated = s.apply(&pack, WholeChoices::default()).pack;
    assert_eq!(s.mods(&pack), ["mods/a2.jar", "mods/private.jar"]);
    assert!(matches!(
        updated.origin.unwrap().source,
        Source::Code { .. }
    ));

    // The settings are still known to be the pack's, so a later file updates them.
    s.check(&pack, s.file("3", MC, &["a2"], &[("config/a.txt", "3")]))
        .await;
    s.apply(&pack, WholeChoices::default());
    assert_eq!(s.read(&pack, "config/a.txt").as_deref(), Some("3"));
}

#[tokio::test]
async fn a_failed_or_outdated_update_changes_nothing() {
    let mut s = Shop::new().await;
    s.sell("a", 1, MC, json!({})).await;
    s.sell("a", 2, MC, json!({})).await;
    s.open().await;
    let pack = s.install(&s.file("1", MC, &["a1"], &[])).await;
    let apply = || s.w.store.apply_whole(&pack.id, WholeChoices::default());
    assert!(apply().is_err(), "without a check");
    s.check(&pack, s.file("2", MC, &["a2"], &[])).await;
    s.w.store.remove_file(&pack.id, "mods/a1.jar").unwrap();
    assert!(apply().unwrap_err().to_string().contains("changed since"));
    assert!(s.mods(&pack).is_empty());
    assert!(s.w.store.backups(&pack.id).unwrap().is_empty());

    let zip = s.w.zip_of("plain.zip", &[("mods/x.jar", b"x")]);
    let new = NewPack::File(zip);
    let check = s.w.store.check_whole(&s.w.api, &pack.id, new, &quiet);
    assert!(check.await.unwrap_err().to_string().contains(".mrpack"));
}

#[tokio::test]
async fn finds_newer_versions_of_a_modpack() {
    let w = World::new().await;
    let zip = w.zip(&w.index(json!([])), &[]);
    let version = |id: &str, kind: &str, day: u8, minecraft: &str| {
        let body = fs::read(&zip).unwrap();
        json!({
            "id": id, "project_id": "modpack", "version_number": id, "version_type": kind,
            "date_published": format!("2026-01-{day:02}T00:00:00Z"),
            "game_versions": [minecraft], "loaders": ["fabric"],
            "files": [{
                "url": format!("{}/good.mrpack", w.server.uri()), "filename": "good.mrpack",
                "primary": true, "size": body.len(),
                "hashes": { "sha1": "", "sha512": hex::encode(Sha512::digest(&body)) },
            }],
        })
    };
    let all = [
        version("older", "release", 1, MC),
        version("current", "release", 2, MC),
        version("next", "release", 3, MC),
        version("beta", "beta", 4, MC),
        version("other", "release", 5, "26.1"),
    ];
    w.get("/project/modpack/version", json!(all)).await;
    let pack = w.store.import(&w.api, &zip, &quiet).await.unwrap();
    let hash = all[1]["files"][0]["hashes"]["sha512"].as_str().unwrap();
    Mock::given(path("/version_files"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ hash: all[1] })))
        .mount(&w.server)
        .await;
    // It was imported from a file, but that file is on Modrinth.
    let newer = w
        .store
        .newer_versions(&w.api, &pack.id)
        .await
        .unwrap()
        .unwrap();
    let ids: Vec<&str> = newer.versions.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(ids, ["other", "beta", "next"]);
    assert_eq!(newer.best.as_deref(), Some("next"));

    w.get("/version/next", all[2].clone()).await;
    Mock::given(path("/good.mrpack"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(fs::read(&zip).unwrap()))
        .mount(&w.server)
        .await;
    let new = NewPack::Modrinth("next".into());
    w.store
        .check_whole(&w.api, &pack.id, new, &quiet)
        .await
        .unwrap();
    w.store
        .apply_whole(&pack.id, WholeChoices::default())
        .unwrap();
    let newer = w
        .store
        .newer_versions(&w.api, &pack.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(newer.versions.len(), 2);

    let own = w.pack().await;
    assert_eq!(w.store.newer_versions(&w.api, &own.id).await.unwrap(), None);
}

/// Updates a real modpack from an old version to the newest.
#[tokio::test]
#[ignore = "needs the internet"]
async fn live_update_a_whole_modpack() {
    let dir = TempDir::new().unwrap();
    let api = Api::new(Endpoints::default()).unwrap();
    let store = Store::open(dir.path().join("packs")).unwrap();
    let url = api.modrinth("/project/fabulously-optimized/version");
    let query = [("game_versions", format!("[\"{MC}\"]"))];
    let all: Vec<crate::Version> = api.get(url, &query).await.unwrap();
    let mut releases: Vec<_> = all.iter().filter(|v| v.version_type == "release").collect();
    releases.sort_by_key(|v| &v.date_published);
    let old = releases[0].id.clone();

    let temp = dir.path().join("old");
    fs::create_dir(&temp).unwrap();
    let version = api.version(&old).await.unwrap();
    let file = super::super::modpacks::fetch_pack_file(&api, &version, &temp).await;
    let pack = store.import(&api, &file.unwrap(), &quiet).await.unwrap();
    let game = store.game_folder(&pack.id).unwrap();
    fs::create_dir_all(game.join("saves/World")).unwrap();
    fs::write(game.join("saves/World/level.dat"), "mine").unwrap();
    let added = store.add(&api, &pack.id, crate::Kind::Mod, "jade", false, &quiet);
    added.await.unwrap();

    let newer = store.newer_versions(&api, &pack.id).await.unwrap().unwrap();
    let best = NewPack::Modrinth(newer.best.unwrap());
    let report = store
        .check_whole(&api, &pack.id, best, &quiet)
        .await
        .unwrap();
    println!("{report:#?}");
    assert!(!report.changes.is_empty());
    let applied = store
        .apply_whole(&pack.id, WholeChoices::default())
        .unwrap();
    assert!(applied.pack.files.iter().any(|f| f.title.contains("Jade")));
    let world = fs::read_to_string(game.join("saves/World/level.dat"));
    assert_eq!(world.unwrap(), "mine");
}

#[tokio::test]
async fn tells_what_the_player_added_to_a_modpack() {
    let mut s = Shop::new().await;
    for (project, number) in [("a", 1), ("a", 2), ("b", 1), ("e", 1)] {
        s.sell(project, number, MC, json!({})).await;
    }
    s.open().await;
    let pack = s.install(&s.file("1", MC, &["a1", "b1"], &[])).await;
    let yours = |id: String| {
        let (store, api) = (s.w.store.clone(), &s.w.api);
        async move { store.added_by_you(api, &id).await.unwrap() }
    };
    assert_eq!(yours(pack.id.clone()).await, Some(Vec::new()));

    // The player updates one of the pack's mods by hand, and adds another.
    let mut changed = s.w.store.get(&pack.id).unwrap();
    // The fake Modrinth names all it sells for any question, so the new mod isn't one.
    for (project, name) in [("a", "a2"), ("other", "e1")] {
        let mut file = changed.files[0].clone();
        file.project_id = Some(project.into());
        file.path = format!("mods/{name}.jar");
        file.sha512 = hex::encode(Sha512::digest(&s.versions[name].1));
        changed.files.retain(|f| f.project_id != file.project_id);
        changed.files.push(file);
    }
    let folder = s.w.dir.path().join("packs").join(&pack.id);
    fs::write(
        folder.join("pack.json"),
        serde_json::to_vec(&changed).unwrap(),
    )
    .unwrap();
    assert_eq!(
        yours(pack.id.clone()).await,
        Some(vec!["mods/e1.jar".to_owned()])
    );
}

#[tokio::test]
async fn says_nothing_about_a_pack_the_player_made() {
    let w = World::new().await;
    let pack = w.pack().await;
    let yours = w.store.added_by_you(&w.api, &pack.id).await.unwrap();
    assert_eq!(yours, None);
}

#[tokio::test]
async fn stops_using_its_own_java_when_the_new_version_of_the_pack_cannot_run_on_it() {
    let s = Shop::new().await;
    s.open().await;
    let old = s.file("1", "1.20.1", &[], &[("mods/x.txt", "")]);
    let new = s.file("2", "26.3", &[], &[("mods/x.txt", "")]);
    let pack = s.install(&old).await;
    let home = s.w.store.root.join("java-17");
    fs::create_dir_all(home.join("bin")).unwrap();
    fs::write(home.join("release"), "JAVA_VERSION=\"17.0.1\"\n").unwrap();
    let settings = crate::PackSettings {
        java: Some(home.join("bin").join("javaw.exe")),
        ..Default::default()
    };
    s.w.store.save_settings(&pack.id, &settings).unwrap();

    assert_eq!(s.check(&pack, new).await.old_java, Some(17));
    assert!(s.w.store.launch_options(&pack.id).unwrap().java.is_some());
    s.w.store
        .apply_whole(&pack.id, WholeChoices::default())
        .unwrap();
    assert_eq!(s.w.store.launch_options(&pack.id).unwrap().java, None);
}
