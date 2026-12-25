//! Mods on trial, and what is said before a file is removed.

use std::time::{Duration, SystemTime};

use flate2::{Compression, write::GzEncoder};

use super::{
    updates::{Shop, fabric, jar},
    *,
};
use crate::{PlayedWorld, RunState, nbt::tests as nbt};

const FINE: &str = "[12:00:00] [Render thread/INFO]: Sound engine started\n";

fn needs(project: &str) -> Value {
    json!({ "project_id": project, "version_id": null, "dependency_type": "required" })
}

impl World {
    async fn trial(&self, pack: &Pack, project: &str) -> Pack {
        let tried = self.store.try_mod(&self.api, &pack.id, project, &quiet);
        tried.await.unwrap().pack
    }

    fn state(&self) -> Option<RunState> {
        self.store.trials().unwrap().first().map(|t| t.state)
    }

    fn extras(&self, pack: &Pack, path: &str) -> Vec<String> {
        self.store
            .check_removal(&pack.id, &[path.into()], false)
            .unwrap()
            .extras
    }

    /// A world that was last played this many seconds from now.
    fn world(&self, pack: &Pack, folder: &str, from_now: i64, more: &[u8], root: &[u8]) {
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let played = (now.unwrap().as_secs() as i64 + from_now) * 1000;
        let inside = [
            &nbt::named(4, "LastPlayed", &played.to_be_bytes())[..],
            more,
            &[0],
        ];
        let data = nbt::named(10, "Data", &inside.concat());
        let level = nbt::named(10, "", &[&data[..], root, &[0]].concat());
        let mut zip = GzEncoder::new(Vec::new(), Compression::fast());
        zip.write_all(&level).unwrap();
        let file = format!("saves/{folder}/level.dat");
        self.write(pack, &file, zip.finish().unwrap());
    }
}

fn names(worlds: &[PlayedWorld]) -> Vec<&str> {
    let mut names: Vec<&str> = worlds.iter().map(|w| w.world.folder.as_str()).collect();
    names.sort_unstable();
    names
}

fn paths(pack: &Pack) -> Vec<&str> {
    pack.files.iter().map(|f| f.path.as_str()).collect()
}

fn owned(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|p| (*p).to_owned()).collect()
}

#[tokio::test]
async fn undoes_a_trial_with_what_it_brought() {
    let w = World::new().await;
    w.titles(&["a", "b", "lib", "off"]).await;
    w.publish("off", json!([])).await;
    w.publish("lib", json!([])).await;
    w.publish("a", json!([needs("lib"), needs("off")])).await;
    w.publish("b", json!([needs("lib")])).await;
    let pack = w.pack().await;
    w.add(&pack, "off").await.unwrap();
    let off = owned(&["mods/off.jar"]);
    w.store.switch(&pack.id, &off, false).unwrap();

    let tried = w.trial(&pack, "a").await;
    let all = ["mods/off.jar", "mods/a.jar", "mods/lib.jar"];
    assert_eq!(paths(&tried), all);
    assert_eq!(w.state(), Some(RunState::NotPlayed));

    // The player's own mod stays, but goes back to how it was.
    let extras = w.extras(&pack, "mods/a.jar");
    assert_eq!(extras, ["mods/lib.jar"]);
    let gone = [owned(&["mods/a.jar"]), extras].concat();
    let left = w.store.remove_files(&pack.id, &gone, &[]).unwrap();
    assert_eq!(paths(&left), ["mods/off.jar.disabled"]);
    assert_eq!(w.state(), None);

    // What another mod needs in the meantime stays.
    w.trial(&pack, "a").await;
    w.add(&pack, "b").await.unwrap();
    assert!(w.extras(&pack, "mods/a.jar").is_empty());
    let gone = owned(&["mods/a.jar"]);
    let left = w.store.remove_files(&pack.id, &gone, &[]).unwrap();
    let all = ["mods/off.jar.disabled", "mods/lib.jar", "mods/b.jar"];
    assert_eq!(paths(&left), all);
    w.assert_tidy();
}

