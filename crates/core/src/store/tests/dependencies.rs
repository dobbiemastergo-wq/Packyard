use super::{
    updates::{Shop, fabric},
    *,
};
use crate::{DependencyKind, DependencyMap, Loader};

fn exactly(project: &str, number: u32) -> Value {
    json!({ "project_id": project, "version_id": format!("{project}-v{number}"),
        "dependency_type": "required" })
}

fn says(project: &str, kind: &str) -> Value {
    json!({ "project_id": project, "version_id": null, "dependency_type": kind })
}

impl Shop {
    async fn add(&self, pack: &Pack, project: &str) -> Result<AddOutcome> {
        self.w.add(pack, project).await
    }

    async fn exact(&self, version: &Value) {
        let id = version["id"].as_str().unwrap();
        self.w.get(&format!("/version/{id}"), version.clone()).await;
    }
}

/// Iris needs one very version of Sodium, which often isn't the newest.
#[tokio::test]
async fn changes_a_mod_that_is_there_to_the_version_another_needs() {
    let mut s = Shop::new(Loader::Fabric).await;
    let old = fabric("b", "1.0", json!({}));
    let old = s.sell("b", 1, old, json!([])).await;
    s.exact(&old).await;
    s.sell("b", 2, fabric("b", "2.0", json!({})), json!([]))
        .await;
    let picky = fabric("a", "1.0", json!({ "depends": { "b": "1.x" } }));
    s.sell("a", 1, picky, json!([exactly("b", 1)])).await;
    s.open().await;
    let pack = s.pack_with(&["b"]).await;

    let added = s.add(&pack, "a").await.unwrap();
    assert_eq!(s.mods(&pack), ["a-1.jar", "b-1.jar"]);
    assert_eq!(added.pack.files[0].version_id.as_deref(), Some("b-v1"));
    assert!(added.also_added.is_empty());
    assert_eq!(
        added.notes,
        [
            "B was changed from 2.0 to 1.0, so that they work together.",
            "The pack was backed up first."
        ]
    );
    s.w.assert_tidy();
    let backups = s.w.store.backups(&pack.id).unwrap();
    assert_eq!(backups[0].reason, "Before adding A");
    let back = s.w.store.restore(&pack.id, &backups[0].id, false).unwrap();
    assert_eq!(back, pack);
    assert_eq!(s.mods(&pack), ["b-2.jar"]);

    // One that the player holds on to stays, and then nothing is added.
    let held = s.w.store.pin(&pack.id, "mods/b-2.jar", true).unwrap();
    let error = s.add(&pack, "a").await.unwrap_err().to_string();
    assert!(error.starts_with("Nothing was added, because"), "{error}");
    assert_eq!(s.w.store.get(&pack.id).unwrap(), held);
    assert_eq!(s.mods(&pack), ["b-2.jar"]);
    s.w.assert_tidy();
}

#[tokio::test]
async fn adds_the_version_that_the_pack_already_needs() {
    let mut s = Shop::new(Loader::Fabric).await;
    let old = fabric("b", "1.0", json!({}));
    let old = s.sell("b", 1, old, json!([])).await;
    s.exact(&old).await;
    let new = s.sell("b", 2, fabric("b", "2.0", json!({})), json!([]));
    let new = new.await;
    s.exact(&new).await;
    // It works without, but only with that one.
    let picky = fabric("a", "1.0", json!({ "breaks": { "b": ">=2" } }));
    s.sell("a", 1, picky, json!([exactly("b", 1)])).await;
    s.open().await;
    let pack = s.pack_with(&["a"]).await;
    s.add(&pack, "b").await.unwrap();
    assert_eq!(s.mods(&pack), ["a-1.jar", "b-1.jar"]);
    s.w.assert_tidy();

    // Not when the player asks for the other one.
    let pack = s.pack_with(&["a"]).await;
    let wanted = Wanted {
        version: Some("b-v2".into()),
        ..Wanted::new(Kind::Mod, "b")
    };
    let store = &s.w.store;
    let added = store.add_version(&s.w.api, &pack.id, wanted, false, &quiet);
    let error = added.await.unwrap_err().to_string();
    assert!(error.contains("A doesn't work with B"), "{error}");
    assert_eq!(s.mods(&pack), ["a-1.jar"]);
}

