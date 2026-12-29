//! Sharing through the things that happen to packs over time.

use super::*;
use crate::{PackFile, SharingChoices};

const CONFIG: &str = "config/map.toml";

fn choices(options: bool, mods: bool, out: &[&Pack]) -> SharingChoices {
    SharingChoices {
        options,
        mods,
        excluded: out.iter().map(|p| p.id.clone()).collect(),
    }
}

fn options(version: u32, fov: &str) -> String {
    format!("version:{version}\nfov:{fov}\nautoJump:false\nkey_key.jump:key.keyboard.j\n")
}

impl World {
    fn read(&self, pack: &Pack, path: &str) -> String {
        fs::read_to_string(self.file(pack, path)).unwrap()
    }

    /// What the game does when the player changes something and closes it.
    fn change_file(&self, pack: &Pack, path: &str, from: &str, to: &str) {
        let text = self.read(pack, path);
        assert!(text.contains(from), "{from} isn't in {text}");
        self.write(pack, path, text.replace(from, to));
        self.write(pack, "logs/latest.log", "played");
    }

    /// Changes what a pack says about itself, like an update does.
    fn change(&self, pack: &Pack, change: impl FnOnce(&mut Pack)) {
        let folder = self.dir.path().join("packs").join(&pack.id);
        let mut now = read_pack(&folder).unwrap();
        change(&mut now);
        write_pack(&folder, &now).unwrap();
    }
}

fn mod_file(sha1: &str) -> PackFile {
    serde_json::from_value(serde_json::json!({
        "path": format!("mods/{sha1}.jar"), "title": sha1, "version_number": null,
        "project_id": null, "version_id": null, "icon_url": null, "url": "",
        "sha1": sha1, "sha512": "", "size": 1, "automatic": false,
    }))
    .unwrap()
}

/// The game writes its own version number, which Packyard can only guess.
#[tokio::test]
async fn the_first_game_of_a_new_pack_counts() {
    let w = World::new().await;
    let mine = w.pack().await;
    w.write(&mine, "options.txt", options(3955, "0.5"));
    w.store
        .choose_sharing(choices(true, false, &[]), Some(&mine.id))
        .unwrap();
    let new = w.pack().await;
    w.store.share_settings().unwrap();
    // The game starts, rewrites the file as its own, and the player changes the view.
    w.change_file(&new, "options.txt", "fov:0.5", "fov:0.9");
    let text = w.read(&new, "options.txt");
    let after: String = text.lines().skip(1).map(|l| format!("{l}\n")).collect();
    w.write(&new, "options.txt", format!("version:3956\n{after}"));
    w.store.share_settings().unwrap();
    assert!(w.read(&new, "options.txt").contains("fov:0.9"));
    assert!(w.read(&mine, "options.txt").contains("fov:0.9"));
}

#[tokio::test]
async fn changing_minecraft_keeps_what_the_player_does_next() {
    let w = World::new().await;
    let (mine, other) = (w.pack().await, w.pack().await);
    w.write(&mine, "options.txt", options(3955, "0.5"));
    w.store
        .choose_sharing(choices(true, false, &[]), Some(&mine.id))
        .unwrap();
    w.write(&other, "options.txt", options(3955, "0.5"));
    w.change(&other, |p| p.minecraft = "1.21.4".into());
    w.store.share_settings().unwrap();
    w.change_file(&other, "options.txt", "version:3955", "version:4189");
    w.change_file(&other, "options.txt", "fov:0.5", "fov:0.7");
    w.store.share_settings().unwrap();
    assert!(w.read(&mine, "options.txt").contains("fov:0.7"));
    assert!(w.read(&other, "options.txt").contains("fov:0.7"));
}

/// Many modpacks ship a few lines without saying which game wrote them.
#[tokio::test]
async fn a_pack_makers_short_options_get_the_players_too() {
    let w = World::new().await;
    let (mine, theirs) = (w.pack().await, w.pack().await);
    w.write(&mine, "options.txt", options(3955, "0.5"));
    w.write(&theirs, "options.txt", "fov:0.0\nguiScale:3\n");
    w.store
        .choose_sharing(choices(true, false, &[]), Some(&mine.id))
        .unwrap();
    let text = w.read(&theirs, "options.txt");
    assert!(text.starts_with("version:"), "{text}");
    for line in ["fov:0.5\n", "key_key.jump:key.keyboard.j\n", "guiScale:3\n"] {
        assert!(text.contains(line), "{text}");
    }
    w.store.put_back_own_settings(&theirs.id).unwrap();
    let back = w.read(&theirs, "options.txt");
    assert!(
        back.contains("fov:0.0\n") && !back.contains("key.keyboard.j"),
        "{back}"
    );
}

