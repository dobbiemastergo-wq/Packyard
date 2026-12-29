//! Worlds that could get lost or damaged when something goes wrong, or when
//! something is in an unexpected place.

use super::{
    land::{chunk, chunks, region},
    *,
};
use crate::{
    PlayMoment,
    nbt::tests::named,
    store::{backups, world_ids::ID},
};

fn long(name: &str, value: i64) -> Vec<u8> {
    named(4, name, &value.to_be_bytes())
}

impl World {
    fn worlds_folder(&self, pack: &Pack) -> PathBuf {
        self.file(pack, "saves")
    }

    fn text_in(&self, pack: &Pack, file: &str) -> Option<String> {
        fs::read_to_string(self.file(pack, file)).ok()
    }

    fn automatic_backup(&self, pack: &Pack) -> crate::Snapshot {
        let folder = self.store.folder(&pack.id).unwrap();
        backups::create(&folder, "Before something", false, Vec::new()).unwrap()
    }
}

#[tokio::test]
async fn undoing_a_change_keeps_what_was_played_since() {
    let w = World::new().await;
    let pack = w.pack().await;
    w.build(&pack, "Home", "before");
    // The PC went off while a backup was put back, and then the official launcher
    // started the game.
    let swap = w.file(&pack, "../.swap");
    fs::create_dir_all(swap.join("old")).unwrap();
    fs::rename(w.worlds_folder(&pack), swap.join("old/saves")).unwrap();
    w.build(&pack, "Home", "played");
    // This one was only put there by the change.
    w.build(&pack, "Copy", "copy");
    fs::remove_file(w.file(&pack, "saves/Copy/session.lock")).unwrap();

    w.store.back_up_world(&pack.id, "Home").unwrap();
    let home = "saves/Home/region/r.0.0.mca";
    assert_eq!(w.text_in(&pack, home).unwrap(), "before");
    assert!(!swap.exists() && !w.file(&pack, "saves/Copy").exists());
    let worlds = w.store.worlds(&pack.id).unwrap();
    assert_eq!(worlds.len(), 1);
    let kept = worlds[0].backups.last().unwrap();
    assert!(kept.by_hand, "it is never cleaned up");
    w.store.restore_world(&pack.id, "Home", &kept.id).unwrap();
    assert_eq!(w.text_in(&pack, home).unwrap(), "played");
}

#[tokio::test]
async fn a_world_that_was_played_during_a_change_stays_whole() {
    let w = World::new().await;
    let pack = w.pack().await;
    w.build(&pack, "Home", "before");
    let swap = w.file(&pack, "../.swap");
    fs::create_dir_all(swap.join("old")).unwrap();
    let old = swap.join("old/saves");
    fs::rename(w.worlds_folder(&pack), &old).unwrap();
    // A change doesn't copy worlds that stay, so both have the same files. The game
    // writes in some of them, and puts others in their place.
    let new = w.worlds_folder(&pack);
    backups::link(&old, &new).unwrap();
    fs::write(new.join("Home/region/r.0.0.mca"), "played").unwrap();
    fs::remove_file(new.join("Home/level.dat")).unwrap();
    crate::level::tests::write(&new.join("Home/level.dat"), "Played");
    fs::write(new.join("Home/session.lock"), "x").unwrap();

    w.store.back_up_world(&pack.id, "Home").unwrap();
    let home = "saves/Home/region/r.0.0.mca";
    assert_eq!(w.text_in(&pack, home).unwrap(), "played");
    let worlds = w.store.worlds(&pack.id).unwrap();
    assert_eq!(worlds[0].name, "Played");
    assert!(!swap.exists());
}

