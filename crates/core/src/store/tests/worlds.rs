//! Playing a world, what is known about it, its data packs, and opening it for
//! friends.

use flate2::{Compression, write::GzEncoder};
use wiremock::matchers::body_string_contains;

use super::*;
use crate::{
    Destination, E4MC, Friend, FriendsMod,
    nbt::tests::{named, text},
};

pub(super) fn gz(data: &[u8]) -> Vec<u8> {
    let mut zip = GzEncoder::new(Vec::new(), Compression::fast());
    zip.write_all(data).unwrap();
    zip.finish().unwrap()
}

pub(super) fn compound(name: &str, parts: &[Vec<u8>]) -> Vec<u8> {
    named(10, name, &[&parts.concat()[..], &[0]].concat())
}

/// A file with everything in one part, as the game writes them.
pub(super) fn file(part: &str, inside: &[Vec<u8>]) -> Vec<u8> {
    gz(&compound("", &[compound(part, inside)]))
}

impl World {
    /// Publishes a data pack with one version on the fake Modrinth.
    async fn publish_data_pack(&self, project: &str, deps: Value) {
        let mut version = self.version(project, deps);
        version["loaders"] = json!(["datapack"]);
        version["files"][0]["filename"] = json!(format!("{project}.zip"));
        self.get(&format!("/project/{project}/version"), json!([version]))
            .await;
        Mock::given(path(format!("/files/{project}.jar")))
            .respond_with(ResponseTemplate::new(200).set_body_string(format!("jar of {project}")))
            .mount(&self.server)
            .await;
        // Recognises it by its file.
        let hash = version["files"][0]["hashes"]["sha512"].as_str().unwrap();
        Mock::given(path("/version_files"))
            .and(body_string_contains(hash))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ hash: version })))
            .mount(&self.server)
            .await;
    }
}

#[tokio::test]
async fn goes_straight_to_a_world() {
    let w = World::new().await;
    let pack = w.pack().await;
    w.build(&pack, "Home", "x");
    w.build(&pack, "--demo", "x");
    let to = |world: &str| w.store.world_to_play(&pack.id, world);
    let home = Destination::World("Home".into());
    assert_eq!(to("Home").unwrap(), ("The Home".into(), home));
    assert!(to("--demo").is_err() && to("../Home").is_err() && to("Gone").is_err());

    let worlds = w.store.worlds(&pack.id).unwrap();
    let plays = |name: &str| worlds.iter().find(|x| x.folder == name).unwrap().can_play;
    assert!(plays("Home") && !plays("--demo"));

    let recent = w.store.recent_worlds().unwrap();
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0].pack_id, pack.id);
    assert_eq!(
        (recent[0].name.as_str(), recent[0].last_played),
        ("The Home", 1000)
    );

    let old = Pack {
        minecraft: "1.19.4".into(),
        ..pack.clone()
    };
    write_pack(&w.store.folder(&pack.id).unwrap(), &old).unwrap();
    assert!(to("Home").is_err());
    assert!(w.store.recent_worlds().unwrap().is_empty());
    let worlds = w.store.worlds(&pack.id).unwrap();
    assert!(
        worlds
            .iter()
            .all(|x| !x.can_play && x.for_friends && x.can_lock)
    );

    let older = Pack {
        minecraft: "1.17.1".into(),
        ..pack.clone()
    };
    write_pack(&w.store.folder(&pack.id).unwrap(), &older).unwrap();
    let worlds = w.store.worlds(&pack.id).unwrap();
    assert!(worlds.iter().all(|x| x.for_friends && !x.can_lock));
}

