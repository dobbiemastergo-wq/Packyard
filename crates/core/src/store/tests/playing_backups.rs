//! Worlds that are backed up by themselves, and worlds as a zip.

use super::*;
use crate::{PlayBackups, PlayMoment, file_id::identify};

impl World {
    fn played(&self, pack: &Pack, moment: PlayMoment) -> Vec<crate::WorldBackup> {
        let store = &self.store;
        store.back_up_played(&pack.id, moment, &quiet).unwrap();
        let mut worlds = store.worlds(&pack.id).unwrap();
        worlds.pop().map(|w| w.backups).unwrap_or_default()
    }

    fn in_backup(&self, pack: &Pack, backup: &str, file: &str) -> PathBuf {
        let folder = self.store.folder(&pack.id).unwrap();
        folder
            .join("world-backups")
            .join(backup)
            .join("saves/Home")
            .join(file)
    }
}

#[tokio::test]
async fn notices_worlds_that_were_played_while_packyard_was_closed() {
    let w = World::new().await;
    let pack = w.pack().await;
    let other = w.pack().await;
    w.build(&pack, "Home", "one");
    w.build(&other, "Old", "one");
    let missed = || w.store.missed_backups().unwrap();
    assert!(missed().packs.is_empty(), "nothing to compare with yet");

    // Both worlds are from long before Packyard was last open.
    let at = missed().at;
    let set = |pack: &Pack, world: &str, seconds: u64| {
        let level = w.file(pack, &format!("saves/{world}/level.dat"));
        let file = fs::File::options().write(true).open(level).unwrap();
        let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
        file.set_modified(time).unwrap();
    };
    set(&pack, "Home", at - 500);
    set(&other, "Old", at - 500);
    w.store.caught_up(at - 100).unwrap();
    assert!(missed().packs.is_empty());

    set(&pack, "Home", at - 50);
    let choices = w.store.play_backups().unwrap();
    let never = PlayBackups {
        after: false,
        ..choices
    };
    w.store.save_play_backups(never).unwrap();
    assert!(missed().packs.is_empty(), "the player doesn't want it");
    w.store.save_play_backups(choices).unwrap();
    assert_eq!(missed().packs, std::slice::from_ref(&pack.id));

    // Until it worked, it is still missed.
    assert_eq!(missed().packs.len(), 1);
    assert_eq!(w.played(&pack, PlayMoment::After).len(), 1);
    assert!(missed().packs.is_empty());
}

#[tokio::test]
async fn copies_worlds_from_normal_minecraft() {
    let _turn = GAMES.lock().await;
    let w = World::new().await;
    let pack = w.pack().await;
    // Builds them in a pack, and moves them to where the official launcher has them.
    let theirs = w.dir.path().join(".minecraft");
    w.build(&pack, "Home", "one");
    w.build(&pack, "Away", "two");
    fs::create_dir_all(theirs.join("saves/Not a world")).unwrap();
    for world in ["Home", "Away"] {
        fs::rename(
            w.file(&pack, &format!("saves/{world}")),
            theirs.join("saves").join(world),
        )
        .unwrap();
    }
    let before = tree(&theirs);
    let found = w.store.launcher_worlds(&theirs, Some(&pack.id)).unwrap();
    assert_eq!(found.len(), 2);

    let bring = |world: &'static str| w.store.bring_world(&theirs, world, &pack.id, &quiet);
    assert_eq!(bring("Home").await.unwrap(), "Home");
    assert_eq!(bring("Home").await.unwrap(), "Home (2)");
    let region = w.file(&pack, "saves/Home (2)/region/r.0.0.mca");
    assert_eq!(fs::read_to_string(region).unwrap(), "one");
    assert!(!w.file(&pack, "saves/Home/session.lock").exists());
    for odd in ["Gone", "..", "../saves/Home", "Not a world"] {
        assert!(bring(odd).await.is_err(), "{odd}");
    }

    w.get(
        "/minecraft.json",
        json!({ "versions": [
            { "id": "26.1", "type": "release" }, { "id": "1.21.1", "type": "release" },
        ] }),
    )
    .await;
    w.get(
        "/tag/game_version",
        json!([{ "version": "26.1", "version_type": "release" }]),
    )
    .await;
    let both = ["Home".to_owned(), "Away".to_owned()];
    let made = w.store.pack_of_worlds(&w.api, &theirs, &both, &quiet);
    let made = made.await.unwrap();
    assert_eq!((&*made.name, made.loader), ("My worlds", Loader::Vanilla));
    let known = found.iter().find_map(|f| f.world.minecraft.clone());
    assert_eq!(made.minecraft, known.unwrap_or_else(|| "26.1".into()));
    assert_eq!(w.store.worlds(&made.id).unwrap().len(), 2);
    let none = w.store.pack_of_worlds(&w.api, &theirs, &[], &quiet);
    assert!(none.await.is_err());
    assert_eq!(tree(&theirs), before, "the originals stay as they are");
}