#[tokio::test]
async fn a_modpack_update_does_not_hand_out_its_makers_settings() {
    let w = World::new().await;
    let (mine, other) = (w.pack().await, w.pack().await);
    for pack in [&mine, &other] {
        w.write(pack, CONFIG, "zoom = 1\n");
    }
    w.store
        .choose_sharing(choices(false, true, &[]), None)
        .unwrap();
    // Only the modpack's version and its settings change.
    w.change(&other, |p| p.version = "2.0".into());
    w.write(&other, CONFIG, "zoom = 8\n");
    w.store.share_settings().unwrap();
    assert_eq!(w.read(&mine, CONFIG), "zoom = 1\n");
}

#[tokio::test]
async fn adding_a_mod_does_not_lose_what_the_player_changes() {
    let w = World::new().await;
    let (mine, other) = (w.pack().await, w.pack().await);
    for pack in [&mine, &other] {
        w.write(pack, CONFIG, "zoom = 1\n");
    }
    w.store
        .choose_sharing(choices(false, true, &[]), None)
        .unwrap();
    w.change_file(&mine, CONFIG, "zoom = 1", "zoom = 2");
    w.store.share_settings().unwrap();
    w.change(&mine, |p| p.files.push(mod_file("aaaa")));
    w.store.share_settings().unwrap();
    w.change_file(&mine, CONFIG, "zoom = 2", "zoom = 5");
    w.store.share_settings().unwrap();
    assert_eq!(w.read(&mine, CONFIG), "zoom = 5\n");
    assert_eq!(w.read(&other, CONFIG), "zoom = 5\n");
}

/// A new version of a mod may rewrite its settings, so those aren't the player's.
#[tokio::test]
async fn what_an_updated_mod_rewrites_stays_in_its_pack() {
    let w = World::new().await;
    let (mine, other) = (w.pack().await, w.pack().await);
    w.change(&mine, |p| p.files.push(mod_file("aaaa")));
    for pack in [&mine, &other] {
        w.write(pack, CONFIG, "zoom = 1\n");
    }
    w.store
        .choose_sharing(choices(false, true, &[]), None)
        .unwrap();
    w.change(&mine, |p| p.files = vec![mod_file("bbbb")]);
    w.store.share_settings().unwrap();
    w.change_file(&mine, CONFIG, "zoom = 1", "zoom = 4");
    w.store.share_settings().unwrap();
    assert_eq!(w.read(&other, CONFIG), "zoom = 1\n");
    // From then on it counts again. A game takes longer than a second.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    w.write(&mine, "logs/latest.log", "played again");
    w.store.share_settings().unwrap();
    w.change_file(&mine, CONFIG, "zoom = ", "zoom = 6 #");
    w.store.share_settings().unwrap();
    assert!(w.read(&other, CONFIG).starts_with("zoom = 6"));
}

#[tokio::test]
async fn going_back_to_a_backup_does_not_change_the_other_packs() {
    let w = World::new().await;
    let (mine, other) = (w.pack().await, w.pack().await);
    for pack in [&mine, &other] {
        w.write(pack, CONFIG, "zoom = 1\n");
    }
    w.store
        .choose_sharing(choices(false, true, &[]), None)
        .unwrap();
    let backup = w.store.back_up(&mine.id).unwrap();
    w.change_file(&mine, CONFIG, "zoom = 1", "zoom = 3");
    w.store.share_settings().unwrap();
    w.store.restore(&mine.id, &backup.id, false).unwrap();
    w.store.share_settings().unwrap();
    assert_eq!(w.read(&other, CONFIG), "zoom = 3\n");
    assert_eq!(w.read(&mine, CONFIG), "zoom = 3\n");
}