#[tokio::test]
async fn tells_about_a_world() {
    let w = World::new().await;
    let pack = w.pack().await;
    let id = &pack.id;
    let title = |key: &str| json!({ "title": { "translate": key }, "description": "Do it" });
    let root = json!({ "display": title("a.story") }).to_string();
    let stone = json!({ "parent": "story/root", "display": title("a.stone") }).to_string();
    let mut hidden = title("a.secret");
    hidden["hidden"] = json!(true);
    let secret = json!({ "parent": "minecraft:story/root", "display": hidden }).to_string();
    let lang = json!({
        "a.story": "Minecraft", "a.stone": "Stone Age", "a.secret": "Psst",
        "gamerule.keepInventory": "Keep inventory after death",
    })
    .to_string();
    let jar = w.zip_of(
        "client.jar",
        &[
            ("assets/minecraft/lang/en_us.json", lang.as_bytes()),
            (
                "data/minecraft/advancement/story/root.json",
                root.as_bytes(),
            ),
            (
                "data/minecraft/advancement/story/stone.json",
                stone.as_bytes(),
            ),
            (
                "data/minecraft/advancement/story/secret.json",
                secret.as_bytes(),
            ),
            ("data/minecraft/advancement/recipes/x.json", root.as_bytes()),
            ("data/minecraft/advancement/technical.json", b"{}"),
        ],
    );

    let rules = compound(
        "GameRules",
        &[
            named(8, "keepInventory", &text("true")),
            named(8, "randomTickSpeed", &text("3")),
        ],
    );
    let seed = named(4, "seed", &i64::MIN.to_be_bytes());
    let level = [
        compound("WorldGenSettings", &[seed]),
        rules,
        named(1, "Difficulty", &[2]),
        named(1, "allowCommands", &[1]),
    ];
    w.write(&pack, "saves/Home/level.dat", file("Data", &level));
    let done = json!({
        "minecraft:story/root": {
            "criteria": { "x": "1970-01-01 01:00:07 +0100" }, "done": true,
        },
        "minecraft:story/stone": { "criteria": {}, "done": false },
        "DataVersion": 3955,
    });
    w.write(&pack, "saves/Home/advancements/me.json", done.to_string());

    let about = w.store.world_details(id, "Home", &jar).unwrap();
    assert_eq!(about.seed.as_deref(), Some("-9223372036854775808"));
    assert_eq!(
        (about.difficulty, about.cheats),
        (Some("Normal"), Some(true))
    );
    let rules = |about: &crate::WorldDetails| -> Vec<String> {
        let all = about.rules.iter();
        all.map(|r| format!("{}: {}", r.name, r.value)).collect()
    };
    assert_eq!(
        rules(&about),
        ["Keep inventory after death: true", "Random tick speed: 3"]
    );
    assert_eq!(about.advancements.len(), 1);
    let tab = &about.advancements[0];
    assert_eq!(tab.name, "Minecraft");
    let all: Vec<_> = tab
        .advancements
        .iter()
        .map(|a| (a.title.as_str(), a.done, a.done_at))
        .collect();
    assert_eq!(
        all,
        [("Minecraft", true, Some(7)), ("Stone Age", false, None)]
    );

    // Minecraft 26.1 keeps these somewhere else.
    let hard = named(8, "difficulty", &text("hard"));
    let level = [compound("difficulty_settings", &[hard])];
    w.write(&pack, "saves/New/level.dat", file("Data", &level));
    let part = |name| format!("saves/New/data/minecraft/{name}.dat");
    let seed = named(4, "seed", &(-7_i64).to_be_bytes());
    w.write(&pack, &part("world_gen_settings"), file("data", &[seed]));
    let rules_now = [
        named(1, "minecraft:keep_inventory", &[0]),
        named(3, "minecraft:random_tick_speed", &1_i32.to_be_bytes()),
    ];
    w.write(&pack, &part("game_rules"), file("data", &rules_now));
    w.write(
        &pack,
        "saves/New/players/advancements/me.json",
        done.to_string(),
    );
    let about = w.store.world_details(id, "New", &jar).unwrap();
    assert_eq!(about.seed.as_deref(), Some("-7"));
    assert_eq!(about.difficulty, Some("Hard"));
    assert_eq!(
        rules(&about),
        ["Keep inventory: false", "Random tick speed: 1"]
    );
    assert!(about.advancements[0].advancements[0].done);

    // A damaged world still opens the page.
    w.write(&pack, "saves/New/level.dat", "damaged");
    let gone = w.dir.path().join("no.jar");
    let about = w.store.world_details(id, "New", &gone).unwrap();
    assert!(about.difficulty.is_none() && about.advancements.is_empty());
}