#[tokio::test]
async fn offers_to_remove_what_needs_it_as_well() {
    let mut s = Shop::new(Loader::Fabric).await;
    // Only the file of `c` itself says that it needs `b`.
    let files = [
        ("lib", json!({})),
        ("own", json!({})),
        ("a", json!({ "depends": { "lib": "*" } })),
    ];
    for (id, depends) in files {
        s.sell(id, 1, fabric(id, "1", depends), json!([])).await;
    }
    s.sell("b", 1, fabric("b", "1", json!({})), json!([needs("a")]))
        .await;
    s.sell(
        "c",
        1,
        fabric("c", "1", json!({ "depends": { "b": "*", "gone": "*" } })),
        json!([needs("own")]),
    )
    .await;
    let mut pack = s.pack_with(&["lib", "own", "a", "b", "c"]).await;
    for file in &mut pack.files[..2] {
        file.automatic = true;
    }
    write_pack(&s.w.store.folder(&pack.id).unwrap(), &pack).unwrap();
    let check = |path: &str, along| {
        s.w.store
            .check_removal(&pack.id, &[path.into()], along)
            .unwrap()
    };
    let found = check("mods/a-1.jar", true);
    assert_eq!(found.dependents, ["mods/b-1.jar", "mods/c-1.jar"]);
    assert_eq!(found.extras, ["mods/own-1.jar"]);
    let found = check("mods/a-1.jar", false);
    assert_eq!(found.dependents.len(), 2);
    assert!(found.extras.is_empty());
    assert!(check("mods/c-1.jar", true).dependents.is_empty());
    // Several at once. What is chosen already isn't named as needing the others.
    let both = ["mods/a-1.jar".into(), "mods/b-1.jar".into()];
    let found = s.w.store.check_removal(&pack.id, &both, true).unwrap();
    assert_eq!(found.dependents, ["mods/c-1.jar"]);
}

#[tokio::test]
async fn asks_after_a_game_until_the_mod_is_kept() {
    let w = World::new().await;
    w.titles(&["a"]).await;
    w.publish("a", json!([])).await;
    let pack = w.pack().await;
    w.write(&pack, "logs/latest.log", FINE);
    let log = fs::File::options()
        .write(true)
        .open(w.file(&pack, "logs/latest.log"))
        .unwrap();
    log.set_modified(SystemTime::now() - Duration::from_secs(60))
        .unwrap();
    w.trial(&pack, "a").await;
    assert_eq!(w.state(), Some(RunState::NotPlayed));

    w.write(&pack, "logs/latest.log", "[12:00:00] Loading 3 mods\n");
    assert_eq!(w.state(), Some(RunState::Unclear));
    w.write(&pack, "logs/latest.log", FINE);
    assert_eq!(w.state(), Some(RunState::Fine));
    w.write(&pack, "hs_err_pid12.log", "");
    assert_eq!(w.state(), Some(RunState::Crashed));

    w.store.keep_mod(&pack.id, "a").unwrap();
    assert_eq!(w.state(), None);
    assert_eq!(paths(&w.store.get(&pack.id).unwrap()), ["mods/a.jar"]);

    // A trial is over when the mod is gone, also if it is added again later.
    let gone = owned(&["mods/a.jar"]);
    w.store.remove_files(&pack.id, &gone, &[]).unwrap();
    w.trial(&pack, "a").await;
    w.store.remove_file(&pack.id, "mods/a.jar").unwrap();
    assert_eq!(w.state(), None);
    w.add(&pack, "a").await.unwrap();
    assert_eq!(w.state(), None);
}

