use super::{
    updates::{Shop, fabric, jar},
    *,
};

const SODIUM: &str = "AANobbMI";
const LITHIUM: &str = "gvQqBUqZ";
const FERRITE: &str = "uXXizFIs";
const FAST: &str = "5ZwdcRci";

impl Shop {
    async fn faster(&self, pack: &Pack) -> Faster {
        let found = self.w.store.faster_mods(&self.w.api, &pack.id, &quiet);
        found.await.unwrap()
    }

    fn add_faster(&self, pack: &Pack, keys: &[&str]) -> Result<Applied> {
        let keys: Vec<String> = keys.iter().map(|k| k.to_string()).collect();
        self.w.store.add_faster_mods(&pack.id, &keys)
    }

    async fn sell_fast(&mut self, project: &str, id: &str, rules: Value, deps: Value) {
        self.sell(project, 1, fabric(id, "1.0", rules), deps).await;
    }
}

fn keys(found: &Faster) -> Vec<&str> {
    found.suggestions.iter().map(|s| s.key.as_str()).collect()
}

#[tokio::test]
async fn suggests_adds_and_undoes_faster_mods() {
    let mut s = Shop::new(Loader::Fabric).await;
    s.sell_fast("a", "a", json!({}), json!([])).await;
    s.sell_fast("b", "b", json!({}), json!([])).await;
    s.sell_fast(SODIUM, "sodium", json!({}), json!([needs("b")]))
        .await;
    s.sell_fast(LITHIUM, "lithium", json!({}), json!([])).await;
    let pack = s.pack_with(&["a"]).await;
    s.open().await;

    let found = s.faster(&pack).await;
    assert_eq!(keys(&found), [SODIUM, LITHIUM]);
    assert_eq!(found.suggestions[0].also_adds, ["B"]);
    assert_eq!(s.mods(&pack), ["a-1.jar"], "nothing is added yet");

    // Checking for updates in between doesn't get in the way.
    s.check(&pack).await;
    let applied = s.add_faster(&pack, &[SODIUM]).unwrap();
    let sodium = format!("{SODIUM}-1.jar");
    assert_eq!(s.mods(&pack), [&sodium, "a-1.jar", "b-1.jar"]);
    let added: Vec<_> = applied.pack.files[1..]
        .iter()
        .map(|f| (f.project_id.as_deref().unwrap(), f.automatic))
        .collect();
    assert_eq!(added, [(SODIUM, false), ("b", true)]);
    assert_eq!(applied.backup.reason, "Before making it faster");
    assert_eq!(applied.backup.changes.len(), 2);
    let error = s.add_faster(&pack, &[LITHIUM]).unwrap_err().to_string();
    assert!(error.contains("Press Make it faster again"), "{error}");

    let found = s.faster(&applied.pack).await;
    assert_eq!(keys(&found), [LITHIUM]);
    assert_eq!(found.have.len(), 1);

    let back = s.w.store.restore(&pack.id, &applied.backup.id, false);
    assert_eq!(back.unwrap(), pack);
    assert_eq!(s.mods(&pack), ["a-1.jar"]);
}

#[tokio::test]
async fn leaves_out_what_clashes_with_the_pack() {
    let mut s = Shop::new(Loader::Fabric).await;
    // One clash is in the file of a mod in the pack, one in the file of the new
    // mod, and one only on Modrinth.
    let rules = json!({ "breaks": { "sodium": "*" } });
    s.sell_fast("a", "a", rules, json!([])).await;
    s.sell_fast(SODIUM, "sodium", json!({}), json!([])).await;
    let rules = json!({ "conflicts": { "a": "*" } });
    s.sell_fast(LITHIUM, "lithium", rules, json!([])).await;
    let hates_a =
        json!([{ "project_id": "a", "version_id": null, "dependency_type": "incompatible" }]);
    s.sell_fast(FERRITE, "ferritecore", json!({}), hates_a)
        .await;
    s.sell_fast(FAST, "immediatelyfast", json!({}), json!([]))
        .await;
    let pack = s.pack_with(&["a"]).await;
    s.open().await;

    let found = s.faster(&pack).await;
    assert_eq!(keys(&found), [FAST]);
    assert_eq!(found.left_out.len(), 3);
    for left in &found.left_out {
        assert!(left.reason.contains('A'), "{}", left.reason);
    }
    let error = s.add_faster(&pack, &[SODIUM]).unwrap_err().to_string();
    assert!(error.starts_with("Nothing was changed"), "{error}");
    assert_eq!(s.mods(&pack), ["a-1.jar"]);
}