#[tokio::test]
async fn adds_data_packs_to_a_world_and_removes_them() {
    let w = World::new().await;
    let pack = w.pack().await;
    let id = &pack.id;
    w.build(&pack, "Home", "x");
    w.publish_data_pack("towns", json!([needs("lib"), needs("only-a-mod")]))
        .await;
    w.publish_data_pack("lib", json!([])).await;
    w.get("/project/only-a-mod/version", json!([])).await;
    w.titles(&["towns", "lib", "only-a-mod"]).await;
    let prepare = |project: &'static str| {
        w.store
            .prepare_data_pack(&w.api, id, "Home", project, &quiet)
    };

    let ready = prepare("towns").await.unwrap();
    assert!(!w.file(&pack, "saves/Home/datapacks").exists());
    let added = w.store.finish_data_pack(ready).unwrap();
    assert_eq!(added.also_added, ["LIB"]);
    assert_eq!(added.notes.len(), 1);
    assert!(added.notes[0].contains("ONLY-A-MOD"), "{:?}", added.notes);
    let zip = w.file(&pack, "saves/Home/datapacks/towns.zip");
    assert_eq!(fs::read_to_string(zip).unwrap(), "jar of towns");
    assert_eq!(w.store.get(id).unwrap(), pack, "only the world changes");
    w.assert_tidy();
    assert!(prepare("only-a-mod").await.is_err());

    w.write(&pack, "saves/Home/datapacks/Mine/pack.mcmeta", "{}");
    w.write(&pack, "saves/Home/datapacks/notes.txt", "x");
    let off = [&[8, 0, 0, 0, 1][..], &text("file/Mine")].concat();
    let packs = compound("DataPacks", &[named(9, "Disabled", &off)]);
    w.write(&pack, "saves/Home/level.dat", file("Data", &[packs]));
    let all = w.store.data_packs(&w.api, id, "Home").await.unwrap();
    let names: Vec<_> = all.iter().map(|p| (p.file.as_str(), p.on)).collect();
    assert_eq!(
        names,
        [("lib.zip", true), ("Mine", false), ("towns.zip", true)]
    );

    let remove = |file: &str, back_up| w.store.remove_data_pack(id, "Home", file, back_up);
    assert!(remove("notes.txt", false).is_err());
    assert!(remove("../level.dat", false).is_err());
    remove("towns.zip", true).unwrap();
    assert!(!w.file(&pack, "saves/Home/datapacks/towns.zip").exists());
    let worlds = w.store.worlds(id).unwrap();
    assert_eq!(worlds[0].backups[0].reason, "Before removing towns");
    remove("Mine", false).unwrap();
}

#[tokio::test]
async fn refuses_a_data_pack_that_is_there_already() {
    let w = World::new().await;
    let pack = w.pack().await;
    w.build(&pack, "Home", "x");
    w.publish_data_pack("towns", json!([])).await;
    w.titles(&["towns"]).await;
    let prepare = || {
        w.store
            .prepare_data_pack(&w.api, &pack.id, "Home", "towns", &quiet)
    };
    let (one, two) = (prepare().await.unwrap(), prepare().await.unwrap());
    w.store.finish_data_pack(one).unwrap();
    assert!(w.store.finish_data_pack(two).is_err());
    let error = prepare().await.err().unwrap().to_string();
    assert!(error.contains("already in the world"), "{error}");
    let all = w.store.data_packs(&w.api, &pack.id, "Home").await.unwrap();
    assert_eq!(all[0].title, "TOWNS");
    assert_eq!(all[0].project_id.as_deref(), Some("towns"));
    w.assert_tidy();
}