#[tokio::test]
async fn offers_only_what_nothing_else_needs() {
    let mut s = Shop::new(Loader::Fabric).await;
    let deps = |all: &[&str]| json!(all.iter().map(|p| needs(p)).collect::<Vec<_>>());
    let plain = |id: &str| fabric(id, "1.0", json!({}));
    s.sell("a", 1, plain("a"), deps(&["b", "c", "d"])).await;
    s.sell("b", 1, plain("b"), deps(&["c"])).await;
    s.sell("c", 1, plain("c"), deps(&["b"])).await;
    s.sell("d", 1, plain("d"), json!([])).await;
    let mut pack = s.pack_with(&["a", "b", "c", "d"]).await;
    let (a, b, c, d) = (
        "mods/a-1.jar",
        "mods/b-1.jar",
        "mods/c-1.jar",
        "mods/d-1.jar",
    );
    // All of them were chosen by the player.
    assert!(s.w.extras(&pack, a).is_empty());

    for file in &mut pack.files[1..] {
        file.automatic = true;
    }
    write_pack(&s.w.store.folder(&pack.id).unwrap(), &pack).unwrap();
    // Two that only need each other go together.
    assert_eq!(s.w.extras(&pack, a), [b, c, d]);

    // A mod the player put in the folder, which only says itself what it needs.
    let own = |rules| fabric("own", "1.0", rules);
    s.w.write(
        &pack,
        "mods/own.jar",
        own(json!({ "depends": { "d": "*" } })),
    );
    assert_eq!(s.w.extras(&pack, a), [b, c]);
    s.w.write(
        &pack,
        "mods/own.jar",
        own(json!({ "depends": { "b": "*" } })),
    );
    assert_eq!(s.w.extras(&pack, a), [d]);
}

#[tokio::test]
async fn finds_the_worlds_a_mod_was_played_in() {
    let mut s = Shop::new(Loader::Fabric).await;
    let content = json!({ "id": "a", "version": "1.0" }).to_string();
    let blocks = [
        ("fabric.mod.json", content.as_bytes()),
        ("assets/a/blockstates/thing.json", b"{}"),
    ];
    s.sell("a", 1, jar(&blocks), json!([])).await;
    let looks = fabric("b", "1.0", json!({ "environment": "client" }));
    s.sell("b", 1, looks, json!([])).await;
    s.sell("c", 1, fabric("c", "1.0", json!({})), json!([needs("a")]))
        .await;
    let mut pack = s.pack_with(&["a", "b", "c"]).await;
    pack.files[0].automatic = true;
    write_pack(&s.w.store.folder(&pack.id).unwrap(), &pack).unwrap();
    let w = &s.w;
    let check = |path: &str| {
        w.store
            .check_removal(&pack.id, &[path.into()], false)
            .unwrap()
    };

    w.world(&pack, "Before", -1000, &[], &[]);
    assert!(check("mods/a-1.jar").worlds.is_empty());
    w.world(&pack, "After", 1000, &[], &[]);
    let enabled = [&[8, 0, 0, 0, 2][..], &nbt::text("vanilla"), &nbt::text("a")];
    let packs = nbt::named(9, "Enabled", &enabled.concat());
    let packs = nbt::named(10, "DataPacks", &[&packs[..], &[0]].concat());
    w.world(&pack, "Copied", -1000, &packs, &[]);

    let found = check("mods/a-1.jar");
    assert_eq!(names(&found.worlds), ["After", "Copied"]);
    assert_eq!(found.adds_things, ["mods/a-1.jar"]);
    // Worlds don't notice a mod that only changes how the game looks.
    assert!(check("mods/b-1.jar").worlds.is_empty());
    // The mod that goes along with this one is what the worlds would miss.
    let found = check("mods/c-1.jar");
    assert_eq!(found.extras, ["mods/a-1.jar"]);
    assert_eq!(names(&found.worlds), ["After", "Copied"]);
    let copied = found.worlds.iter().find(|x| x.world.folder == "Copied");
    assert_eq!(copied.unwrap().with, ["mods/a-1.jar"]);
}