#[tokio::test]
async fn updates_the_loader_and_what_is_too_old_for_a_new_mod() {
    let mut s = Shop::new(Loader::Fabric).await;
    s.sell("b", 1, fabric("b", "1.0", json!({})), json!([]))
        .await;
    let mut pack = s.pack_with(&["b"]).await;
    pack.loader_version = "0.15.0".into();
    write_pack(&s.folder(&pack), &pack).unwrap();
    s.sell("b", 2, fabric("b", "2.0", json!({})), json!([]))
        .await;
    let rules = json!({ "depends": { "b": ">=2", "fabricloader": ">=0.16" } });
    let modern = fabric("a", "1.0", rules);
    s.sell("a", 1, modern, json!([needs("b")])).await;
    s.open().await;
    let added = s.add(&pack, "a").await.unwrap();
    assert_eq!(added.pack.loader_version, "0.16.14");
    assert_eq!(s.mods(&pack), ["a-1.jar", "b-2.jar"]);
    assert_eq!(added.notes.len(), 3, "{:?}", added.notes);
}

/// Some list Fabric API for NeoForge too, which has no such thing.
#[tokio::test]
async fn the_file_itself_says_if_something_absent_is_needed() {
    let mut s = Shop::new(Loader::Fabric).await;
    let fine = fabric("a", "1.0", json!({}));
    s.sell("a", 1, fine, json!([needs("c")])).await;
    let not = fabric("b", "1.0", json!({ "depends": { "c": "*" } }));
    s.sell("b", 1, not, json!([needs("c")])).await;
    s.sell(
        "d",
        1,
        fabric("d", "1.0", json!({})),
        json!([needs("gone")]),
    )
    .await;
    s.open().await;
    s.w.get("/project/c/version", json!([])).await;
    let pack = s.pack_with(&[]).await;
    let added = s.add(&pack, "a").await.unwrap();
    assert!(added.notes.is_empty(), "{:?}", added.notes);
    s.add(&pack, "d").await.unwrap();
    let error = s.add(&pack, "b").await.unwrap_err().to_string();
    assert_eq!(error, "B needs C, which has no version for Fabric 1.21.1");
    assert_eq!(s.mods(&pack), ["a-1.jar", "d-1.jar"]);
}

#[tokio::test]
async fn tells_what_a_mod_forgot_to_say_on_modrinth() {
    let mut s = Shop::new(Loader::Fabric).await;
    let forgetful = fabric("a", "1.0", json!({ "depends": { "zzz": ">=2" } }));
    s.sell("a", 1, forgetful, json!([])).await;
    s.open().await;
    let pack = s.pack_with(&[]).await;
    let added = s.add(&pack, "a").await.unwrap();
    assert_eq!(
        added.notes,
        ["A needs zzz 2 or newer, which isn't in this pack."]
    );
}

#[tokio::test]
async fn leaves_out_what_is_optional_and_all_that_needs() {
    let w = World::new().await;
    w.publish("a", json!([needs("b"), says("c", "optional")]))
        .await;
    w.publish("b", json!([says("d", "optional")])).await;
    w.publish("c", json!([needs("d")])).await;
    w.publish("d", json!([])).await;
    w.titles(&["a", "b", "c", "d"]).await;
    let pack = w.pack().await;
    let added = w.add(&pack, "a").await.unwrap();
    assert_eq!(added.also_added, ["B"]);
    assert_eq!(added.pack.files.len(), 2);
}

fn drawn(map: &DependencyMap) -> Vec<(&str, &str, DependencyKind)> {
    let links = map.links.iter();
    links
        .map(|l| (l.from.as_str(), l.to.as_str(), l.kind.clone()))
        .collect()
}