#[tokio::test]
async fn only_opens_a_world_when_others_can_be_kept_out() {
    let w = World::new().await;
    let mut pack = w.pack().await;
    let id = pack.id.clone();
    let friend = |name: &str| Friend {
        uuid: Uuid::new_v4(),
        name: name.into(),
    };
    assert_eq!(w.store.friends_mod(&id).unwrap(), FriendsMod::Missing);
    assert!(w.store.let_in(&id, None).is_err());

    w.publish(E4MC, json!([])).await;
    w.titles(&[E4MC]).await;
    pack = w.add(&pack, E4MC).await.unwrap().pack;
    assert_eq!(w.store.friends_mod(&id).unwrap(), FriendsMod::Ready);
    // This one is no real e4mc, so it can't be locked.
    let bob = [friend("Bob")];
    assert!(w.store.let_in(&id, Some(&bob)).is_err());
    assert!(!w.file(&pack, "whitelist.json").exists());
    w.store.let_in(&id, None).unwrap();

    let class: &[u8] = b"\xca\xfe\xba\xbe..useWhiteList..";
    let new = w.zip_of("e4mc.jar", &[("link/e4mc/Config.class", class)]);
    fs::copy(new, w.file(&pack, &pack.files[0].path)).unwrap();
    w.store.let_in(&id, Some(&bob)).unwrap();
    let list = || fs::read_to_string(w.file(&pack, "whitelist.json")).unwrap();
    assert!(list().contains("Bob"));
    w.store.update_friends(&[friend("Amy")]).unwrap();
    assert!(list().contains("Amy") && !list().contains("Bob"));

    let path = pack.files[0].path.clone();
    w.store.switch(&id, &[path], false).unwrap();
    assert!(matches!(
        w.store.friends_mod(&id).unwrap(),
        FriendsMod::Off(_)
    ));
}

/// Uses the real Modrinth. Run with `cargo test -- --ignored live`.
#[tokio::test]
#[ignore = "needs the internet"]
async fn live_add_a_data_pack_and_lock_a_world() {
    let api = Api::new(Endpoints::default()).unwrap();
    let dir = TempDir::new().unwrap();
    let store = Store::open(dir.path().join("packs")).unwrap();
    let all = crate::Filter::default();
    let found = api.search_data_packs("Terralith", "1.21.1", &all, 0).await;
    let hit = found.unwrap().hits.swap_remove(0);
    assert_eq!(hit.title, "Terralith");

    for (minecraft, loader) in [
        ("1.18.2", Loader::Fabric),
        ("1.20.1", Loader::Forge),
        ("1.21.1", Loader::NeoForge),
        ("26.1.2", Loader::Fabric),
    ] {
        let pack = store
            .create(&api, "Live", minecraft, loader, None)
            .await
            .unwrap();
        let add = store.add(&api, &pack.id, Kind::Mod, E4MC, false, &quiet);
        add.await.unwrap();
        // Fails if e4mc can't keep others out any more.
        store.let_in(&pack.id, Some(&[])).unwrap();
        println!("e4mc for {} {minecraft} can be locked", loader.name());
        if minecraft != "1.21.1" {
            continue;
        }
        let world = store.game_folder(&pack.id).unwrap().join("saves/Home");
        fs::create_dir_all(&world).unwrap();
        fs::write(world.join("level.dat"), "x").unwrap();
        let project = &hit.project_id;
        let ready = store.prepare_data_pack(&api, &pack.id, "Home", project, &quiet);
        store.finish_data_pack(ready.await.unwrap()).unwrap();
        let packs = store.data_packs(&api, &pack.id, "Home").await.unwrap();
        assert_eq!(packs[0].title, "Terralith");
    }
}
