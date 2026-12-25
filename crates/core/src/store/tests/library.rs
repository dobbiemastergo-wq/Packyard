use super::{
    updates::{Shop, fabric},
    *,
};
use crate::{Filter, Origin, Source, Waiting};

#[tokio::test]
async fn copies_a_pack_with_its_settings_and_group() {
    let w = World::new().await;
    w.publish("a", json!([])).await;
    w.titles(&["a"]).await;
    let pack = w.pack().await;
    w.add(&pack, "a").await.unwrap();
    for (at, text) in [
        ("config/a.toml", "mine"),
        ("saves/World/level.dat", "world"),
        ("logs/latest.log", "log"),
    ] {
        fs::create_dir_all(w.file(&pack, at).parent().unwrap()).unwrap();
        fs::write(w.file(&pack, at), text).unwrap();
    }
    let folder = w.store.folder(&pack.id).unwrap();
    fs::write(folder.join("settings.json"), r#"{"memory":5}"#).unwrap();
    w.store.set_group(&pack.id, Some(" Friends ")).unwrap();

    let copy = async |worlds| {
        let copy = w.store.copy_pack(&pack.id, " Second ", worlds, &quiet);
        copy.await.unwrap()
    };
    let small = copy(false).await;
    assert_eq!(small.name, "Second");
    assert_ne!(small.id, pack.id);
    assert_eq!(small.files, w.store.get(&pack.id).unwrap().files);
    assert!(w.file(&small, "mods/a.jar").is_file());
    assert!(w.file(&small, "config/a.toml").is_file());
    assert!(!w.file(&small, "saves").exists());
    assert!(!w.file(&small, "logs").exists());
    assert_eq!(
        w.store.settings(&small.id).unwrap().own.memory,
        Some(Some(5))
    );

    let whole = copy(true).await;
    assert!(w.file(&whole, "saves/World/level.dat").is_file());
    let all = w.store.library().unwrap();
    assert_eq!(all[&whole.id].group.as_deref(), Some("Friends"));
    assert_eq!((all[&whole.id].worlds, all[&small.id].worlds), (1, 0));
    assert!(all[&pack.id].last_played.is_some());
    assert!(all[&whole.id].last_played.is_none());
    w.assert_tidy();
}

#[tokio::test]
async fn groups_are_gone_without_packs() {
    let w = World::new().await;
    let (one, two) = (w.pack().await, w.pack().await);
    let group = |pack: &Pack| w.store.library().unwrap()[&pack.id].group.clone();
    w.store.set_group(&one.id, Some("Friends")).unwrap();
    w.store.set_group(&two.id, Some("friends")).unwrap();
    assert_eq!(group(&two).as_deref(), Some("Friends"));
    w.store.set_group(&one.id, None).unwrap();
    w.store.set_group(&two.id, Some(" ")).unwrap();
    assert_eq!((group(&one), group(&two)), (None, None));
    assert!(w.store.set_group(&one.id, Some(&"a".repeat(50))).is_err());
}

#[tokio::test]
async fn counts_only_updates_that_can_be_installed() {
    let mut s = Shop::new(Loader::Fabric).await;
    for project in ["a", "b", "c"] {
        let body = fabric(project, "1", json!({}));
        s.sell(project, 1, body, json!([])).await;
    }
    let pack = s.pack_with(&["a", "b", "c"]).await;
    for project in ["a", "b"] {
        let body = fabric(project, "2", json!({}));
        s.sell(project, 2, body, json!([])).await;
    }
    s.open().await;
    let waiting = async || {
        let store = &s.w.store;
        store.waiting_updates(&s.w.api, &pack.id).await.unwrap()
    };
    let files = |files| Waiting {
        modpack: None,
        files,
    };
    assert_eq!(waiting().await, files(2));
    s.w.store.pin(&pack.id, "mods/a-1.jar", true).unwrap();
    assert_eq!(waiting().await, files(1));

    // The same check isn't made twice, and the list of updates uses its files.
    let downloads = async || {
        let requests = s.w.server.received_requests().await.unwrap();
        let files = requests.iter().filter(|r| r.url.path() == "/files/b-2.jar");
        files.count()
    };
    let before = downloads().await;
    assert_eq!(waiting().await, files(1));
    assert_eq!(s.check(&pack).await.updates.len(), 1);
    assert_eq!(downloads().await, before);
    s.apply(&pack, &["mods/b-1.jar"]).unwrap();
    assert_eq!(waiting().await, files(0));
}

#[tokio::test]
async fn does_not_count_updates_that_are_held_back() {
    let mut s = Shop::new(Loader::Fabric).await;
    let needs_a = json!({ "depends": { "a": "1.x" } });
    s.sell("a", 1, fabric("a", "1.0", json!({})), json!([]))
        .await;
    s.sell("b", 1, fabric("b", "1.0", needs_a), json!([])).await;
    let pack = s.pack_with(&["a", "b"]).await;
    s.sell("a", 2, fabric("a", "2.0", json!({})), json!([]))
        .await;
    s.open().await;
    let waiting = s.w.store.waiting_updates(&s.w.api, &pack.id);
    assert_eq!(waiting.await.unwrap(), Waiting::default());
}

#[tokio::test]
async fn a_modpack_waits_for_its_own_new_version() {
    let w = World::new().await;
    let mut pack = w.pack().await;
    let version = |id: &str, day: u8| {
        json!({
            "id": id, "project_id": "modpack", "version_number": id, "version_type": "release",
            "date_published": format!("2026-01-{day:02}T00:00:00Z"),
            "game_versions": ["1.21.1"], "loaders": ["fabric"],
            "files": [{
                "url": "x", "filename": "x.mrpack", "primary": true, "size": 1,
                "hashes": { "sha1": "", "sha512": "" },
            }],
        })
    };
    let all = json!([version("1.1", 2), version("1.0", 1)]);
    w.get("/project/modpack/version", all).await;
    for (now, newer) in [("1.0", Some("1.1".to_owned())), ("1.1", None)] {
        pack.origin = Some(Origin {
            source: Source::Modrinth {
                project: "modpack".into(),
                version: now.into(),
            },
            record: String::new(),
        });
        write_pack(&w.store.folder(&pack.id).unwrap(), &pack).unwrap();
        let waiting = w.store.waiting_updates(&w.api, &pack.id).await.unwrap();
        assert_eq!(waiting.modpack, newer);
    }
}

#[tokio::test]
async fn filters_and_sorts_a_search() {
    let w = World::new().await;
    let filter: Filter = serde_json::from_value(json!({
        "categories": [["magic"], [], ["16x", "32x"]], "sort": "updated"
    }))
    .unwrap();
    for facets in [
        r#"[["project_type:mod"],["versions:1.21.1"],["categories:fabric"],["categories:magic"],["categories:16x","categories:32x"]]"#,
        r#"[["project_type:modpack"],["categories:fabric","categories:neoforge","categories:forge","categories:quilt"],["categories:magic"],["categories:16x","categories:32x"]]"#,
    ] {
        Mock::given(path("/search"))
            .and(query_param("facets", facets))
            .and(query_param("index", "updated"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({ "hits": [], "offset": 0, "total_hits": 0 })),
            )
            .expect(1)
            .mount(&w.server)
            .await;
    }
    let target = ("1.21.1", Loader::Fabric);
    let mods = w.api.search_with(Kind::Mod, "", target, &filter, 0);
    mods.await.unwrap();
    let packs = w.api.search_modpacks_with("", None, &filter, 0);
    packs.await.unwrap();
}

#[tokio::test]
async fn pins_packs_and_lets_them_go() {
    let w = World::new().await;
    let pack = w.pack().await;
    let pinned = || w.store.library().unwrap()[&pack.id].pinned;
    assert!(!pinned());
    w.store.pin_pack(&pack.id, true).unwrap();
    assert!(pinned());
    w.store.pin_pack(&pack.id, false).unwrap();
    assert!(!pinned());
}