#[tokio::test]
async fn sees_mods_that_were_put_in_the_folder_by_hand() {
    let mut s = Shop::new(Loader::Fabric).await;
    for (project, id) in [(SODIUM, "sodium"), (LITHIUM, "lithium"), (FAST, "fast")] {
        s.sell_fast(project, id, json!({}), json!([])).await;
    }
    let pack = s.pack_with(&[]).await;
    s.open().await;
    let mods = s.w.file(&pack, "mods");
    fs::create_dir_all(&mods).unwrap();
    fs::write(mods.join("OptiFine_1.21.1.jar"), jar(&[("a.class", b"")])).unwrap();
    let canary = fabric("canary", "1.0", json!({ "name": "Canary" }));
    fs::write(mods.join("canary.jar"), canary).unwrap();

    let mut found = s.faster(&pack).await;
    found.have.sort();
    assert_eq!(found.have, ["Canary", "OptiFine"]);
    assert!(found.suggestions.is_empty() && found.left_out.is_empty());
}

#[tokio::test]
async fn uses_fabric_api_on_quilt_when_there_is_no_quilted_one() {
    const FABRIC_API: &str = "P7dR8mSH";
    const QUILTED: &str = "qvIfYCYJ";
    let mut s = Shop::new(Loader::Quilt).await;
    s.sell_fast(FABRIC_API, "fabric-api", json!({}), json!([]))
        .await;
    s.w.get(&format!("/project/{QUILTED}/version"), json!([]))
        .await;
    s.sell_fast(LITHIUM, "lithium", json!({}), json!([needs(QUILTED)]))
        .await;
    s.sell_fast(SODIUM, "sodium", json!({}), json!([needs(FABRIC_API)]))
        .await;
    let pack = s.pack_with(&[]).await;
    s.open().await;

    let found = s.faster(&pack).await;
    assert_eq!(keys(&found), [SODIUM, LITHIUM]);
    let applied = s.add_faster(&pack, &[SODIUM, LITHIUM]).unwrap();
    assert_eq!(applied.pack.files.len(), 3, "Fabric API is added once");
}

/// Checks the list itself against the real Modrinth.
#[tokio::test]
#[ignore = "needs the internet"]
async fn live_makes_packs_faster() {
    let dir = TempDir::new().unwrap();
    let api = Api::new(Endpoints::default()).unwrap();
    let store = Store::open(dir.path().join("packs")).unwrap();
    let modern = [
        "Sodium",
        "Lithium",
        "FerriteCore",
        "ModernFix",
        "Entity Culling",
        "ImmediatelyFast",
        "Dynamic FPS",
    ];
    for (loader, minecraft, expected) in [
        (Loader::Fabric, "1.21.1", &modern[..]),
        (Loader::NeoForge, "1.21.1", &modern[..]),
        // Here Dynamic FPS asks for Quilted Fabric API, which stopped at 1.21.
        (Loader::Quilt, "1.21.1", &modern[..]),
        (Loader::Forge, "1.20.1", &["Embeddium", "FerriteCore"][..]),
    ] {
        let pack = store
            .create(&api, "Fast", minecraft, loader, None)
            .await
            .unwrap();
        let found = store.faster_mods(&api, &pack.id, &quiet).await.unwrap();
        println!("{} {minecraft}: {found:#?}", loader.name());
        // Some names have more behind them, such as "(Fabric/Forge)".
        let plain = |t: &str| t.replace([' ', '-'], "").to_lowercase();
        for title in expected {
            let is_it = |s: &Suggestion| plain(&s.title).starts_with(&plain(title));
            assert!(found.suggestions.iter().any(is_it), "{title} is missing");
        }
        let keys: Vec<String> = found.suggestions.iter().map(|s| s.key.clone()).collect();
        let applied = store.add_faster_mods(&pack.id, &keys).unwrap();
        assert!(applied.pack.files.len() >= keys.len());
        let again = store.faster_mods(&api, &pack.id, &quiet).await.unwrap();
        assert!(again.suggestions.is_empty(), "{again:?}");
        assert_eq!(again.have.len(), keys.len());
    }
}
