//! Sizes, deleting backups, and cleaning up loader versions.

use super::*;

impl World {
    fn unused(&self, launcher: &Launcher) -> Vec<String> {
        let packs = self.store.list().unwrap();
        let unused = launcher.unused_versions(&packs).unwrap();
        unused.into_iter().map(|v| v.id).collect()
    }
}

#[tokio::test]
async fn measures_packs_and_their_backups() {
    let w = World::new().await;
    let (small, large) = (w.pack().await, w.pack().await);
    w.write(&small, "mods/a.jar", "12345");
    w.build(&large, "Home", &"x".repeat(5000));
    let whole = w.store.back_up(&large.id).unwrap();
    w.store.back_up_world(&large.id, "Home").unwrap();
    w.store.delete_world(&large.id, "Home").unwrap();
    w.write(&large, "mods/b.jar", "1234567");

    let all = w.store.storage().unwrap();
    let ids: Vec<_> = all.iter().map(|p| &p.id).collect();
    assert_eq!(ids, [&large.id, &small.id]);
    for pack in &all {
        let alone = w.store.pack_storage(&pack.id).unwrap();
        assert_eq!((alone.size, alone.mods), (pack.size, pack.mods));
        assert_eq!(alone.backups, pack.backups);
    }
    assert_eq!((all[1].mods, all[1].backups_size), (5, 0));
    assert_eq!((all[0].mods, all[0].worlds), (7, 0));
    assert!(all[0].backups_size > 10_000 && all[0].size > all[0].backups_size);
    let backups = &all[0].backups;
    assert_eq!(backups.len(), 2);
    let of_pack = backups.iter().find(|b| b.world.is_none()).unwrap();
    assert_eq!((&of_pack.id, of_pack.by_hand), (&whole.id, true));
    assert!(
        backups
            .iter()
            .all(|b| b.size > 5000 && b.gone_worlds == ["Home"])
    );
}

#[tokio::test]
async fn deletes_only_the_chosen_backups() {
    let w = World::new().await;
    let pack = w.pack().await;
    w.build(&pack, "Home", "home");
    let (first, second) = (w.store.back_up(&pack.id), w.store.back_up(&pack.id));
    let (first, second) = (first.unwrap(), second.unwrap());
    w.store.back_up_world(&pack.id, "Home").unwrap();
    let of_world = w.store.storage().unwrap().remove(0).backups;
    let of_world = of_world.into_iter().find(|b| b.world.is_some()).unwrap();

    for bad in ["", ".", "..", "../files", "gone"] {
        let both = [first.id.clone(), bad.to_owned()];
        assert!(w.store.delete_backups(&pack.id, &both).is_err(), "{bad}");
    }
    assert_eq!(w.store.backups(&pack.id).unwrap().len(), 2);

    let chosen = [first.id, of_world.id];
    w.store.delete_backups(&pack.id, &chosen).unwrap();
    let left = w.store.storage().unwrap().remove(0).backups;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].id, second.id);
    assert!(w.file(&pack, "saves/Home/region/r.0.0.mca").is_file());
}

#[tokio::test]
async fn an_older_backup_is_not_taken_for_the_last_update() {
    let w = World::new().await;
    let pack = w.pack().await;
    let folder = w.store.folder(&pack.id).unwrap();
    let update = || {
        let change = Change {
            path: None,
            title: "Fabric".into(),
            from: None,
            to: "1".into(),
        };
        backups::create(&folder, "Before updating", false, vec![change]).unwrap()
    };
    let (older, newer) = (update(), update());
    let run = w.store.last_run(&pack.id).unwrap().unwrap();
    assert_eq!(run.backup.id, newer.id);
    w.store.delete_backups(&pack.id, &[newer.id]).unwrap();
    assert!(w.store.last_run(&pack.id).unwrap().is_none());
    assert_eq!(w.store.backups(&pack.id).unwrap()[0].id, older.id);
    let next = update();
    // Only later ones count again. The clock may not have moved on yet.
    let run = w.store.last_run(&pack.id).unwrap();
    assert!(run.is_none_or(|run| run.backup.id == next.id));
}

