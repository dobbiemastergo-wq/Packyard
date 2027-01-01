use super::{
    updates::{Shop, fabric},
    *,
};
use crate::{Loader, Wanted};

/// C only has a version for an older Minecraft, D is a community version of it,
/// and B is an add-on that is named after C too.
async fn shop() -> Shop {
    let mut s = Shop::new(Loader::Fabric).await;
    let needs_c = json!([says("c", "required")]);
    let needs = fabric("a", "1.0", json!({ "depends": { "c": "*" } }));
    s.sell("a", 1, needs, needs_c.clone()).await;
    let mut old = s
        .sell("c", 1, fabric("c", "1.0", json!({})), json!([]))
        .await;
    old["game_versions"] = json!(["1.20.1"]);
    s.w.get("/project/c/version", json!([old])).await;
    let addon = fabric("b", "1.0", json!({}));
    s.sell("b", 1, addon, needs_c).await;
    s.sell("d", 1, fabric("c", "1.0", json!({})), json!([]))
        .await;
    let hit = |id: &str, title: &str| {
        json!({ "project_id": id, "title": title, "description": "", "author": "someone",
            "downloads": 5, "icon_url": null })
    };
    let hits = json!([hit("b", "C Extras"), hit("c", "C"), hit("d", "C Fabric")]);
    s.w.get(
        "/search",
        json!({ "hits": hits, "offset": 0, "limit": 20, "total_hits": 3 }),
    )
    .await;
    s.open().await;
    s
}

fn says(project: &str, kind: &str) -> Value {
    json!({ "project_id": project, "version_id": null, "dependency_type": kind })
}

#[tokio::test]
async fn offers_a_community_version_and_counts_it_as_the_original() {
    let s = shop().await;
    let pack = s.pack_with(&[]).await;
    let error = s.w.add(&pack, "a").await.unwrap_err().to_string();
    assert_eq!(error, "A needs C, which has no version for Fabric 1.21.1");

    let wanted = Wanted::new(Kind::Mod, "a");
    let found = s.w.store.find_stand_ins(&s.w.api, &pack.id, wanted, &error);
    let found = found.await.unwrap().unwrap();
    assert_eq!(found.missing.id, "c");
    let ports: Vec<&str> = found.ports.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ports, ["d"]);
    // Looking changes nothing.
    assert_eq!(s.w.store.get(&pack.id).unwrap(), pack);
    s.w.assert_tidy();

    s.w.store.use_stand_in(&pack.id, "c", "d").unwrap();
    let added = s.w.add(&pack, "a").await.unwrap();
    assert_eq!(s.mods(&pack), ["a-1.jar", "d-1.jar"]);
    assert_eq!(added.also_added, ["D"]);
    assert!(
        added
            .pack
            .files
            .iter()
            .any(|f| f.title == "D" && f.automatic)
    );

    let error = s.w.add(&pack, "c").await.unwrap_err().to_string();
    assert_eq!(error, "This mod is already in the pack");

    // Removing it takes the choice back.
    s.w.store.remove_file(&pack.id, "mods/a-1.jar").unwrap();
    let left = s.w.store.remove_file(&pack.id, "mods/d-1.jar").unwrap();
    assert!(left.stand_ins.is_empty());
    let error = s.w.add(&pack, "a").await.unwrap_err().to_string();
    assert!(error.starts_with("A needs C"), "{error}");
}

#[tokio::test]
async fn offers_one_when_the_missing_mod_itself_is_asked_for() {
    let s = shop().await;
    let pack = s.pack_with(&[]).await;
    let error = s.w.add(&pack, "c").await.unwrap_err().to_string();
    let wanted = Wanted::new(Kind::Mod, "c");
    let found = s.w.store.find_stand_ins(&s.w.api, &pack.id, wanted, &error);
    assert_eq!(found.await.unwrap().unwrap().ports[0].id, "d");

    // Nothing for trouble that is about something else.
    let wanted = Wanted::new(Kind::Mod, "c");
    let other =
        s.w.store
            .find_stand_ins(&s.w.api, &pack.id, wanted, "no space");
    assert_eq!(other.await.unwrap(), None);
    s.w.assert_tidy();
}
