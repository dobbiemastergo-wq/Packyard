//! Going back to the mods and settings of the last game that didn't crash.

use std::time::{Duration, SystemTime};

use super::{
    updates::{Shop, fabric},
    *,
};

const LOG: &str = "logs/latest.log";
const FINE: &str = "Sound engine started\nStopping!";
const CRASH: &str = "Could not execute entrypoint stage 'client'";
const CONFIG: &str = "config/a.toml";
const WORLD: &str = "saves/Home/level.dat";

/// Ends a game with this log, this many seconds from now.
fn play(s: &Shop, pack: &Pack, log: &str, seconds: u64) {
    s.write(pack, LOG, log);
    let file = fs::File::options()
        .write(true)
        .open(s.w.file(pack, LOG))
        .unwrap();
    let time = SystemTime::now() + Duration::from_secs(seconds);
    file.set_modified(time).unwrap();
}

async fn shop() -> (Shop, Pack) {
    let mut s = Shop::new(Loader::Fabric).await;
    for project in ["a", "b"] {
        let body = fabric(project, "1.0", json!({}));
        s.sell(project, 1, body, json!([])).await;
    }
    let pack = s.pack_with(&["a", "b"]).await;
    s.write(&pack, CONFIG, "good");
    (s, pack)
}

#[tokio::test]
async fn goes_back_to_the_last_game_that_went_fine() {
    let (s, pack) = shop().await;
    let store = &s.w.store;
    play(&s, &pack, CRASH, 2);
    store.note_working(&pack.id).unwrap();
    assert_eq!(store.last_working(&pack.id).unwrap(), None);

    play(&s, &pack, FINE, 4);
    store.note_working(&pack.id).unwrap();
    // Nothing is different yet.
    assert_eq!(store.last_working(&pack.id).unwrap(), None);

    s.write(&pack, CONFIG, "bad");
    s.write(&pack, WORLD, "new");
    store.remove_file(&pack.id, "mods/a-1.jar").unwrap();
    play(&s, &pack, CRASH, 6);
    store.note_working(&pack.id).unwrap();
    let working = store.last_working(&pack.id).unwrap().unwrap();
    assert_eq!(working.minecraft, "1.21.1");

    let after = store.restore_working(&pack.id).unwrap();
    assert_eq!(after.files.len(), 2);
    assert!(s.w.file(&pack, "mods/a-1.jar").is_file());
    assert_eq!(s.read(&pack, CONFIG).as_deref(), Some("good"));
    assert_eq!(s.read(&pack, WORLD).as_deref(), Some("new"), "worlds stay");
    assert_eq!(store.last_working(&pack.id).unwrap(), None);
    // And it can be undone.
    let backup = store.backups(&pack.id).unwrap().remove(0);
    let undone = store.restore(&pack.id, &backup.id, false).unwrap();
    assert_eq!(undone.files.len(), 1);
    assert_eq!(s.read(&pack, CONFIG).as_deref(), Some("bad"));
}

#[tokio::test]
async fn looks_before_it_changes_anything() {
    let (s, pack) = shop().await;
    let store = &s.w.store;
    play(&s, &pack, FINE, 2);
    // Played while Packyard was closed, and then changed right away.
    store.remove_file(&pack.id, "mods/a-1.jar").unwrap();
    assert!(store.last_working(&pack.id).unwrap().is_some());
    assert_eq!(store.restore_working(&pack.id).unwrap().files.len(), 2);
}

#[tokio::test]
async fn keeps_nothing_that_was_not_played() {
    let (s, pack) = shop().await;
    let store = &s.w.store;
    play(&s, &pack, FINE, 2);
    // Changed by hand after the game.
    std::thread::sleep(Duration::from_millis(2100));
    s.write(&pack, "mods/c.jar", "new");
    store.note_working(&pack.id).unwrap();
    s.write(&pack, CONFIG, "bad");
    assert_eq!(store.last_working(&pack.id).unwrap(), None);

    // Java stopped without a word in the log.
    play(&s, &pack, FINE, 20);
    s.write(&pack, "hs_err_pid1.log", "#");
    store.note_working(&pack.id).unwrap();
    s.write(&pack, CONFIG, "worse");
    assert_eq!(store.last_working(&pack.id).unwrap(), None);
}