/// Every file in a folder, with its contents and time.
fn tree(folder: &Path) -> Vec<(PathBuf, Vec<u8>, std::time::SystemTime)> {
    let files = walkdir::WalkDir::new(folder)
        .sort_by_file_name()
        .into_iter();
    let files = files
        .map(|entry| entry.unwrap())
        .filter(|e| e.file_type().is_file());
    files
        .map(|e| {
            let time = e.metadata().unwrap().modified().unwrap();
            (e.path().to_owned(), fs::read(e.path()).unwrap(), time)
        })
        .collect()
}

#[tokio::test]
async fn backs_up_worlds_that_changed_while_playing() {
    let w = World::new().await;
    let pack = w.pack().await;
    assert!(w.played(&pack, PlayMoment::Before).is_empty());
    w.build(&pack, "Home", "one");
    w.write(&pack, "saves/Home/region/r.5.5.mca", "far away");
    w.write(&pack, "saves/Home/session.lock", "x");

    let first = w.played(&pack, PlayMoment::Before);
    assert_eq!(first[0].reason, "Before you played");
    assert!(!first[0].by_hand);
    assert_eq!(
        w.played(&pack, PlayMoment::After).len(),
        1,
        "nothing changed"
    );

    w.write(&pack, "saves/Home/region/r.0.0.mca", "changed");
    let second = w.played(&pack, PlayMoment::After);
    assert_eq!(second[0].reason, "After you played");
    assert_eq!(second.len(), 2);
    assert_eq!(w.played(&pack, PlayMoment::Before).len(), 2);

    // Only what changed takes up space again, and the world itself shares nothing.
    let names = |file: &Path| identify(file).unwrap().1;
    let far = "region/r.5.5.mca";
    assert_eq!(names(&w.in_backup(&pack, &second[0].id, far)), 2);
    assert_eq!(
        names(&w.in_backup(&pack, &second[0].id, "region/r.0.0.mca")),
        1
    );
    assert_eq!(names(&w.file(&pack, "saves/Home/region/r.5.5.mca")), 1);
    assert!(!w.in_backup(&pack, &second[0].id, "session.lock").exists());
    let changed = w.in_backup(&pack, &second[0].id, "region/r.0.0.mca");
    assert_eq!(fs::read_to_string(changed).unwrap(), "changed");
    let old = w.in_backup(&pack, &first[0].id, "region/r.0.0.mca");
    assert_ne!(fs::read_to_string(old).unwrap(), "changed");

    // One that the player made has its own files.
    w.store.back_up_world(&pack.id, "Home").unwrap();
    let mine = w
        .store
        .worlds(&pack.id)
        .unwrap()
        .remove(0)
        .backups
        .remove(0);
    assert_eq!(names(&w.in_backup(&pack, &mine.id, far)), 1);

    // Going back gives the world files of its own too.
    w.store
        .restore_world(&pack.id, "Home", &first[0].id)
        .unwrap();
    assert_eq!(names(&w.file(&pack, "saves/Home/region/r.5.5.mca")), 1);
}