#[tokio::test]
async fn what_a_pack_chose_while_left_out_is_its_own() {
    let w = World::new().await;
    let (mine, other) = (w.pack().await, w.pack().await);
    w.write(&mine, "options.txt", options(3955, "0.5"));
    w.write(&other, "options.txt", options(3955, "0.0"));
    let all = choices(true, false, &[]);
    w.store.choose_sharing(all.clone(), Some(&mine.id)).unwrap();
    w.store
        .choose_sharing(choices(true, false, &[&other]), None)
        .unwrap();
    w.change_file(&other, "options.txt", "fov:0.5", "fov:0.3");
    w.store.share_settings().unwrap();
    assert!(w.read(&mine, "options.txt").contains("fov:0.5"));
    w.store.choose_sharing(all, None).unwrap();
    assert!(w.read(&other, "options.txt").contains("fov:0.5"));
    w.store.put_back_own_settings(&other.id).unwrap();
    assert!(w.read(&other, "options.txt").contains("fov:0.3"));
}

#[tokio::test]
async fn turning_it_off_and_on_keeps_the_first_way_back() {
    let w = World::new().await;
    let (mine, other) = (w.pack().await, w.pack().await);
    w.write(&mine, "options.txt", options(3955, "0.5"));
    w.write(&other, "options.txt", options(3955, "0.0"));
    for _ in 0..3 {
        w.store
            .choose_sharing(choices(true, false, &[]), Some(&mine.id))
            .unwrap();
        w.store
            .choose_sharing(choices(false, false, &[]), None)
            .unwrap();
    }
    w.change_file(&mine, "options.txt", "fov:0.5", "fov:0.6");
    w.store.share_settings().unwrap();
    assert!(w.read(&other, "options.txt").contains("fov:0.5"));
    w.store.put_back_own_settings(&other.id).unwrap();
    assert!(w.read(&other, "options.txt").contains("fov:0.0"));
}

/// A game that is ended while it writes leaves half a line at the end.
#[tokio::test]
async fn half_a_line_is_not_handed_out() {
    let w = World::new().await;
    let (mine, other) = (w.pack().await, w.pack().await);
    w.write(
        &mine,
        "options.txt",
        "version:3955\nautoJump:false\nfov:0.5\n",
    );
    w.store
        .choose_sharing(choices(true, false, &[]), Some(&mine.id))
        .unwrap();
    w.write(&mine, "options.txt", "version:3955\nautoJump:false\nfov:0");
    w.store.share_settings().unwrap();
    assert!(w.read(&other, "options.txt").contains("fov:0.5"));
    // Emptied altogether, it gets its settings back right away.
    for text in ["", "\0\0\0\0\0\0", "version:39", "version:3955\n"] {
        w.write(&mine, "options.txt", text);
        w.store.share_settings().unwrap();
        for pack in [&mine, &other] {
            assert!(
                w.read(pack, "options.txt").contains("fov:0.5\n"),
                "{text:?}"
            );
        }
    }
}

#[tokio::test]
async fn a_copy_of_a_left_out_pack_is_left_out() {
    let w = World::new().await;
    let (mine, other) = (w.pack().await, w.pack().await);
    w.write(&mine, "options.txt", options(3955, "0.5"));
    w.write(&other, "options.txt", options(3955, "0.0"));
    w.store
        .choose_sharing(choices(true, false, &[&other]), Some(&mine.id))
        .unwrap();
    let copy = w
        .store
        .copy_pack(&other.id, "Copy", false, &quiet)
        .await
        .unwrap();
    w.store.share_settings().unwrap();
    assert!(!w.store.pack_sharing(&copy.id).unwrap().included);
    assert!(w.read(&copy, "options.txt").contains("fov:0.0"));
}

#[tokio::test]
async fn many_packs_of_many_versions_end_up_alike() {
    let w = World::new().await;
    let versions = ["1.8.9", "1.12.2", "1.16.5", "1.20.1", "1.21.1", "26.1"];
    let written = [
        None,
        Some(1343),
        Some(2586),
        Some(3465),
        Some(3955),
        Some(4786),
    ];
    let mut packs = Vec::new();
    for round in 0..5 {
        for (minecraft, version) in versions.iter().zip(written) {
            let pack = w.pack().await;
            w.change(&pack, |p| p.minecraft = (*minecraft).into());
            // Some were played, some are new.
            if round < 3 {
                let jump = if version.is_none_or(|v| v < 1519) {
                    "57"
                } else {
                    "key.keyboard.space"
                };
                let first = version.map_or(String::new(), |v| format!("version:{v}\n"));
                w.write(
                    &pack,
                    "options.txt",
                    format!("{first}fov:0.0\nkey_key.jump:{jump}\n"),
                );
            }
            packs.push(pack);
        }
    }
    // 1.21.1 of the first round gives the options.
    w.write(&packs[4], "options.txt", options(3955, "0.5"));
    let report = w
        .store
        .choose_sharing(choices(true, false, &[]), Some(&packs[4].id))
        .unwrap();
    assert_eq!((report.packs, report.skipped.len()), (30, 0));
    for pack in &packs {
        let text = w.read(pack, "options.txt");
        assert!(text.contains("fov:0.5\n"), "{} {text}", pack.minecraft);
    }
    // A change in each goes to all others, one after another.
    for (n, i) in [1, 7, 16, 29, 4].into_iter().enumerate() {
        let now = format!("fov:0.{}", n + 1);
        let old = w.read(&packs[i], "options.txt");
        let old = old.lines().find(|l| l.starts_with("fov:")).unwrap();
        w.change_file(&packs[i], "options.txt", old, &now);
        w.store.share_settings().unwrap();
        for pack in &packs {
            let text = w.read(pack, "options.txt");
            assert!(
                text.contains(&format!("{now}\n")),
                "{n} {} {text}",
                pack.minecraft
            );
        }
    }
}

