use super::*;
use crate::ShaderMod;

const IRIS: &str = "YL57xq9U";
const OCULUS: &str = "GchcoXML";

impl World {
    /// Publishes something other than a mod, as `<project>.zip`.
    async fn publish_as(&self, kind: Kind, project: &str, deps: Value) -> Value {
        let mut version = self.version(project, deps);
        version["loaders"] = json!(kind.accepted_tags(Loader::Fabric));
        version["files"][0]["filename"] = json!(format!("{project}.zip"));
        self.get(&format!("/project/{project}/version"), json!([version]))
            .await;
        Mock::given(path(format!("/files/{project}.jar")))
            .respond_with(ResponseTemplate::new(200).set_body_string(format!("jar of {project}")))
            .mount(&self.server)
            .await;
        version
    }

    async fn add_as(&self, kind: Kind, pack: &Pack, project: &str, all: bool) -> AddOutcome {
        self.store
            .add(&self.api, &pack.id, kind, project, all, &quiet)
            .await
            .unwrap()
    }

    /// Answers with these projects and what kind each one is.
    async fn kinds_of(&self, all: &[(&str, &str)]) {
        let all: Vec<Value> = all
            .iter()
            .map(|(id, kind)| {
                json!({ "id": id, "title": id.to_uppercase(), "icon_url": null, "project_type": kind })
            })
            .collect();
        self.get("/projects", json!(all)).await;
    }

    fn switch(&self, pack: &Pack, paths: &[&str], on: bool) -> Result<Switched> {
        let paths: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
        self.store.switch(&pack.id, &paths, on)
    }
}

fn paths(pack: &Pack) -> Vec<&str> {
    pack.files.iter().map(|f| f.path.as_str()).collect()
}

#[tokio::test]
async fn adds_a_resource_pack_with_the_mod_and_the_pack_it_needs() {
    let w = World::new().await;
    w.kinds_of(&[
        ("r", "resourcepack"),
        ("base", "resourcepack"),
        ("m", "mod"),
    ])
    .await;
    w.publish_as(Kind::ResourcePack, "r", json!([needs("base"), needs("m")]))
        .await;
    w.publish_as(Kind::ResourcePack, "base", json!([])).await;
    w.publish("m", json!([])).await;
    let pack = w.pack().await;

    let added = w.add_as(Kind::ResourcePack, &pack, "r", false).await;
    assert_eq!(
        paths(&added.pack),
        [
            "resourcepacks/r.zip",
            "resourcepacks/base.zip",
            "mods/m.jar"
        ]
    );
    assert_eq!(added.also_added, ["BASE", "M"]);
    assert!(w.file(&pack, "resourcepacks/base.zip").is_file());
    w.assert_tidy();
}

#[tokio::test]
async fn searches_for_shaders_that_iris_can_run() {
    let w = World::new().await;
    Mock::given(path("/search"))
        .and(query_param(
            "facets",
            r#"[["project_type:shader"],["versions:1.21.1"],["categories:iris"]]"#,
        ))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "hits": [], "offset": 0, "limit": 20, "total_hits": 0 })),
        )
        .expect(1)
        .mount(&w.server)
        .await;
    w.api
        .search(Kind::Shader, "", "1.21.1", Loader::NeoForge, 0)
        .await
        .unwrap();
}

#[tokio::test]
async fn adds_iris_with_the_first_shader() {
    let w = World::new().await;
    w.kinds_of(&[("s", "shader"), (IRIS, "mod"), ("sodium", "mod")])
        .await;
    w.publish_as(Kind::Shader, "s", json!([])).await;
    w.publish(IRIS, json!([needs("sodium")])).await;
    w.publish("sodium", json!([])).await;
    let pack = w.pack().await;
    let state = || w.store.shader_mod(&w.api, &pack.id);
    assert_eq!(
        state().await.unwrap(),
        ShaderMod::Missing {
            title: IRIS.to_uppercase(),
            project: IRIS.into()
        }
    );

    let added = w.add_as(Kind::Shader, &pack, "s", true).await;
    let iris = format!("mods/{IRIS}.jar");
    assert_eq!(
        paths(&added.pack),
        ["shaderpacks/s.zip", iris.as_str(), "mods/sodium.jar"]
    );
    assert_eq!(state().await.unwrap(), ShaderMod::Ready);

    // A shader that is switched on brings back what it needs.
    let all = ["shaderpacks/s.zip", &iris, "mods/sodium.jar"];
    w.switch(&pack, &all, false).unwrap();
    let on = w.switch(&pack, &["shaderpacks/s.zip.disabled"], true);
    let on = on.unwrap();
    assert_eq!(paths(&on.pack), all);
    assert_eq!(on.also.len(), 2);

    // Both are switched off, and come back with the next shader.
    w.switch(&pack, &[&iris, "mods/sodium.jar"], false).unwrap();
    assert!(matches!(state().await.unwrap(), ShaderMod::Off { .. }));
    w.store.remove_file(&pack.id, "shaderpacks/s.zip").unwrap();
    let added = w.add_as(Kind::Shader, &pack, "s", true).await;
    assert_eq!(
        paths(&added.pack),
        [iris.as_str(), "mods/sodium.jar", "shaderpacks/s.zip"]
    );
    assert_eq!(added.notes.len(), 2);
    assert!(w.file(&pack, "mods/sodium.jar").is_file());
}