#[tokio::test]
async fn maps_everything_a_mod_needs() {
    use DependencyKind::*;
    let w = World::new().await;
    let file = json!({ "project_id": null, "version_id": null, "file_name": "x.jar",
        "dependency_type": "required" });
    let by_version = json!({ "project_id": null, "version_id": "e-v1",
        "dependency_type": "embedded" });
    w.publish(
        "a",
        json!([
            needs("b"),
            says("c", "optional"),
            says("d", "incompatible"),
            by_version,
            file
        ]),
    )
    .await;
    // What these can work together with is not about a.
    w.publish("b", json!([needs("f"), says("x", "optional")]))
        .await;
    w.publish("c", json!([needs("f"), needs("b")])).await;
    w.publish("e", json!([needs("x")])).await;
    w.publish("f", json!([needs("b"), needs("g"), needs("lost")]))
        .await;
    w.get("/project/g/version", json!([])).await;
    w.titles(&["a", "b", "c", "d", "e", "f", "g"]).await;
    let pack = w.pack().await;

    let map = w.api.dependency_map(&pack, "a", Kind::Mod).await.unwrap();
    let ids: Vec<&str> = map.projects.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "c", "d", "e", "f", "g", "lost"]);
    assert_eq!(
        drawn(&map),
        [
            ("a", "b", Required),
            ("a", "c", Optional),
            ("a", "d", Incompatible),
            ("a", "e", Embedded),
            ("b", "f", Required),
            ("c", "f", Required),
            ("c", "b", Required),
            ("f", "b", Required),
            ("f", "g", Required),
            ("f", "lost", Required),
        ]
    );
    let missing = map.projects.iter().filter(|p| !p.available);
    let missing: Vec<&str> = missing.map(|p| p.title.as_str()).collect();
    assert_eq!(missing, ["G", "No longer on Modrinth"]);
    assert_eq!(map.elsewhere, ["x.jar"]);
}

/// Sends the part of a file that is asked for, as Modrinth does.
struct Parts(Vec<u8>);

impl wiremock::Respond for Parts {
    fn respond(&self, request: &wiremock::Request) -> ResponseTemplate {
        let range = request.headers["range"].to_str().unwrap();
        let (from, to) = range["bytes=".len()..].split_once('-').unwrap();
        let (from, to): (usize, usize) = (from.parse().unwrap(), to.parse().unwrap());
        ResponseTemplate::new(206).set_body_bytes(&self.0[from..=to])
    }
}

#[tokio::test]
async fn looks_in_mods_for_the_mods_inside_them() {
    use DependencyKind::*;
    let w = World::new().await;
    let library = fabric("lib", "1.0", json!({}));
    let modmenu = |parent| json!({ "custom": { "modmenu": { "parent": parent } } });
    let small = |kind: &str| json!({ "custom": { kind: "stable" } });
    let inner = [
        ("known", library.clone()),
        ("own_build", fabric("c", "1.0", json!({}))),
        ("new", fabric("new", "1.0", json!({ "name": "New one" }))),
        ("own_part", fabric("a-api", "1.0", modmenu("a"))),
        (
            "part",
            fabric("part-1", "1.0", small("fabric-api:module-lifecycle")),
        ),
        (
            "plain",
            fabric(
                "plain",
                "1.0",
                json!({ "custom": { "fabric-loom:generated": true } }),
            ),
        ),
    ];
    let paths: Vec<String> = inner.iter().map(|(n, _)| format!("{n}.jar")).collect();
    let jars: Vec<Value> = paths.iter().map(|p| json!({ "file": p })).collect();
    let info = json!({ "schemaVersion": 1, "id": "a", "version": "1.0", "jars": jars });
    let info = info.to_string();
    // Large enough to need more than one part.
    let noise: Vec<u8> = (0..400_000u32)
        .flat_map(|n| n.wrapping_mul(2_654_435_761).to_be_bytes())
        .collect();
    let mut files = vec![("fabric.mod.json", info.as_bytes()), ("noise", &noise)];
    files.extend(
        paths
            .iter()
            .map(String::as_str)
            .zip(inner.iter().map(|(_, b)| &b[..])),
    );
    let body = updates::jar(&files);

    let mut a = w.version("a", json!([needs("b"), says("lib", "optional")]));
    a["files"][0]["url"] = json!(format!("{}/files/inside.jar", w.server.uri()));
    a["files"][0]["size"] = json!(body.len());
    w.get("/project/a/version", json!([a])).await;
    Mock::given(path("/files/inside.jar"))
        .respond_with(Parts(body))
        .mount(&w.server)
        .await;
    w.publish("b", json!([needs("c")])).await;
    w.publish("c", json!([])).await;
    // Nobody has to get this once the library turns out to be there.
    w.publish("lib", json!([needs("d")])).await;
    w.publish("d", json!([])).await;
    let known = json!({ updates::sha(&library): w.version("lib", json!([])) });
    Mock::given(path("/version_files"))
        .respond_with(ResponseTemplate::new(200).set_body_json(known))
        .mount(&w.server)
        .await;
    w.titles(&["a", "b", "c", "d", "lib"]).await;
    let pack = w.pack().await;

    let map = w.api.dependency_map(&pack, "a", Kind::Mod).await.unwrap();
    assert_eq!(
        drawn(&map),
        [
            ("a", "b", Required),
            ("a", "lib", Embedded),
            ("b", "c", Required),
            ("a", "c", Embedded),
            ("a", "inside:new", Embedded),
            ("a", "inside:fabric-api", Embedded),
        ]
    );
    let titles: Vec<_> = map
        .projects
        .iter()
        .map(|p| (&*p.title, p.has_page))
        .collect();
    assert_eq!(
        titles,
        [
            ("A", true),
            ("B", true),
            ("LIB", true),
            ("C", true),
            ("New one", false),
            ("Parts of Fabric API", false),
        ]
    );

    // The second time it still knows.
    let again = w.api.dependency_map(&pack, "a", Kind::Mod).await.unwrap();
    assert_eq!(again, map);
    let asked = w.server.received_requests().await.unwrap();
    let parts = asked.iter().filter(|r| r.url.path() == "/files/inside.jar");
    assert!((2..=4).contains(&parts.count()));
}

