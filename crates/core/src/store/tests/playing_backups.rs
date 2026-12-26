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
