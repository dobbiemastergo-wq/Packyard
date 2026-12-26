use super::*;
use crate::Item;

fn item(kind: Kind, id: &str) -> Item {
    Item {
        project_id: id.into(),
        kind,
        title: id.to_uppercase(),
        icon_url: None,
    }
}

fn mods(ids: &[&str]) -> Vec<Item> {
    ids.iter().map(|id| item(Kind::Mod, id)).collect()
}

impl World {
    async fn start(&self, items: &[Item]) -> Result<Started> {
        self.store
            .create_with(
                &self.api,
                "Mine",
                ("1.21.1", Loader::Fabric, None),
                items,
                &quiet,
            )
            .await
    }
}

fn names(pack: &Pack) -> Vec<(&str, bool)> {
    let mut all: Vec<_> = pack
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.automatic))
        .collect();
    all.sort();
    all
}

#[tokio::test]
async fn makes_a_pack_with_what_everything_needs() {
    let w = World::new().await;
    w.publish("a", json!([needs("lib"), needs("b")])).await;
    w.publish("b", json!([])).await;
    w.publish("lib", json!([])).await;
    w.titles(&["a", "b", "lib"]).await;

    let made = w.start(&mods(&["a", "b"])).await.unwrap();
    assert!(made.left_out.is_empty());
    assert_eq!(
        names(&made.pack),
        [
            ("mods/a.jar", false),
            ("mods/b.jar", false),
            ("mods/lib.jar", true)
        ]
    );
    assert_eq!(
        w.store.list().unwrap().packs,
        std::slice::from_ref(&made.pack)
    );
    assert!(w.file(&made.pack, "mods/lib.jar").is_file());
    w.assert_tidy();
}

#[tokio::test]
async fn leaves_out_only_what_is_in_the_way() {
    let w = World::new().await;
    let hates_a =
        json!([{ "project_id": "a", "version_id": null, "dependency_type": "incompatible" }]);
    // Asked for in the second half, but the first half already needs it.
    w.publish("a", json!([needs("d")])).await;
    w.publish("b", hates_a).await;
    w.publish("c", json!([needs("gone")])).await;
    w.publish("d", json!([])).await;
    w.get("/project/gone/version", json!([])).await;
    w.titles(&["a", "b", "c", "d", "gone"]).await;

    let made = w.start(&mods(&["a", "b", "c", "d"])).await.unwrap();
    assert_eq!(
        names(&made.pack),
        [("mods/a.jar", false), ("mods/d.jar", false)]
    );
    let left_out: Vec<_> = made
        .left_out
        .iter()
        .map(|l| (l.title.as_str(), l.reason.as_str()))
        .collect();
    assert_eq!(
        left_out,
        [
            ("B", "B says it doesn't work with A"),
            ("C", "C needs GONE, which has no version for Fabric 1.21.1")
        ]
    );
    w.assert_tidy();
}

#[tokio::test]
async fn leaves_no_pack_behind_when_the_connection_fails() {
    let w = World::new().await;
    w.publish("a", json!([])).await;
    w.get("/project/b/version", json!({ "not": "a list" }))
        .await;
    w.titles(&["a", "b"]).await;
    assert!(w.start(&mods(&["a", "b"])).await.is_err());
    assert!(w.store.list().unwrap().packs.is_empty());
    w.assert_tidy();
}

#[tokio::test]
async fn reads_a_collection() {
    let w = World::new().await;
    w.get(
        "/v3/collection/Abc123",
        json!({ "name": "Cosy", "description": null, "icon_url": null, "projects": ["s", "b", "a", "p"] }),
    )
    .await;
    let project = |id: &str, title: &str, kind: &str, loader: &str| {
        json!({
            "id": id, "title": title, "project_type": kind, "icon_url": null,
            "game_versions": ["1.21.1", "1.21.4"], "loaders": [loader],
        })
    };
    w.get(
        "/projects",
        json!([
            project("s", "Sky", "shader", "iris"),
            project("b", "Beds", "mod", "neoforge"),
            project("a", "apples", "mod", "neoforge"),
            project("p", "Pack", "modpack", "fabric"),
        ]),
    )
    .await;
    let link = "https://modrinth.com/collection/Abc123";
    let found = w.api.collection(link).await.unwrap();
    let titles: Vec<_> = found.items.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(titles, ["apples", "Beds", "Sky"]);
    assert_eq!(found.others, 1);
    assert_eq!(
        found.suggested,
        Some(("1.21.4".to_owned(), Loader::NeoForge))
    );

    let private = w.api.collection("modrinth.com/collection/Nope").await;
    let error = private.unwrap_err().to_string();
    assert!(error.contains("private"), "{error}");
}

#[tokio::test]
async fn asks_which_projects_fit() {
    let w = World::new().await;
    Mock::given(path("/search"))
        .and(query_param(
            "facets",
            r#"[["project_id:a","project_id:b"],["versions:1.21.1"],["categories:quilt","categories:fabric"]]"#,
        ))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "hits": [{ "project_id": "b" }] })),
        )
        .expect(1)
        .mount(&w.server)
        .await;
    let fit = w
        .api
        .which_fit(&mods(&["a", "b"]), "1.21.1", Loader::Quilt)
        .await;
    assert_eq!(fit.unwrap(), ["b"]);
    // Nothing to ask about.
    let none = w
        .api
        .which_fit(&mods(&["a"]), "1.21.1", Loader::Vanilla)
        .await;
    assert!(none.unwrap().is_empty());
}

/// Talks to the real services. Run with `cargo test -- --ignored live`.
#[tokio::test]
#[ignore = "needs the internet"]
async fn live_make_a_pack_from_a_collection() {
    let dir = TempDir::new().unwrap();
    let api = Api::new(Endpoints::default()).unwrap();
    let store = Store::open(dir.path().join("packs")).unwrap();
    // "HUD indicators", by the author of Fabulously Optimized.
    let link = "https://modrinth.com/collection/JSXAlxBY";
    let found = api.collection(link).await.unwrap();
    assert!(found.items.len() > 10, "{found:?}");
    let (minecraft, loader) = found.suggested.unwrap();
    let mut items = found.items;
    // Clashes with Sodium, which goes in too.
    items.push(item(Kind::Mod, "AANobbMI"));
    items.push(item(Kind::Shader, "Q1vvjJYV"));
    let fit = api.which_fit(&items, &minecraft, loader).await.unwrap();
    println!(
        "{} of {} fit {} {minecraft}",
        fit.len(),
        items.len(),
        loader.name()
    );
    assert!(fit.len() > 3);
    items.retain(|i| fit.contains(&i.project_id));
    let made = store
        .create_with(
            &api,
            &found.name,
            (&minecraft, loader, None),
            &items,
            &quiet,
        )
        .await
        .unwrap();
    println!("left out {:#?}, notes {:#?}", made.left_out, made.notes);
    let has = |i: &Item| {
        let id = Some(&i.project_id);
        made.pack.files.iter().any(|f| f.project_id.as_ref() == id)
    };
    let inside = items.iter().filter(|i| has(i)).count();
    assert_eq!(inside + made.left_out.len(), items.len());
    assert!(inside > 3);
}
