//! Finding the mod that breaks a pack. Halving itself is tested in `halving`.

use super::{
    updates::{Shop, fabric, jar},
    *,
};
use crate::{
    Answer, Search, SearchStep, SearchedMod, level::tests::write as write_level,
    store::culprit::stopping::stop_after,
};

impl Shop {
    fn world(&self, pack: &Pack, name: &str, region: &str) {
        self.write(pack, &format!("saves/{name}/region/r.0.0.mca"), region);
        let level = self.w.file(pack, &format!("saves/{name}/level.dat"));
        write_level(&level, name);
    }

    fn region(&self, pack: &Pack, name: &str) -> Option<String> {
        self.read(pack, &format!("saves/{name}/region/r.0.0.mca"))
    }

    fn saves(&self, pack: &Pack) -> Vec<String> {
        backups::folders_in(&self.w.file(pack, "saves")).unwrap()
    }

    /// Answers until the search is done, as if this mod is to blame.
    fn find(&self, pack: &Pack, mut search: Search, bad: &str) -> Search {
        while !matches!(search.step, SearchStep::Found | SearchStep::NotAMod) {
            let is_on = self.mods(pack).iter().any(|m| m == bad);
            let answer = if is_on { Answer::Happens } else { Answer::Fine };
            search = self.w.store.answer_search(&pack.id, answer).unwrap();
        }
        search
    }
}

fn titles(mods: &[SearchedMod]) -> Vec<&str> {
    mods.iter().map(|m| m.title.as_str()).collect()
}

/// Six mods, of which `b` needs `a` on Modrinth and `d` needs `c` in its own file.
async fn shop() -> (Shop, Pack) {
    let mut s = Shop::new(Loader::Fabric).await;
    for (project, rules, deps) in [
        ("a", json!({}), json!([])),
        ("b", json!({}), json!([needs("a")])),
        ("c", json!({}), json!([])),
        (
            "d",
            json!({ "depends": { "c": "*", "minecraft": "*" } }),
            json!([]),
        ),
        ("e", json!({}), json!([])),
        ("f", json!({}), json!([])),
    ] {
        s.sell(project, 1, fabric(project, "1.0", rules), deps)
            .await;
    }
    let pack = s.pack_with(&["a", "b", "c", "d", "e", "f"]).await;
    s.world(&pack, "Home", "mine");
    s.world(&pack, "Farm", "cows");
    s.write(&pack, "config/a.toml", "own");
    s.write(&pack, "options.txt", "key_a:x");
    (s, pack)
}

#[tokio::test]
async fn finds_the_mod_and_puts_everything_back() {
    let (s, pack) = shop().await;
    let store = &s.w.store;
    let mods = s.mods(&pack);
    let search = store.start_search(&pack.id, Some("Home".into())).unwrap();
    assert_eq!((search.step, search.total), (SearchStep::Halve, 6));
    assert!(search.ready && !search.off.is_empty());
    assert_eq!(s.mods(&pack).len() + search.off.len(), 6);
    assert_eq!(s.saves(&pack), ["Home"], "the other world is out of reach");

    // What happens in the game while mods are off.
    s.world(&pack, "Home", "holes");
    s.world(&pack, "New", "test");
    s.write(&pack, "config/a.toml", "reset");
    s.write(&pack, "options.txt", "");
    assert!(s.mods(&pack).contains(&"c-1.jar".into()));
    let search = store.answer_search(&pack.id, Answer::Happens).unwrap();
    assert_eq!(s.saves(&pack), ["Home"]);
    assert_eq!(s.region(&pack, "Home").unwrap(), "mine", "a fresh copy");
    s.world(&pack, "Home", "holes");

    let search = s.find(&pack, search, "c-1.jar");
    assert_eq!(search.step, SearchStep::Found);
    assert_eq!(titles(&search.found), ["C"]);
    assert_eq!(titles(&search.dependents), ["D"]);
    assert!(search.sure);

    let after = store.end_search(&pack.id, false).unwrap();
    assert_eq!(after, pack);
    assert_eq!(s.mods(&pack), mods);
    assert_eq!(s.saves(&pack), ["Farm", "Home"]);
    assert_eq!(s.region(&pack, "Home").unwrap(), "mine");
    assert_eq!(s.read(&pack, "config/a.toml").unwrap(), "own");
    assert_eq!(s.read(&pack, "options.txt").unwrap(), "key_a:x");
    assert!(store.search(&pack.id).unwrap().is_none());
    assert_eq!(backups::folders_in(&s.folder(&pack)).unwrap(), ["files"]);
}