#[tokio::test]
async fn keeps_the_last_five_from_playing_apart_from_the_others() {
    let w = World::new().await;
    let pack = w.pack().await;
    w.build(&pack, "Home", "0");
    w.store.back_up_world(&pack.id, "Home").unwrap();
    let mine = w
        .store
        .worlds(&pack.id)
        .unwrap()
        .remove(0)
        .backups
        .remove(0);
    w.store.restore_world(&pack.id, "Home", &mine.id).unwrap();
    for i in 0..8 {
        w.write(&pack, "saves/Home/region/r.0.0.mca", "x".repeat(i + 10));
        w.played(&pack, PlayMoment::After);
    }
    let all = w.played(&pack, PlayMoment::After);
    assert_eq!(all.iter().filter(|b| b.played).count(), 5);
    assert_eq!(all.iter().filter(|b| b.by_hand).count(), 1);
    assert_eq!(all.len(), 7, "going back made one too");
}

#[tokio::test]
async fn keeps_as_many_as_the_player_chose() {
    let w = World::new().await;
    let pack = w.pack().await;
    w.build(&pack, "Home", "0");
    let choose = |keep| {
        let choices = PlayBackups {
            keep,
            ..PlayBackups::default()
        };
        w.store.save_play_backups(choices).unwrap();
    };
    let played = |times: std::ops::Range<usize>| {
        for i in times {
            w.write(&pack, "saves/Home/region/r.0.0.mca", "x".repeat(i + 10));
            w.played(&pack, PlayMoment::After);
        }
        w.played(&pack, PlayMoment::After).len()
    };
    choose(10);
    assert_eq!(played(0..12), 10);
    // Fewer counts from the next backup, and there are never fewer than three.
    choose(1);
    assert_eq!(played(12..13), 3);
}

#[tokio::test]
async fn leaves_it_to_the_player_when_to_back_up() {
    let w = World::new().await;
    let pack = w.pack().await;
    w.build(&pack, "Home", "one");
    let both = PlayBackups::default();
    assert_eq!(w.store.play_backups().unwrap(), both);
    assert!(both.before && both.after);
    let only = |before, after| {
        let choices = PlayBackups {
            before,
            after,
            ..both
        };
        w.store.save_play_backups(choices).unwrap();
    };
    only(false, true);
    assert!(w.played(&pack, PlayMoment::Before).is_empty());
    only(true, false);
    assert!(w.played(&pack, PlayMoment::After).is_empty());
    assert_eq!(w.played(&pack, PlayMoment::Before).len(), 1);
}

#[tokio::test]
async fn makes_a_zip_that_a_friend_can_add() {
    let w = World::new().await;
    let (mine, theirs) = (w.pack().await, w.pack().await);
    let level = super::worlds::file("Data", &[]);
    w.write(&mine, "saves/Home/level.dat", &level);
    w.write(&mine, "saves/Home/region/r.0.0.mca", "land");
    w.write(&mine, "saves/Home/session.lock", "x");
    let zip = w.dir.path().join("Home.zip");
    w.store.zip_world(&mine.id, "Home", &zip, &quiet).unwrap();
    assert!(!w.dir.path().join("Home.zip.part").exists());

    let sorted = w
        .store
        .sort_maps(&theirs.id, std::slice::from_ref(&zip))
        .unwrap();
    assert_eq!(sorted.maps.len(), 1);
    w.store.add_map(&theirs.id, &zip).unwrap();
    let land = w.file(&theirs, "saves/Home/region/r.0.0.mca");
    assert_eq!(fs::read_to_string(land).unwrap(), "land");
    assert_eq!(
        fs::read(w.file(&theirs, "saves/Home/level.dat")).unwrap(),
        level
    );
    assert!(!w.file(&theirs, "saves/Home/session.lock").exists());

    assert!(w.store.zip_world(&mine.id, "Gone", &zip, &quiet).is_err());
    assert!(zip.is_file(), "the good one stays");
}
