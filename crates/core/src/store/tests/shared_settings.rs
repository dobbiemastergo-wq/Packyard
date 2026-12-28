use super::*;
use crate::SharingChoices;

const MINE: &str = "version:3955\nfov:0.5\nautoJump:false\nkey_key.jump:key.keyboard.j\n";
const THEIRS: &str = "version:3955\nfov:0.0\nautoJump:true\nlastServer:x\nkey_key.jump:key.keyboard.space\nkey_key.theirs:key.keyboard.t\n";
const CONFIG: &str = "config/map.toml";

fn choices(options: bool, mods: bool) -> SharingChoices {
    SharingChoices {
        options,
        mods,
        ..SharingChoices::default()
    }
}

#[tokio::test]
async fn shares_options_and_keeps_a_way_back() {
    let w = World::new().await;
    let (mine, theirs, fresh, out) = (
        w.pack().await,
        w.pack().await,
        w.pack().await,
        w.pack().await,
    );
    let options = |pack: &Pack| fs::read_to_string(w.file(pack, "options.txt")).ok();
    w.write(&mine, "options.txt", MINE);
    w.write(&theirs, "options.txt", THEIRS);
    w.write(&out, "options.txt", THEIRS);
    // Only a few lines, as a pack maker may ship it.
    let few = w.pack().await;
    w.write(&few, "options.txt", "version:3955\nfov:0.0\n");

    let mut wanted = choices(true, false);
    wanted.excluded.insert(out.id.clone());
    let report = w.store.choose_sharing(wanted, Some(&mine.id)).unwrap();
    assert_eq!((report.packs, report.skipped.len()), (4, 0));
    assert!(options(&few).unwrap().contains("autoJump:false\n"));
    assert_eq!(
        options(&theirs).unwrap(),
        "version:3955\nfov:0.5\nautoJump:false\nlastServer:x\nkey_key.jump:key.keyboard.j\nkey_key.theirs:key.keyboard.t\n"
    );
    assert!(options(&fresh).unwrap().contains("key.keyboard.j"));
    assert_eq!(options(&out).as_deref(), Some(THEIRS));

    // A change in any of them goes to the others.
    let changed = options(&theirs).unwrap().replace("fov:0.5", "fov:0.8");
    w.write(&theirs, "options.txt", changed);
    w.store.share_settings().unwrap();
    assert!(options(&mine).unwrap().contains("fov:0.8"));
    assert!(options(&fresh).unwrap().contains("fov:0.8"));

    assert!(w.store.pack_sharing(&theirs.id).unwrap().replaced);
    w.store.put_back_own_settings(&theirs.id).unwrap();
    let back = options(&theirs).unwrap();
    assert!(back.contains("autoJump:true\n") && back.contains("key_key.jump:key.keyboard.space\n"));
    assert!(back.contains("fov:0.0\n"));
    let after = w.store.pack_sharing(&theirs.id).unwrap();
    assert!(!after.included && !after.replaced);
    w.store.share_settings().unwrap();
    assert_eq!(options(&theirs).unwrap(), back);
}

#[tokio::test]
async fn shares_only_the_mod_settings_that_the_player_changed() {
    let w = World::new().await;
    let (mine, theirs) = (w.pack().await, w.pack().await);
    let config = |pack: &Pack| fs::read_to_string(w.file(pack, CONFIG)).unwrap();
    w.write(
        &mine,
        CONFIG,
        "# Zoom\nzoom = 1\nshown = true\nconfigVersion = 1\n",
    );
    w.write(
        &theirs,
        CONFIG,
        "zoom = 3\nshown = true\nonly = 5\nconfigVersion = 2\n",
    );
    w.store.choose_sharing(choices(false, true), None).unwrap();
    // The pack maker's settings stay when sharing starts.
    assert!(config(&theirs).contains("zoom = 3"));

    w.write(
        &mine,
        CONFIG,
        "# Zoom\nzoom = 2\nshown = true\nconfigVersion = 7\n",
    );
    w.store.share_settings().unwrap();
    assert_eq!(
        config(&theirs),
        "zoom = 2\nshown = true\nonly = 5\nconfigVersion = 2\n"
    );

    w.store.put_back_own_settings(&theirs.id).unwrap();
    assert!(config(&theirs).contains("zoom = 3"));
    assert!(config(&mine).contains("zoom = 2"));
}

#[tokio::test]
async fn asks_once_when_there_are_packs_to_share_between() {
    let w = World::new().await;
    let offer = || w.store.sharing_offer().unwrap();
    let first = w.pack().await;
    w.write(&first, "options.txt", MINE);
    assert!(offer().is_empty());

    // Many at once, of which one was played.
    let mut packs = Vec::new();
    for _ in 0..10 {
        let pack = w.pack().await;
        w.write(&pack, "options.txt", THEIRS);
        packs.push(pack);
    }
    let fresh = w.pack().await;
    w.write(&packs[4], "logs/latest.log", "played");
    assert_eq!(offer().len(), 11);
    assert_eq!(offer()[0], packs[4].id);
    assert!(!offer().contains(&fresh.id));

    w.store.decline_sharing().unwrap();
    assert!(offer().is_empty());
}