#[tokio::test]
async fn switches_the_found_mod_off() {
    let (s, pack) = shop().await;
    let store = &s.w.store;
    // Put in the folder by hand, and only its own file says what it needs.
    let own = fabric(
        "own",
        "1.0",
        json!({ "name": "Own", "depends": { "c": "*" } }),
    );
    fs::write(s.w.file(&pack, "mods/own.jar"), own).unwrap();
    let search = store.start_search(&pack.id, None).unwrap();
    assert_eq!(search.total, 7);
    assert!(s.saves(&pack).is_empty());

    let search = s.find(&pack, search, "c-1.jar");
    assert_eq!(titles(&search.found), ["C"]);
    let after = store.end_search(&pack.id, true).unwrap();
    let off: Vec<_> = after.files.iter().filter(|f| !f.is_on()).collect();
    assert_eq!(off.len(), 2, "C, and D which needs it");
    let mods = s.mods(&pack);
    let off: Vec<_> = mods.iter().filter(|m| m.ends_with(".disabled")).collect();
    assert_eq!(
        off,
        ["c-1.jar.disabled", "d-1.jar.disabled", "own.jar.disabled"]
    );
    assert_eq!(s.saves(&pack), ["Farm", "Home"]);
}

#[tokio::test]
async fn survives_being_closed_at_any_moment() {
    let (s, pack) = shop().await;
    let folder = s.folder(&pack);
    let started =
        s.w.store
            .start_search(&pack.id, Some("Home".into()))
            .unwrap();

    // Closed normally: it is still going on after opening the app again.
    let store = Store::open(s.w.dir.path().join("packs")).unwrap();
    let search = store.search(&pack.id).unwrap().unwrap();
    assert_eq!(titles(&search.off), titles(&started.off));

    // Cut short while the next try was prepared: one mod was moved, no world yet.
    let state = folder.join("search/search.json");
    let change = |from: &str, to: &str| {
        let text = fs::read_to_string(&state).unwrap();
        assert!(text.contains(from), "{text}");
        fs::write(&state, text.replace(from, to)).unwrap();
    };
    change("\"ready\":true", "\"ready\":false");
    let one = s.mods(&pack).remove(0);
    fs::rename(
        s.w.file(&pack, &format!("mods/{one}")),
        folder.join("search/mods").join(&one),
    )
    .unwrap();
    fs::remove_dir_all(s.w.file(&pack, "saves")).unwrap();
    assert!(!store.search(&pack.id).unwrap().unwrap().ready);
    let search = store.resume_search(&pack.id).unwrap();
    assert!(search.ready && s.mods(&pack).contains(&one));
    assert_eq!(s.region(&pack, "Home").unwrap(), "mine");

    // Cut short while everything was put back: the worlds are already there.
    change("\"ending\":false", "\"ending\":true");
    fs::remove_dir_all(s.w.file(&pack, "saves")).unwrap();
    fs::rename(folder.join("search/saves"), s.w.file(&pack, "saves")).unwrap();
    assert!(store.search(&pack.id).unwrap().unwrap().ending);
    assert!(store.answer_search(&pack.id, Answer::Fine).is_err());
    assert_eq!(s.saves(&pack), ["Farm", "Home"]);
    store.end_search(&pack.id, false).unwrap();
    assert_eq!(s.saves(&pack), ["Farm", "Home"]);
    assert_eq!(s.mods(&pack).len(), 6);
    assert_eq!(s.read(&pack, "config/a.toml").unwrap(), "own");
}

#[tokio::test]
async fn answers_can_be_taken_back() {
    let (s, pack) = shop().await;
    let store = &s.w.store;
    let first = store.start_search(&pack.id, None).unwrap();
    assert!(store.undo_answer(&pack.id).is_err());
    let second = store.answer_search(&pack.id, Answer::Happens).unwrap();
    assert_ne!(titles(&first.off), titles(&second.off));
    let back = store.undo_answer(&pack.id).unwrap();
    assert_eq!((back.played, titles(&back.off)), (0, titles(&first.off)));
    assert_eq!(s.mods(&pack).len() + back.off.len(), 6);
}