/// The real ones that went wrong before, in the order that was a problem.
#[tokio::test]
#[ignore = "needs the internet"]
async fn live_add_mods_that_are_hard_to_please() {
    let w = World::new().await;
    let api = Api::new(Endpoints {
        fabric: w.server.uri(),
        neoforge: w.server.uri(),
        allow_http: true,
        ..Endpoints::default()
    })
    .unwrap();
    // The loaders aren't what this is about, so these are always new enough.
    let fabric = json!([{ "loader": { "version": "0.99.0", "stable": true } }]);
    w.server.reset().await;
    w.get("/versions/loader/1.21.1", fabric).await;
    let neoforge = json!({ "versions": ["21.1.999"] });
    w.get("/versions/releases/net/neoforged/neoforge", neoforge)
        .await;
    for (loader, minecraft, mods) in [
        (
            Loader::Fabric,
            "1.21.1",
            ["sodium", "iris", "sodium-extra"].as_slice(),
        ),
        (
            Loader::Fabric,
            "1.21.1",
            &["fabric-api", "betterend", "rei"],
        ),
        (
            Loader::NeoForge,
            "1.21.1",
            &["lambdynamiclights", "dynamiccrosshair"],
        ),
    ] {
        let pack = w
            .store
            .create(&api, "Picky", minecraft, loader, None)
            .await
            .unwrap();
        for name in mods {
            let project = api.project_page(name).await.unwrap().id;
            let map = api.dependency_map(&pack, &project, Kind::Mod).await;
            let map = map.unwrap();
            println!(
                "{loader:?} {minecraft} {name}: {} on the map",
                map.projects.len()
            );
            let added = w
                .store
                .add(&api, &pack.id, Kind::Mod, &project, false, &quiet)
                .await
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            println!("  with {:?}, {:?}", added.also_added, added.notes);
        }
    }
}

/// Not one of these says on Modrinth what is inside it.
#[tokio::test]
#[ignore = "needs the internet"]
async fn live_looks_inside_mods() {
    let w = World::new().await;
    let api = Api::new(Endpoints::default()).unwrap();
    for (loader, name, inside) in [
        (Loader::Fabric, "sodium", "Parts of Fabric API"),
        (Loader::Fabric, "appleskin", "Cloth Config API"),
        (Loader::Fabric, "xaeros-minimap", "XaeroLib"),
        (Loader::NeoForge, "create", "Flywheel"),
        (
            Loader::NeoForge,
            "lambdynamiclights",
            "Yumi Minecraft Libraries",
        ),
    ] {
        let mut pack = w.pack().await;
        pack.loader = loader;
        let project = api.project_page(name).await.unwrap().id;
        let map = api
            .dependency_map(&pack, &project, Kind::Mod)
            .await
            .unwrap();
        let titles: Vec<&str> = map.projects.iter().map(|p| p.title.as_str()).collect();
        println!("{loader:?} {name}: {titles:?}");
        assert!(titles.contains(&inside), "{name}");
    }
}