/// Two games at once, seen the way Packyard sees real ones.
#[cfg(unix)]
#[tokio::test]
async fn a_running_pack_is_left_alone_and_caught_up_later() {
    let _turn = GAMES.lock().await;
    let w = World::new().await;
    let (mine, open) = (w.pack().await, w.pack().await);
    w.write(&mine, "options.txt", options(3955, "0.5"));
    w.store
        .choose_sharing(choices(true, false, &[]), Some(&mine.id))
        .unwrap();
    // A program that says it is a game in this folder.
    let mut game = std::process::Command::new("sh")
        .args(["-c", "read wait; true", "sh", "--gameDir"])
        .arg(
            w.file(&open, "")
                .to_str()
                .unwrap()
                .trim_end_matches(['/', '\\']),
        )
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    while !crate::playing().contains(&open.id) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    w.change_file(&mine, "options.txt", "fov:0.5", "fov:0.8");
    let report = w.store.share_settings().unwrap();
    let during = w.read(&open, "options.txt");
    let refused = w.store.put_back_own_settings(&open.id).is_err();
    drop(game.stdin.take());
    game.wait().unwrap();
    assert_eq!(report.skipped, [open.name.clone()]);
    assert!(during.contains("fov:0.5"), "{during}");
    assert!(refused);
    // Its game saves what it had all along, and one thing the player changed.
    w.change_file(&open, "options.txt", "autoJump:false", "autoJump:true");
    w.store.share_settings().unwrap();
    for pack in [&mine, &open] {
        let text = w.read(pack, "options.txt");
        assert!(
            text.contains("fov:0.8") && text.contains("autoJump:true"),
            "{text}"
        );
    }
}

/// Packs made by an earlier Packyard have no notes about sharing at all.
#[tokio::test]
async fn packs_from_an_earlier_packyard_are_not_touched_until_asked() {
    let w = World::new().await;
    let (mine, other) = (w.pack().await, w.pack().await);
    for (pack, fov) in [(&mine, "0.5"), (&other, "0.0")] {
        w.write(pack, "options.txt", options(3955, fov));
        w.write(pack, CONFIG, format!("zoom = {fov}\n"));
    }
    let before = w.read(&other, "options.txt");
    let report = w.store.share_settings().unwrap();
    assert_eq!(report.packs, 0);
    assert_eq!(w.read(&other, "options.txt"), before);
    assert_eq!(w.store.sharing_offer().unwrap().len(), 2);
    let shared = w.dir.path().join("shared-settings.json");
    assert!(!shared.exists());
    assert!(!w.store.pack_sharing(&other.id).unwrap().replaced);
}

/// Putting back what a new pack had of its own mustn't throw its settings away.
#[tokio::test]
async fn a_new_pack_has_nothing_of_its_own_to_put_back() {
    let w = World::new().await;
    let mine = w.pack().await;
    w.write(&mine, "options.txt", options(3955, "0.5"));
    w.store
        .choose_sharing(choices(true, false, &[]), Some(&mine.id))
        .unwrap();
    let new = w.pack().await;
    w.store.share_settings().unwrap();
    assert!(!w.store.pack_sharing(&new.id).unwrap().replaced);
    let before = w.read(&new, "options.txt");
    w.store.put_back_own_settings(&new.id).unwrap();
    assert_eq!(w.read(&new, "options.txt"), before);
}
