use super::{
    updates::{Shop, fabric},
    *,
};

impl Shop {
    /// Makes one version known, as the page of a mod asks for it.
    async fn list(&self, version: &Value) {
        let at = format!("/version/{}", version["id"].as_str().unwrap());
        self.w.get(&at, version.clone()).await;
    }

    async fn check_version(&self, pack: &Pack, path: &str, version: &str) -> Result<Update> {
        let (store, api) = (&self.w.store, &self.w.api);
        store
            .check_version(api, &pack.id, path, version, &quiet)
            .await
    }
}

#[tokio::test]
async fn changes_to_an_older_version_and_back() {
    let mut s = Shop::new(Loader::Fabric).await;
    let old = s
        .sell("a", 1, fabric("a", "1.0", json!({})), json!([]))
        .await;
    let new = s
        .sell("a", 2, fabric("a", "2.0", json!({})), json!([]))
        .await;
    let pack = s.pack_with(&["a"]).await;
    s.open().await;
    s.list(&old).await;
    s.list(&new).await;

    let update = s.check_version(&pack, "mods/a-2.jar", "a-v1").await;
    let update = update.unwrap();
    assert_eq!((update.risk, update.to.as_str()), (Risk::Safe, "1.0"));
    assert_eq!(s.mods(&pack), ["a-2.jar"], "a check changes nothing");
    assert!(
        s.apply(&pack, &["mods/a-2.jar"]).is_err(),
        "it isn't part of the update check"
    );
    let applied = s.w.store.apply_version(&pack.id, "mods/a-2.jar").unwrap();
    assert_eq!(s.mods(&pack), ["a-1.jar"]);
    assert_eq!(applied.backup.reason, "Before changing A");
    let back = s.w.store.restore(&pack.id, &applied.backup.id, false);
    assert_eq!(back.unwrap(), pack);
}

#[tokio::test]
async fn refuses_a_version_that_breaks_the_pack() {
    let mut s = Shop::new(Loader::Fabric).await;
    let old = s
        .sell("a", 1, fabric("a", "1.0", json!({})), json!([]))
        .await;
    s.sell("a", 2, fabric("a", "2.0", json!({})), json!([]))
        .await;
    let needs_a = json!({ "depends": { "a": ">=2.0" } });
    let other = s.sell("b", 1, fabric("b", "1.0", needs_a), json!([])).await;
    let pack = s.pack_with(&["a", "b"]).await;
    s.open().await;
    s.list(&old).await;
    s.list(&other).await;

    let update = s.check_version(&pack, "mods/a-2.jar", "a-v1").await;
    let update = update.unwrap();
    assert_eq!(update.risk, Risk::WouldBreak);
    assert!(update.reasons[0].contains("B needs A 2.0 or newer"));
    assert!(s.w.store.apply_version(&pack.id, "mods/a-2.jar").is_err());
    assert_eq!(s.mods(&pack), ["a-2.jar", "b-1.jar"]);

    let wrong = s.check_version(&pack, "mods/a-2.jar", "b-v1").await;
    assert!(wrong.is_err(), "it belongs to another mod");
    s.write(&pack, "mods/a-2.jar", "changed");
    let error = s.check_version(&pack, "mods/a-2.jar", "a-v1").await;
    let error = error.unwrap_err().to_string();
    assert!(error.contains("changed by hand"), "{error}");
}

#[tokio::test]
async fn leaves_a_pinned_mod_alone() {
    let mut s = Shop::new(Loader::Fabric).await;
    for project in ["a", "b"] {
        s.sell(project, 1, fabric(project, "1.0", json!({})), json!([]))
            .await;
    }
    let pack = s.pack_with(&["a", "b"]).await;
    s.sell("a", 2, fabric("a", "2.0", json!({})), json!([]))
        .await;
    let needs_a = json!({ "depends": { "a": ">=2.0" } });
    s.sell("b", 2, fabric("b", "2.0", needs_a), json!([])).await;
    s.open().await;

    let pinned = s.w.store.pin(&pack.id, "mods/a-1.jar", true).unwrap();
    assert!(pinned.files[0].pinned);
    let report = s.check(&pack).await;
    let titles: Vec<_> = report.updates.iter().map(|u| (&*u.title, u.risk)).collect();
    assert_eq!(titles, [("B", Risk::WouldBreak)], "B 2.0 needs a newer A");
    assert_eq!(report.unchecked[0].title, "A");
    assert_eq!(report.unchecked[0].reason, "You chose not to update it");

    let free = s.w.store.pin(&pack.id, "mods/a-1.jar", false).unwrap();
    assert_eq!(free, pack);
    assert_eq!(s.check(&pack).await.updates.len(), 2);
}