#[cfg(windows)]
#[tokio::test]
async fn does_not_mix_worlds_whose_names_differ_in_capitals() {
    let w = World::new().await;
    let pack = w.pack().await;
    w.build(&pack, "Home", "old");
    let backup = w.store.back_up(&pack.id).unwrap();
    let saves = w.worlds_folder(&pack);
    fs::rename(saves.join("Home"), saves.join("home")).unwrap();
    w.build(&pack, "home", "new");
    w.write(&pack, "saves/home/region/r.1.1.mca", "newer part");

    w.store.restore(&pack.id, &backup.id, true).unwrap();
    assert_eq!(
        w.text_in(&pack, "saves/Home/region/r.0.0.mca").unwrap(),
        "old"
    );
    assert!(!w.file(&pack, "saves/Home/region/r.1.1.mca").exists());
}

#[tokio::test]
async fn going_back_keeps_loose_files_between_the_worlds() {
    let w = World::new().await;
    let pack = w.pack().await;
    w.build(&pack, "Home", "old");
    w.write(&pack, "saves/both.zip", "then");
    let backup = w.store.back_up(&pack.id).unwrap();
    w.write(&pack, "saves/both.zip", "now");
    w.write(&pack, "saves/my own copy.zip", "mine");
    w.store.restore(&pack.id, &backup.id, true).unwrap();
    assert_eq!(w.text_in(&pack, "saves/both.zip").unwrap(), "then");
    assert_eq!(w.text_in(&pack, "saves/my own copy.zip").unwrap(), "mine");
}

#[tokio::test]
async fn going_back_to_the_oldest_backup_keeps_it() {
    let w = World::new().await;
    let pack = w.pack().await;
    let id = &pack.id;
    w.build(&pack, "Home", "first");
    let oldest = w.automatic_backup(&pack);
    for _ in 0..4 {
        w.automatic_backup(&pack);
    }
    // Without its worlds, so those are only in the backup.
    w.store.restore(id, &oldest.id, false).unwrap();
    let left = w.store.backups(id).unwrap();
    assert!(left.iter().any(|b| b.id == oldest.id));
    assert_eq!(left.len(), 6);

    for _ in 0..5 {
        let worlds = w.store.worlds(id).unwrap();
        let from = worlds[0].backups.last().unwrap().id.clone();
        w.store.restore_world(id, "Home", &from).unwrap();
    }
    let own = |w: &World| -> Vec<String> {
        let worlds = w.store.worlds(id).unwrap();
        let own = worlds[0].backups.iter().filter(|b| !b.of_pack);
        own.map(|b| b.id.clone()).collect()
    };
    let last = own(&w).pop().unwrap();
    w.store.restore_world(id, "Home", &last).unwrap();
    assert!(own(&w).contains(&last));
}

#[tokio::test]
async fn keeps_all_of_a_chunk_that_forge_made_very_large() {
    let w = World::new().await;
    let pack = w.pack().await;
    // Forge lets a chunk be larger than Minecraft can write down. The size is then
    // only in front of the chunk itself.
    let large = [&vec![0; 300 * 4096][..], b"the end"].concat();
    let empty = chunk(0, &[]);
    let mut data = region(&[((5, 5), &empty)]);
    let start = data.len() / 4096;
    data.extend((large.len() as u32 + 1).to_be_bytes());
    data.push(3);
    data.extend(&large);
    data.resize(data.len().next_multiple_of(4096), 0);
    let place = (start as u32) << 8 | 255;
    let at = (20 + 20 * 32) * 4;
    data[at..at + 4].copy_from_slice(&place.to_be_bytes());
    w.write(&pack, "saves/Home/region/r.2.2.mca", &data);
    w.write(&pack, "saves/Home/level.dat", "x");

    w.store.make_smaller(&pack.id, "Home", 15, &quiet).unwrap();
    let after = fs::read(w.file(&pack, "saves/Home/region/r.2.2.mca")).unwrap();
    let left = chunks(&after);
    assert_eq!(left.len(), 1);
    assert_eq!(left[&(20, 20)].1[..4], data[start * 4096..][..4]);
    assert_eq!(after[8192..], data[start * 4096..]);
}