#[tokio::test]
async fn offers_only_its_own_versions_that_nothing_uses() {
    let w = World::new().await;
    w.quilt_builds(&["0.29.10"]).await;
    let pack = w.pack_for(Loader::Quilt).await;
    let (folder, launcher) = w.launcher();
    let ours = "quilt-loader-0.29.10-1.21.1";
    let version = |id: &str, body: Value| {
        let at = folder.join("versions").join(id);
        fs::create_dir_all(&at).unwrap();
        fs::write(at.join(format!("{id}.json")), body.to_string()).unwrap();
    };
    let list = folder.join("launcher_profiles.json");
    let profiles = |profiles: Value| {
        fs::write(&list, json!({ "profiles": profiles }).to_string()).unwrap();
    };
    version("1.21.1", json!({ "id": "1.21.1" }));
    version("fabric-loader-0.1-1.21.1", json!({ "id": "x" }));
    w.play(&launcher, &pack).await.unwrap();
    assert!(w.unused(&launcher).is_empty());

    // Not played yet, but this pack will use it.
    profiles(json!({}));
    assert!(w.unused(&launcher).is_empty());

    // The pack is gone, and what it left in the list doesn't count.
    profiles(json!({ format!("modwright-{}", pack.id): { "lastVersionId": ours } }));
    w.store.delete(&pack.id).unwrap();
    assert_eq!(w.unused(&launcher), [ours]);

    // An installation the player made, another launcher, or another version.
    profiles(json!({ "mine": { "lastVersionId": ours } }));
    assert!(w.unused(&launcher).is_empty());
    profiles(json!({}));
    fs::write(
        folder.join("TlauncherProfiles.json"),
        format!("[\"{ours}\"]"),
    )
    .unwrap();
    assert!(w.unused(&launcher).is_empty());
    fs::remove_file(folder.join("TlauncherProfiles.json")).unwrap();
    version("custom", json!({ "id": "custom", "inheritsFrom": ours }));
    assert!(w.unused(&launcher).is_empty());
    fs::remove_dir_all(folder.join("versions/custom")).unwrap();

    let packs = w.store.list().unwrap();
    let delete = |id: &str| launcher.delete_versions(&packs, &[id.to_owned()]);
    for bad in ["1.21.1", "fabric-loader-0.1-1.21.1", "..", ""] {
        assert!(delete(bad).is_err(), "{bad}");
    }
    delete(ours).unwrap();
    assert!(!folder.join("versions").join(ours).exists());
    assert!(folder.join("versions/fabric-loader-0.1-1.21.1").is_dir());

    fs::write(&list, "{ half").unwrap();
    assert!(launcher.unused_versions(&packs).is_err());
}

#[tokio::test]
async fn does_not_claim_a_version_that_was_already_there() {
    let w = World::new().await;
    w.quilt_builds(&["0.29.10"]).await;
    let pack = w.pack_for(Loader::Quilt).await;
    let (folder, launcher) = w.launcher();
    // Somebody else's, and damaged, so it is downloaded again.
    fs::create_dir_all(folder.join("versions/quilt-loader-0.29.10-1.21.1")).unwrap();
    w.play(&launcher, &pack).await.unwrap();
    fs::write(folder.join("launcher_profiles.json"), "{}").unwrap();
    w.store.delete(&pack.id).unwrap();
    assert!(w.unused(&launcher).is_empty());
}

#[tokio::test]
async fn puts_the_screenshots_of_all_packs_together() {
    let w = World::new().await;
    let (one, two) = (w.pack().await, w.pack().await);
    w.write(&one, "screenshots/a.png", "x");
    w.write(&two, "screenshots/a.png", "x");
    w.write(&two, "screenshots/b.png", "x");
    let all = w.store.all_screenshots().unwrap();
    assert_eq!(all.len(), 3);
    assert_eq!(all.iter().filter(|s| s.pack == two.id).count(), 2);
}

#[tokio::test]
async fn keeps_backups_with_a_name() {
    let w = World::new().await;
    let pack = w.pack().await;
    let folder = w.store.folder(&pack.id).unwrap();
    let make = || backups::create(&folder, "Before updating", false, Vec::new()).unwrap();
    let first = make();
    let name = |name: &str| w.store.name_backup(&pack.id, &first.id, name);
    name(" Before the boss ").unwrap();
    for _ in 0..7 {
        make();
        backups::clean_up(&folder, 5);
    }
    let all = w.store.backups(&pack.id).unwrap();
    assert_eq!(all.len(), 6);
    let oldest = all.last().unwrap();
    assert_eq!(oldest.name.as_deref(), Some("Before the boss"));
    assert_eq!(oldest.reason, "Before updating");
    let stored = w.store.storage().unwrap().remove(0).backups;
    let stored = stored.last().unwrap();
    assert_eq!(
        (stored.reason.as_str(), stored.by_hand),
        ("Before the boss", true)
    );

    assert!(name(&"a".repeat(70)).is_err());
    assert!(w.store.name_backup(&pack.id, "../files", "x").is_err());
    name(" ").unwrap();
    assert_eq!(
        w.store.backups(&pack.id).unwrap().last().unwrap().name,
        None
    );
}