#[tokio::test]
async fn believes_the_mod_list_that_neoforge_saves() {
    let mut s = Shop::new(Loader::NeoForge).await;
    let toml = b"modLoader=\"javafml\"\n[[mods]]\nmodId=\"a\"\nversion=\"1.0\"\n";
    let body = jar(&[("META-INF/neoforge.mods.toml", toml)]);
    s.sell("a", 1, body, json!([])).await;
    let pack = s.pack_with(&["a"]).await;
    let list = |id: &str| {
        let one = [&nbt::named(8, "ModId", &nbt::text(id))[..], &[0]].concat();
        let all = [&[10, 0, 0, 0, 1][..], &one].concat();
        let list = nbt::named(9, "LoadingModList", &all);
        nbt::named(10, "fml", &[&list[..], &[0]].concat())
    };
    s.w.world(&pack, "With", -1000, &[], &list("a"));
    s.w.world(&pack, "Without", 1000, &[], &list("other"));
    let found =
        s.w.store
            .check_removal(&pack.id, &["mods/a-1.jar".into()], false)
            .unwrap();
    assert_eq!(names(&found.worlds), ["With"]);
}

#[tokio::test]
async fn backs_worlds_up_before_removing() {
    let w = World::new().await;
    w.titles(&["a"]).await;
    w.publish("a", json!([])).await;
    let pack = w.pack().await;
    w.add(&pack, "a").await.unwrap();
    w.world(&pack, "Home", 0, &[], &[]);
    w.world(&pack, "Other", 0, &[], &[]);
    let gone = owned(&["mods/a.jar"]);

    // Nothing is removed without the backup that was asked for.
    let missing = owned(&["Nowhere"]);
    assert!(w.store.remove_files(&pack.id, &gone, &missing).is_err());
    assert!(w.file(&pack, "mods/a.jar").is_file());

    let home = owned(&["Home"]);
    w.store.remove_files(&pack.id, &gone, &home).unwrap();
    assert!(!w.file(&pack, "mods/a.jar").exists());
    let worlds = w.store.worlds(&pack.id).unwrap();
    let of = |name| &worlds.iter().find(|x| x.folder == name).unwrap().backups;
    assert_eq!(of("Home")[0].reason, "Before removing A");
    assert!(of("Other").is_empty());
}

#[tokio::test]
async fn assumes_the_worst_about_older_and_copied_packs() {
    let w = World::new().await;
    w.titles(&["a"]).await;
    w.publish("a", json!([])).await;
    let pack = w.pack().await;
    w.add(&pack, "a").await.unwrap();
    w.world(&pack, "Old", -1000, &[], &[]);
    let worlds = || {
        let found = w
            .store
            .check_removal(&pack.id, &["mods/a.jar".into()], false)
            .unwrap();
        found.worlds.len()
    };
    assert_eq!(worlds(), 0);
    let folder = w.store.folder(&pack.id).unwrap();
    let now = w.store.get(&pack.id).unwrap();
    fs::remove_file(folder.join("since.json")).unwrap();
    write_pack(&folder, &now).unwrap();
    assert_eq!(worlds(), 1);
    // Still so after it was gone for a while.
    write_pack(&folder, &pack).unwrap();
    write_pack(&folder, &now).unwrap();
    assert_eq!(worlds(), 1);
}

#[tokio::test]
async fn finds_the_helper_mods_that_nothing_needs_any_more() {
    let w = World::new().await;
    w.titles(&["a", "b", "lib", "deeper"]).await;
    w.publish("deeper", json!([])).await;
    w.publish("lib", json!([needs("deeper")])).await;
    w.publish("a", json!([needs("lib")])).await;
    w.publish("b", json!([needs("lib")])).await;
    let pack = w.pack().await;
    w.add(&pack, "a").await.unwrap();
    w.add(&pack, "b").await.unwrap();
    let unneeded = || w.store.unneeded_mods(&pack.id).unwrap();
    assert!(unneeded().is_empty());

    w.store.remove_file(&pack.id, "mods/a.jar").unwrap();
    assert!(unneeded().is_empty());
    w.store.remove_file(&pack.id, "mods/b.jar").unwrap();
    let mut found = unneeded();
    found.sort_unstable();
    assert_eq!(found, ["mods/deeper.jar", "mods/lib.jar"]);
}