#[tokio::test]
async fn starts_with_the_mod_a_crash_points_at() {
    let (s, pack) = shop().await;
    let report = "Description: Oops\n\nx, provided by 'c'\n";
    s.write(&pack, "crash-reports/crash-1.txt", report);
    let search = s.w.store.start_search(&pack.id, None).unwrap();
    assert_eq!(titles(&search.off), ["C", "D"]);
}

#[tokio::test]
async fn nothing_else_changes_the_pack_during_a_search() {
    let (s, pack) = shop().await;
    let store = &s.w.store;
    let id = &pack.id;
    store.start_search(id, None).unwrap();
    let path = pack.files[0].path.clone();
    for error in [
        store.start_search(id, None).unwrap_err(),
        store.switch(id, &[path], false).unwrap_err(),
        store.back_up(id).unwrap_err(),
        store.back_up_world(id, "Home").unwrap_err(),
        store.delete(id).unwrap_err(),
        store.share(&s.w.api, id).await.unwrap_err(),
        store
            .export(&s.w.api, id, &s.w.dir.path().join("x.mrpack"))
            .unwrap_err(),
    ] {
        assert!(
            error.to_string().contains("finding the broken mod"),
            "{error}"
        );
    }
}

#[tokio::test]
async fn needs_mods_and_a_world_that_exists() {
    let (s, pack) = shop().await;
    let gone = s.w.store.start_search(&pack.id, Some("../Home".into()));
    assert!(gone.is_err());
    let empty = s.w.pack().await;
    fs::create_dir_all(s.w.file(&empty, "mods")).unwrap();
    fs::write(s.w.file(&empty, "mods/x.jar.disabled"), jar(&[])).unwrap();
    assert!(s.w.store.start_search(&empty.id, None).is_err());
    assert!(s.w.store.search(&empty.id).unwrap().is_none());
}

const WORLDS: [(&str, &str); 2] = [("Farm", "cows"), ("Home", "mine")];

impl Shop {
    /// Everything of the player that a search touches, wherever it is now.
    fn assert_untouched(&self, pack: &Pack, mods: &[String], when: &str) {
        assert_eq!(self.mods(pack), mods, "{when}");
        assert_eq!(self.saves(pack), ["Farm", "Home"], "{when}");
        for (world, region) in WORLDS {
            assert_eq!(self.region(pack, world).unwrap(), region, "{when}");
            let level = self.w.file(pack, &format!("saves/{world}/level.dat"));
            assert!(level.is_file(), "{when}");
        }
        assert_eq!(self.read(pack, "config/a.toml").unwrap(), "own", "{when}");
        assert_eq!(self.read(pack, "options.txt").unwrap(), "key_a:x", "{when}");
        let folders = backups::folders_in(&self.folder(pack)).unwrap();
        let known = ["files", ".tmp-search"];
        assert!(
            folders.iter().all(|f| known.contains(&f.as_str())),
            "{when}"
        );
    }

    /// The real worlds must never be in the game while mods are away.
    fn assert_worlds_are_safe(&self, pack: &Pack, when: &str) {
        let away = self.folder(pack).join("search");
        let mods_away = fs::read_dir(away.join("mods")).is_ok_and(|mut all| all.next().is_some());
        let place = match mods_away {
            true => away.join("saves"),
            // Without mods away they are in one of the two places.
            false if away.join("saves").exists() => away.join("saves"),
            false => self.w.file(pack, "saves"),
        };
        for (world, region) in WORLDS {
            let file = place.join(world).join("region/r.0.0.mca");
            assert_eq!(fs::read_to_string(file).unwrap(), region, "{when}");
        }
    }
}

/// Everything that can be done in a search, from the state it is done in.
type Doing = fn(&Store, &str) -> Result<()>;

/// Does something again and again, each time stopped one step later, opens the app
/// again and lets `finish` go on from there. Returns how many steps there were.
fn stop_at_every_step(
    s: &Shop,
    pack: &Pack,
    before: &Path,
    doing: Doing,
    finish: impl Fn(&Store, &str),
) -> usize {
    let folder = s.folder(pack);
    for steps in 0..200 {
        fs::remove_dir_all(&folder).unwrap();
        backups::copy(before, &folder).unwrap();
        stop_after(Some(steps));
        let result = doing(&s.w.store, &pack.id);
        stop_after(None);
        let when = format!("stopped after {steps} steps");
        s.assert_worlds_are_safe(pack, &when);
        // Opening the app cleans up what it left behind.
        let store = Store::open(s.w.dir.path().join("packs")).unwrap();
        finish(&store, &when);
        if result.is_ok() {
            return steps;
        }
    }
    panic!("it never ends");
}