#[tokio::test]
async fn falls_back_to_oculus_and_admits_when_there_is_nothing() {
    let w = World::new().await;
    w.kinds_of(&[(OCULUS, "mod")]).await;
    w.get(&format!("/project/{IRIS}/version"), json!([])).await;
    w.publish(OCULUS, json!([])).await;
    let pack = w.pack().await;
    let found = w.store.shader_mod(&w.api, &pack.id).await.unwrap();
    assert!(matches!(found, ShaderMod::Missing { project, .. } if project == OCULUS));

    let other = World::new().await;
    for id in [IRIS, OCULUS] {
        other
            .get(&format!("/project/{id}/version"), json!([]))
            .await;
    }
    let pack = other.pack().await;
    let state = || other.store.shader_mod(&other.api, &pack.id);
    assert_eq!(state().await.unwrap(), ShaderMod::Unavailable);
    fs::create_dir_all(other.file(&pack, "mods")).unwrap();
    fs::write(other.file(&pack, "mods/OptiFine_1.21.1.jar"), "").unwrap();
    assert_eq!(state().await.unwrap(), ShaderMod::Ready);
}

#[tokio::test]
async fn switches_mods_off_and_on_with_what_they_need() {
    let w = World::new().await;
    w.publish("a", json!([needs("b")])).await;
    w.publish("b", json!([needs("c")])).await;
    w.publish("c", json!([])).await;
    w.publish("d", json!([needs("b")])).await;
    w.titles(&["a", "b", "c", "d"]).await;
    let pack = w.pack().await;
    let before = w.add(&pack, "a").await.unwrap().pack;

    let off = w
        .switch(&pack, &["mods/a.jar", "mods/b.jar", "mods/c.jar"], false)
        .unwrap();
    assert!(off.pack.files.iter().all(|f| !f.is_on()));
    assert!(w.file(&pack, "mods/a.jar.disabled").is_file());
    assert!(!w.file(&pack, "mods/a.jar").exists());

    let on = w.switch(&pack, &["mods/a.jar.disabled"], true).unwrap();
    assert_eq!(on.also, ["B", "C"]);
    assert_eq!(on.pack, before);
    assert_eq!(w.store.get(&pack.id).unwrap(), before);

    // Adding a mod that needs one that is off switches that on as well.
    w.switch(&pack, &["mods/b.jar"], false).unwrap();
    let added = w.add(&pack, "d").await.unwrap();
    assert_eq!(added.notes, ["B was switched on, because it is needed."]);
    assert!(w.file(&pack, "mods/b.jar").is_file());
}

#[tokio::test]
async fn switches_nothing_when_one_file_cannot_be() {
    let w = World::new().await;
    w.publish("a", json!([])).await;
    w.publish("b", json!([])).await;
    w.titles(&["a", "b"]).await;
    let pack = w.pack().await;
    w.add(&pack, "a").await.unwrap();
    let before = w.add(&pack, "b").await.unwrap().pack;
    let both = ["mods/a.jar", "mods/b.jar"];

    fs::write(w.file(&pack, "mods/b.jar.disabled"), "in the way").unwrap();
    assert!(w.switch(&pack, &both, false).is_err());
    assert!(w.file(&pack, "mods/a.jar").is_file());
    fs::remove_file(w.file(&pack, "mods/b.jar.disabled")).unwrap();
    fs::remove_file(w.file(&pack, "mods/b.jar")).unwrap();
    let error = w.switch(&pack, &both, false).unwrap_err().to_string();
    assert!(error.contains("B is missing"), "{error}");
    assert!(w.file(&pack, "mods/a.jar").is_file());
    assert_eq!(w.store.get(&pack.id).unwrap(), before);
}

/// Talks to the real services. Run with `cargo test -- --ignored live`.
#[tokio::test]
#[ignore = "needs the internet"]
async fn live_add_a_resource_pack_and_a_shader() {
    let dir = TempDir::new().unwrap();
    let api = Api::new(Endpoints::default()).unwrap();
    let store = Store::open(dir.path().join("packs")).unwrap();
    for loader in [Loader::Fabric, Loader::NeoForge] {
        let pack = store
            .create(&api, "Live", "1.21.1", loader, None)
            .await
            .unwrap();
        for (kind, wanted) in [
            (Kind::ResourcePack, "Faithful 32x"),
            (Kind::Shader, "Complementary Shaders - Reimagined"),
        ] {
            let page = api.search(kind, wanted, "1.21.1", loader, 0).await.unwrap();
            let hit = page.hits.iter().find(|h| h.title == wanted);
            let titles: Vec<&str> = page.hits.iter().map(|h| h.title.as_str()).collect();
            let hit = hit.unwrap_or_else(|| panic!("{wanted} isn't in {titles:?}"));
            let with_shader_mod = kind == Kind::Shader;
            let added = store
                .add(
                    &api,
                    &pack.id,
                    kind,
                    &hit.project_id,
                    with_shader_mod,
                    &quiet,
                )
                .await
                .unwrap();
            println!(
                "{}: added {wanted} with {:?}",
                loader.name(),
                added.also_added
            );
            assert!(added.pack.files.iter().any(|f| Kind::of(f) == Some(kind)));
        }
        let pack = store.get(&pack.id).unwrap();
        assert!(pack.files.iter().any(|f| f.title.starts_with("Iris")));
        let state = store.shader_mod(&api, &pack.id).await.unwrap();
        assert_eq!(state, ShaderMod::Ready);
        // The newest versions were just added, so Modrinth has to know them all.
        let report = store.check_updates(&api, &pack.id, &quiet).await.unwrap();
        for update in &report.updates {
            println!("{}: {:?}, {:?}", update.title, update.risk, update.reasons);
        }
        assert!(report.unchecked.is_empty(), "{:?}", report.unchecked);
        assert!(
            report.already_broken.is_empty(),
            "{:?}",
            report.already_broken
        );
    }
}