#[tokio::test]
async fn adds_the_version_that_was_chosen() {
    let w = World::new().await;
    let mut old = w.version("a", json!([]));
    old["id"] = json!("a-old");
    old["version_number"] = json!("0.9");
    let mut elsewhere = old.clone();
    elsewhere["id"] = json!("a-forge");
    elsewhere["loaders"] = json!(["forge"]);
    w.publish("a", json!([])).await;
    w.get("/version/a-old", old).await;
    w.get("/version/a-forge", elsewhere).await;
    w.titles(&["a"]).await;
    let pack = w.pack().await;
    let add = |version: &str| {
        let wanted = Wanted {
            version: Some(version.into()),
            ..Wanted::new(Kind::Mod, "a")
        };
        w.store.add_version(&w.api, &pack.id, wanted, false, &quiet)
    };
    assert!(add("a-forge").await.is_err());
    assert!(w.store.get(&pack.id).unwrap().files.is_empty());
    let added = add("a-old").await.unwrap().pack;
    assert_eq!(added.files[0].version_number.as_deref(), Some("0.9"));
}

#[tokio::test]
async fn lists_the_versions_for_a_pack() {
    let w = World::new().await;
    let version = |id: &str, day: u32, change: Value| {
        let mut v = w.version("a", json!([]));
        v["id"] = json!(id);
        v["date_published"] = json!(format!("2026-01-{day:02}T00:00:00Z"));
        let more = change.as_object().unwrap().clone();
        v.as_object_mut().unwrap().extend(more);
        v
    };
    let all = json!([
        version("old", 1, json!({ "changelog": "First" })),
        version("other", 3, json!({ "game_versions": ["1.20.1"] })),
        version("new", 2, json!({ "changelog": " " })),
        version("empty", 4, json!({ "files": [] })),
    ]);
    w.get("/project/a/version", all).await;
    let choices = w
        .api
        .version_choices("a", Kind::Mod, "1.21.1", Loader::Fabric)
        .await
        .unwrap();
    let found: Vec<_> = choices
        .iter()
        .map(|c| (c.id.as_str(), c.changelog.as_deref()))
        .collect();
    assert_eq!(found, [("new", None), ("old", Some("First"))]);
}

#[tokio::test]
async fn reads_a_page_even_without_its_makers() {
    let w = World::new().await;
    let page = |id: &str| {
        json!({
            "id": id, "title": "A", "description": "", "body": "", "icon_url": null,
            "downloads": 1, "followers": 2, "published": "", "updated": "", "license": { "id": "MIT" },
            "gallery": [{ "url": "2", "ordering": 2 }, { "url": "1", "ordering": 1 }],
        })
    };
    w.get("/project/a", page("a")).await;
    w.get("/project/b", page("b")).await;
    let member = |name: &str, owner: bool| json!({ "user": { "id": name, "username": name, "avatar_url": null }, "role": "Dev", "is_owner": owner });
    let team = json!([member("helper", false), member("boss", true)]);
    w.get("/project/a/members", team).await;
    let a = w.api.project_page("a").await.unwrap();
    assert_eq!(a.members[0].name, "boss");
    assert_eq!(a.gallery[0].url, "1");
    assert!(w.api.project_page("b").await.unwrap().members.is_empty());
}

/// Reads real pages, whose fields can be missing in ways the fake ones aren't.
#[tokio::test]
#[ignore = "needs the internet"]
async fn live_read_pages_and_choose_an_older_version() {
    let dir = TempDir::new().unwrap();
    let api = Api::new(Endpoints::default()).unwrap();
    let store = Store::open(dir.path().join("packs")).unwrap();
    for (kind, project) in [
        (Kind::Mod, "sodium"),
        (Kind::ResourcePack, "faithful-32x"),
        (Kind::Shader, "bsl-shaders"),
    ] {
        let page = api.project_page(project).await.unwrap();
        let choices = api
            .version_choices(project, kind, "1.21.1", Loader::Fabric)
            .await
            .unwrap();
        println!(
            "{}: {} members, {} letters, {} pictures, {} versions, {} changelogs",
            page.title,
            page.members.len(),
            page.body.len(),
            page.gallery.len(),
            choices.len(),
            choices.iter().filter(|c| c.changelog.is_some()).count()
        );
        assert!(!page.body.is_empty() && !page.members.is_empty() && !choices.is_empty());
    }

    let project = api.project_page("modmenu").await.unwrap().id;
    let choices = api
        .version_choices(&project, Kind::Mod, "1.21.1", Loader::Fabric)
        .await
        .unwrap();
    let pack = store
        .create(&api, "Choose", "1.21.1", Loader::Fabric, None)
        .await
        .unwrap();
    let added = store
        .add(&api, &pack.id, Kind::Mod, &project, false, &quiet)
        .await
        .unwrap();
    let file = added.pack.files.iter();
    let file = file
        .clone()
        .find(|f| f.project_id.as_ref() == Some(&project));
    let file = file.unwrap();
    let old = choices.iter().rfind(|c| c.version_type == "release");
    let old = old.unwrap();
    assert_ne!(file.version_id.as_ref(), Some(&old.id));
    let update = store
        .check_version(&api, &pack.id, &file.path, &old.id, &quiet)
        .await
        .unwrap();
    println!("Mod Menu {:?} to {}: {:?}", update.from, update.to, update);
    assert_ne!(update.risk, Risk::WouldBreak);
    let applied = store.apply_version(&pack.id, &file.path).unwrap();
    let mut files = applied.pack.files.iter();
    assert!(files.any(|f| f.version_id.as_ref() == Some(&old.id)));
}