#[tokio::test]
async fn everything_comes_back_wherever_the_app_is_stopped() {
    let (s, pack) = shop().await;
    let id = pack.id.as_str();
    let store = &s.w.store;
    let mods = s.mods(&pack);
    let keep = |name: &str| {
        let to = s.w.dir.path().join(name);
        backups::copy(&s.folder(&pack), &to).unwrap();
        to
    };
    // The state before each of these, with what the player did in the game.
    let fresh = keep("fresh");
    store.start_search(id, Some("Home".into())).unwrap();
    s.world(&pack, "Home", "holes");
    s.world(&pack, "New", "test");
    s.write(&pack, "config/a.toml", "reset");
    s.write(&pack, "options.txt", "");
    let trying = keep("trying");
    let search = store.answer_search(id, Answer::Happens).unwrap();
    s.world(&pack, "Home", "holes");
    let trying_again = keep("trying-again");
    let done = s.find(&pack, search, "c-1.jar");
    assert_eq!(done.step, SearchStep::Found);
    s.world(&pack, "Home", "holes");
    let found = keep("found");

    let stop = |store: &Store, when: &str| {
        if store.search(id).unwrap().is_some() {
            store.end_search(id, false).unwrap();
        }
        assert_eq!(store.get(id).unwrap(), pack, "{when}");
        s.assert_untouched(&pack, &mods, when);
    };
    let go_on = |store: &Store, when: &str| {
        let Some(search) = store.search(id).unwrap() else {
            // It was stopped before the search began.
            return s.assert_untouched(&pack, &mods, when);
        };
        if !search.ending {
            let was_ready = search.ready;
            let search = store.resume_search(id).unwrap();
            assert!(search.ready, "{when}");
            // Otherwise the last try is still going on, with its worlds.
            if !was_ready {
                assert_eq!(s.mods(&pack).len() + search.off.len(), 6, "{when}");
                assert_eq!(s.saves(&pack), ["Home"], "{when}");
                assert_eq!(s.region(&pack, "Home").unwrap(), "mine", "{when}");
            }
            assert_eq!(s.find(&pack, search, "c-1.jar").step, SearchStep::Found);
        }
        stop(store, when);
    };
    let start: Doing = |s, id| s.start_search(id, Some("Home".into())).map(drop);
    let answer: Doing = |s, id| s.answer_search(id, Answer::Happens).map(drop);
    let undo: Doing = |s, id| s.undo_answer(id).map(drop);
    let end: Doing = |s, id| s.end_search(id, false).map(drop);
    for (before, doing) in [
        (&fresh, start),
        (&trying, answer),
        (&trying_again, undo),
        (&trying, end),
        (&found, end),
    ] {
        let steps = stop_at_every_step(&s, &pack, before, doing, stop);
        assert!(steps > 5, "only {steps} steps");
        stop_at_every_step(&s, &pack, before, doing, go_on);
    }

    // Switching the mod off at the end is finished too, whatever is asked then.
    let switch_off: Doing = |s, id| s.end_search(id, true).map(drop);
    let steps = stop_at_every_step(&s, &pack, &found, switch_off, |store, when| {
        let mut off = Vec::new();
        if let Some(search) = store.search(id).unwrap() {
            let chosen = search.ending;
            assert_eq!(search.switch_off, chosen, "{when}");
            store.end_search(id, false).unwrap();
            if !chosen {
                return s.assert_untouched(&pack, &mods, when);
            }
        }
        let expected: Vec<String> = mods
            .iter()
            .map(|m| match m.as_str() {
                "c-1.jar" | "d-1.jar" => format!("{m}.disabled"),
                _ => m.clone(),
            })
            .collect();
        s.assert_untouched(&pack, &expected, when);
        for file in store.get(id).unwrap().files {
            assert!(s.w.file(&pack, &file.path).is_file(), "{when}");
            off.extend((!file.is_on()).then_some(file.title));
        }
        assert_eq!(off, ["C", "D"], "{when}");
    });
    assert!(steps > 5);
}