#[tokio::test]
async fn makes_no_world_that_a_search_would_throw_away() {
    let w = World::new().await;
    let pack = w.pack().await;
    w.write(&pack, "mods/a.jar", "a mod");
    let make = || w.store.create_world(&pack.id, "Mine", "1", false, false);
    w.store.start_search(&pack.id, None).unwrap();
    assert!(make().is_err());
    w.store.end_search(&pack.id, false).unwrap();
    let held = w.store.claim(&pack.id).unwrap();
    assert!(make().is_err(), "something is moving its worlds");
    drop(held);
    make().unwrap();
}

#[tokio::test]
async fn makes_no_backup_of_worlds_that_are_being_played() {
    let _turn = GAMES.lock().await;
    let w = World::new().await;
    let pack = w.pack().await;
    w.build(&pack, "Home", "home");
    let folder = w.store.folder(&pack.id).unwrap();
    let (shell, args): (_, &[&str]) = if cfg!(windows) {
        ("cmd", &["/k", "rem", "--gameDir"])
    } else {
        ("sh", &["-c", "read wait; true", "sh", "--gameDir"])
    };
    let mut game = std::process::Command::new(shell)
        .args(args)
        .arg(w.store.game_folder(&pack.id).unwrap())
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    while !crate::playing().contains(&pack.id) {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    // As if the game was started after the first look.
    let made = backups::create(&folder, "Before something", false, Vec::new());
    game.kill().unwrap();
    game.wait().unwrap();
    assert!(made.unwrap_err().to_string().contains("Close Minecraft"));
    assert!(w.store.backups(&pack.id).unwrap().is_empty());
}

impl World {
    /// Lets a world change and be backed up, a number of times.
    fn play_often(&self, pack: &Pack, world: &str, times: std::ops::Range<usize>) {
        for i in times {
            let region = format!("saves/{world}/region/r.0.0.mca");
            self.write(pack, &region, "x".repeat(i + 1));
            let store = &self.store;
            store
                .back_up_played(&pack.id, PlayMoment::After, &quiet)
                .unwrap();
        }
    }

    /// Newest first.
    fn own_backups(&self, pack: &Pack, world: &str) -> Vec<String> {
        let worlds = self.store.worlds(&pack.id).unwrap();
        let found = worlds.into_iter().find(|w| w.folder == world);
        let backups = found.map(|w| w.backups).unwrap_or_default();
        backups.into_iter().map(|b| b.id).collect()
    }

    /// As the game writes it.
    fn seeded(&self, pack: &Pack, world: &str, seed: i64, age: i64) {
        let inside = [long("RandomSeed", seed), long("Time", age)];
        let level = super::worlds::file("Data", &inside);
        self.write(pack, &format!("saves/{world}/level.dat"), level);
    }

    /// Backups made before worlds had an id.
    fn forget_ids(&self, pack: &Pack) {
        let folder = self.store.folder(&pack.id).unwrap();
        for entry in walkdir::WalkDir::new(folder) {
            let entry = entry.unwrap();
            if entry.file_name() == ID {
                fs::remove_file(entry.path()).unwrap();
            }
        }
    }
}

#[tokio::test]
async fn a_new_world_leaves_the_backups_of_an_earlier_one() {
    let _turn = GAMES.lock().await;
    let w = World::new().await;
    let pack = w.pack().await;
    let (id, world) = (&*pack.id, "New World");
    let saves = w.worlds_folder(&pack);
    w.seeded(&pack, world, 1, 100);
    w.play_often(&pack, world, 0..7);
    let old = w.own_backups(&pack, world);
    assert_eq!(old.len(), 5, "its own are cleaned up");

    // Deleted and made again in the game, even with the same seed.
    fs::remove_dir_all(saves.join(world)).unwrap();
    w.seeded(&pack, world, 1, 100);
    w.play_often(&pack, world, 10..18);
    for _ in 0..8 {
        w.store
            .change_world(id, world, ("Before a test", false), |from, to| {
                backups::copy(from, to)
            })
            .unwrap();
    }
    let all = w.own_backups(&pack, world);
    assert!(old.iter().all(|b| all.contains(b)));
    assert_eq!(all.len(), 5 + 5 + 5, "old, played and changed");

    // The old one comes back as itself, and only its own backups are cleaned up.
    w.store.restore_world(id, world, &old[0]).unwrap();
    w.play_often(&pack, world, 20..22);
    let now = w.own_backups(&pack, world);
    let new = all.iter().filter(|b| !old.contains(b));
    assert!(new.clone().all(|b| now.contains(b)));
    assert!(now.contains(&old[0]) && !now.contains(&old[4]));
}

#[tokio::test]
async fn older_backups_belong_to_the_world_with_their_seed() {
    let _turn = GAMES.lock().await;
    let w = World::new().await;
    let pack = w.pack().await;
    w.seeded(&pack, "Home", 1, 100);
    w.play_often(&pack, "Home", 0..5);
    let mine = w.own_backups(&pack, "Home");
    w.forget_ids(&pack);
    // Nothing changed, so this alone makes no backup.
    w.store
        .back_up_played(&pack.id, PlayMoment::Before, &quiet)
        .unwrap();
    assert_eq!(w.own_backups(&pack, "Home"), mine);
    w.play_often(&pack, "Home", 5..7);
    let now = w.own_backups(&pack, "Home");
    assert_eq!(now.len(), 5, "they are still its own");
    assert_eq!(now[2..], mine[..3]);

    // A world with another seed, and one that was played for less long.
    for (seed, age) in [(2, 500), (1, 5)] {
        w.forget_ids(&pack);
        let before = w.own_backups(&pack, "Home");
        fs::remove_dir_all(w.file(&pack, "saves/Home")).unwrap();
        w.seeded(&pack, "Home", seed, age);
        w.play_often(&pack, "Home", 10..17);
        let after = w.own_backups(&pack, "Home");
        assert!(before.iter().all(|b| after.contains(b)), "{seed}");
    }
}

#[tokio::test]
async fn a_copy_is_a_world_of_its_own() {
    let _turn = GAMES.lock().await;
    let w = World::new().await;
    let (one, two) = (w.pack().await, w.pack().await);
    w.seeded(&one, "Home", 1, 100);
    w.play_often(&one, "Home", 0..1);
    assert!(w.file(&one, "saves/Home").join(ID).is_file());
    let zip = w.dir.path().join("Home.zip");
    w.store.zip_world(&one.id, "Home", &zip, &quiet).unwrap();

    w.store.copy_world(&one.id, "Home", &two.id).unwrap();
    w.play_often(&two, "Home", 0..5);
    let old = w.own_backups(&two, "Home");
    for again in ["copy", "zip"] {
        fs::remove_dir_all(w.file(&two, "saves/Home")).unwrap();
        match again {
            "copy" => drop(w.store.copy_world(&one.id, "Home", &two.id).unwrap()),
            _ => drop(w.store.add_map(&two.id, &zip).unwrap()),
        }
        w.play_often(&two, "Home", 10..17);
        let now = w.own_backups(&two, "Home");
        assert!(old.iter().all(|b| now.contains(b)), "{again}");
    }
}

#[tokio::test]
async fn a_world_stays_itself_with_a_backup_of_the_whole_pack() {
    let _turn = GAMES.lock().await;
    let w = World::new().await;
    let pack = w.pack().await;
    w.seeded(&pack, "Home", 1, 100);
    let whole = w.store.back_up(&pack.id).unwrap();
    w.play_often(&pack, "Home", 0..5);
    w.store.restore(&pack.id, &whole.id, true).unwrap();
    w.play_often(&pack, "Home", 10..15);
    let worlds = w.store.worlds(&pack.id).unwrap();
    let own = worlds[0].backups.iter().filter(|b| !b.of_pack);
    assert_eq!(own.count(), 5);
}