#[cfg(unix)]
#[tokio::test]
async fn nothing_moves_while_the_game_is_open() {
    let _turn = GAMES.lock().await;
    let (s, pack) = shop().await;
    let id = pack.id.as_str();
    let store = &s.w.store;
    let mods = s.mods(&pack);
    store.start_search(id, Some("Home".into())).unwrap();
    let on = s.mods(&pack);

    // Started from the official launcher, so the app has no part in it.
    let mut game = std::process::Command::new("sh")
        .args(["-c", "read wait; true", "sh", "--gameDir"])
        .arg(s.w.file(&pack, "").to_str().unwrap().trim_end_matches('/'))
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    while !crate::playing().iter().any(|p| p == id) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    for error in [
        store.answer_search(id, Answer::Fine).unwrap_err(),
        store.undo_answer(id).unwrap_err(),
        store.resume_search(id).unwrap_err(),
        store.end_search(id, true).unwrap_err(),
        store.delete(id).unwrap_err(),
    ] {
        assert!(error.to_string().contains("Close Minecraft"), "{error}");
    }
    assert_eq!(s.mods(&pack), on);
    assert_eq!(s.saves(&pack), ["Home"]);
    s.world(&pack, "Home", "holes");
    game.kill().unwrap();
    game.wait().unwrap();

    let search = store.search(id).unwrap().unwrap();
    assert!(!search.ending && search.played == 0);
    store.end_search(id, false).unwrap();
    s.assert_untouched(&pack, &mods, "after the game");
}

#[tokio::test]
async fn deleting_and_updating_wait_until_the_search_is_over() {
    let (mut s, pack) = shop().await;
    let id = pack.id.as_str();
    s.sell("a", 2, fabric("a", "2.0", json!({})), json!([]))
        .await;
    s.open().await;
    let report = s.check(&pack).await;
    let keys: Vec<String> = report.updates.iter().map(|u| u.key.clone()).collect();
    assert_eq!(keys.len(), 1);
    let store = &s.w.store;
    let mods = s.mods(&pack);

    // The update was checked before the search, and is applied during it.
    store.start_search(id, Some("Home".into())).unwrap();
    let on = s.mods(&pack);
    for error in [
        store.apply_updates(id, &keys).unwrap_err(),
        store.remove_file(id, "mods/a-1.jar").unwrap_err(),
        store.delete(id).unwrap_err(),
    ] {
        assert!(
            error.to_string().contains("finding the broken mod"),
            "{error}"
        );
    }
    assert_eq!(s.mods(&pack), on);
    store.end_search(id, false).unwrap();
    s.assert_untouched(&pack, &mods, "after a refused update");

    store.apply_updates(id, &keys).unwrap();
    assert!(s.mods(&pack).contains(&"a-2.jar".into()));
    assert_eq!(s.region(&pack, "Home").unwrap(), "mine");
    store.delete(id).unwrap();
    assert!(store.get(id).is_err());
}

#[tokio::test]
async fn the_rest_of_the_app_leaves_a_searched_pack_alone() {
    let (s, pack) = shop().await;
    s.w.titles(&["tried"]).await;
    s.w.publish("tried", json!([])).await;
    let (store, id) = (&s.w.store, pack.id.as_str());
    store.back_up_world(id, "Home").unwrap();
    store.try_mod(&s.w.api, id, "tried", &quiet).await.unwrap();
    let before = store.storage().unwrap().remove(0);
    assert_eq!(store.trials().unwrap().len(), 1);

    // Not while an update or another long change is busy, and the other way around.
    let held = store.claim(id).unwrap();
    assert!(store.start_search(id, None).is_err());
    held.start_search(id, None).unwrap();
    assert!(store.answer_search(id, Answer::Fine).is_err());
    drop(held);

    assert!(store.trials().unwrap().is_empty());
    let during = store.storage().unwrap().remove(0);
    assert_eq!(during.worlds, before.worlds);
    assert_eq!(during.backups, before.backups);
    let file = s.w.file(&pack, "options.txt");
    let refused = [
        store.copy_pack(id, "Copy", false, &quiet).await.err(),
        store.add_files(&s.w.api, id, &[file]).await.err(),
        store.remove_file(id, "mods/tried.jar").err(),
        store.delete(id).err(),
    ];
    for error in refused {
        assert!(error.unwrap().to_string().contains("broken mod"));
    }

    store.end_search(id, false).unwrap();
    assert_eq!(store.trials().unwrap().len(), 1);
}
