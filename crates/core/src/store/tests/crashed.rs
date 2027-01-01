//! Explaining the last crash, whatever happened before it.

use std::time::{Duration, SystemTime};

use super::{
    updates::{Shop, fabric},
    *,
};
use crate::{Answer, Cause, Crash, CrashMod, PackSettings, SearchStep};

const LOG: &str = "logs/latest.log";
const REFUSED: &str = "[main/ERROR]: Incompatible mods found!\n\
    net.fabricmc.loader.impl.FormattedException: Some of your mods are incompatible\n\
    \t - Install c, any version.\n";

impl Shop {
    /// Ends a game with this log, a little after everything that was done before.
    fn crash(&self, pack: &Pack, log: &str) {
        self.write(pack, LOG, log);
        self.date(pack, LOG, 2);
    }

    /// Sets when a file was changed, in seconds from now.
    fn date(&self, pack: &Pack, file: &str, seconds: i64) {
        let distance = Duration::from_secs(seconds.unsigned_abs());
        let time = match seconds < 0 {
            true => SystemTime::now() - distance,
            false => SystemTime::now() + distance,
        };
        let file = fs::File::options()
            .write(true)
            .open(self.w.file(pack, file))
            .unwrap();
        file.set_modified(time).unwrap();
    }

    /// Lists what was put in the pack's folders, as opening it does.
    async fn list_copied(&self, pack: &Pack) -> bool {
        let store = &self.w.store;
        let found = store.find_by_hand(&self.w.api, &pack.id).await.unwrap();
        found.is_some_and(|f| store.list_by_hand(&pack.id, f).unwrap().is_some())
    }

    fn explain(&self, pack: &Pack) -> Option<Crash> {
        self.w.store.last_crash(&pack.id).unwrap()
    }

    fn cause(&self, pack: &Pack) -> Cause {
        self.explain(pack).expect("a crash").cause
    }
}

async fn shop() -> (Shop, Pack) {
    let mut s = Shop::new(Loader::Fabric).await;
    for project in ["a", "b"] {
        let body = fabric(project, "1.0", json!({}));
        s.sell(project, 1, body, json!([])).await;
    }
    let pack = s.pack_with(&["a", "b"]).await;
    (s, pack)
}

fn one(name: &str) -> CrashMod {
    CrashMod {
        path: format!("mods/{name}-1.jar"),
        title: name.to_uppercase(),
        updated: false,
    }
}

const BLAMES_A: &str = "[Render thread/WARN]: Something is off with b from mod b here\n\
    Could not execute entrypoint stage 'client' due to errors, provided by 'a' at 'x'!\n\
    \tat knot//com.b.Main.go(Main.java:9)";

#[tokio::test]
async fn blames_a_mod_only_when_the_crash_names_it() {
    let (s, pack) = shop().await;
    assert!(s.explain(&pack).is_none(), "never played");
    s.crash(&pack, "Sound engine started\nStopping!");
    assert!(s.explain(&pack).is_none());

    s.crash(&pack, BLAMES_A);
    let crash = s.explain(&pack).unwrap();
    assert_eq!(
        crash.cause,
        Cause::Mods {
            mods: vec![one("a")]
        }
    );
    assert!(!crash.reached_menu && crash.undo.is_none());
    assert!(crash.details.contains("provided by 'a'"));

    s.write(
        &pack,
        "crash-reports/crash-1.txt",
        "Description: Ticking\n\njava.lang.NullPointerException: oh no\n\
         \tat knot//com.b.Main.go(Main.java:9)\n\nA detailed walkthrough of the error\n",
    );
    s.crash(&pack, "Sound engine started\nCrash report saved to: x");
    let crash = s.explain(&pack).unwrap();
    assert!(crash.reached_menu);
    assert_eq!(
        crash.cause,
        Cause::Unsure {
            mods: vec![one("b")]
        }
    );

    // That report is from another game.
    s.date(&pack, "crash-reports/crash-1.txt", -3600);
    assert_eq!(s.cause(&pack), Cause::Unknown);
}

#[tokio::test]
async fn is_quiet_when_it_is_told_to_be_or_the_pack_changed() {
    let (s, pack) = shop().await;
    let store = &s.w.store;
    s.crash(&pack, BLAMES_A);
    let crash = s.explain(&pack).unwrap();

    assert!(store.explains_crashes().unwrap());
    store.explain_crashes(false).unwrap();
    assert!(s.explain(&pack).is_none());
    store.explain_crashes(true).unwrap();
    assert!(s.explain(&pack).is_some());

    store.dismiss_crash(&pack.id, crash.at).unwrap();
    assert!(s.explain(&pack).is_none());
    s.date(&pack, LOG, 4);
    assert!(s.explain(&pack).is_some(), "another crash");

    s.date(&pack, LOG, -10);
    fs::remove_file(s.folder(&pack).join("crash-seen.json")).unwrap();
    assert!(s.explain(&pack).is_none(), "the pack was changed after it");
}

#[tokio::test]
async fn still_explains_after_listing_a_mod_that_was_copied_in() {
    let (s, pack) = shop().await;
    let mine = fabric("mine", "1", json!({}));
    fs::write(s.w.file(&pack, "mods/mine.jar"), &mine).unwrap();
    s.crash(&pack, REFUSED);
    assert!(s.list_copied(&pack).await);
    assert!(s.explain(&pack).is_some());

    // One that is put there after the game does change the pack.
    let saved = || {
        let file =
            s.w.dir
                .path()
                .join("packs")
                .join(&pack.id)
                .join("pack.json");
        fs::metadata(file).unwrap().modified().unwrap()
    };
    let before = saved();
    let later = fabric("later", "1", json!({}));
    fs::write(s.w.file(&pack, "mods/later.jar"), later).unwrap();
    s.date(&pack, "mods/later.jar", 60);
    assert!(s.list_copied(&pack).await);
    assert!(saved() > before);
}

#[tokio::test]
async fn suggests_more_memory() {
    let (s, pack) = shop().await;
    let store = &s.w.store;
    store.give_memory(&pack.id, 1).unwrap();
    s.crash(
        &pack,
        "java.lang.OutOfMemoryError: Java heap space\nCrash report saved to: x",
    );
    let Cause::Memory { now: 1, more } = s.cause(&pack) else {
        panic!("{:?}", s.cause(&pack));
    };
    let more = more.unwrap();
    assert!((2..=3).contains(&more));

    s.date(&pack, LOG, -10);
    let own = PackSettings {
        java_args: Some("-Da=b".into()),
        ..PackSettings::default()
    };
    store.save_settings(&pack.id, &own).unwrap();
    store.give_memory(&pack.id, more).unwrap();
    let own = store.settings(&pack.id).unwrap().own;
    assert_eq!(own.memory, Some(Some(more)));
    assert_eq!(own.java_args.unwrap(), "-Da=b");
    assert!(s.explain(&pack).is_none(), "that was the fix");
}

#[tokio::test]
async fn explains_when_java_itself_crashes() {
    let (s, pack) = shop().await;
    s.write(&pack, LOG, "Sound engine started");
    let java = "hs_err_pid12.log";
    for (text, cause) in [
        (
            "# Problematic frame:\n# C  [atio6axx.dll+0x1]\n",
            Cause::Graphics,
        ),
        (
            "# There is insufficient memory for the Java Runtime Environment to continue.",
            Cause::PcMemory,
        ),
        ("# A fatal error", Cause::JavaCrash),
    ] {
        s.write(&pack, java, text);
        s.date(&pack, java, 2);
        assert_eq!(s.cause(&pack), cause);
    }
    s.date(&pack, java, -3600);
    assert!(s.explain(&pack).is_none(), "played fine since");
}

#[tokio::test]
async fn finds_the_mod_that_is_missing() {
    let mut s = Shop::new(Loader::Fabric).await;
    let body = |id, rules| fabric(id, "1.0", rules);
    s.sell("c", 1, body("c-lib", json!({})), json!([])).await;
    let rules = json!({ "depends": { "c-lib": "*", "e": "*" } });
    let deps = json!([needs("c"), needs("d")]);
    s.sell("a", 1, body("a", rules), deps).await;
    let pack = s.pack_with(&["a", "c"]).await;
    let store = &s.w.store;
    let off = store.switch(&pack.id, &["mods/c-1.jar".into()], false);
    let off = off.unwrap().pack;

    s.crash(&pack, REFUSED);
    let missing = |id: &str, off| Cause::Missing {
        text: format!("A needs {id}, which isn't in this pack."),
        id: id.into(),
        by: "mods/a-1.jar".into(),
        off,
    };
    let turned_off = CrashMod {
        path: "mods/c-1.jar.disabled".into(),
        ..one("c")
    };
    let first = s.cause(&pack);
    let both = [missing("c-lib", Some(turned_off)), missing("e", None)];
    assert!(both.contains(&first), "{first:?}");

    // The next one shows even though the pack was changed after the crash.
    store
        .switch(&pack.id, &[off.files[1].path.clone()], true)
        .unwrap();
    s.date(&pack, LOG, -10);
    assert_eq!(s.cause(&pack), missing("e", None));

    // On Modrinth it is called D, and that is all that A still needs there.
    for ids in [r#"["d"]"#, r#"["e"]"#] {
        let found = json!([{ "id": "d", "title": "D", "project_type": "mod" }]);
        let found = if ids.contains('d') { found } else { json!([]) };
        Mock::given(path("/projects"))
            .and(query_param("ids", ids))
            .respond_with(ResponseTemplate::new(200).set_body_json(found))
            .with_priority(1)
            .mount(&s.w.server)
            .await;
    }
    let find = |by| store.missing_mod(&s.w.api, &pack.id, by, "e");
    assert_eq!(find("mods/a-1.jar").await.unwrap().unwrap().title, "D");
    assert!(find("mods/c-1.jar").await.unwrap().is_none());

    s.write(&pack, "mods/e.jar", "");
    fs::write(s.w.file(&pack, "mods/e.jar"), fabric("e", "1.0", json!({}))).unwrap();
    assert!(s.explain(&pack).is_none(), "everything fits again");
}

#[tokio::test]
async fn explains_what_does_not_fit() {
    let mut s = Shop::new(Loader::Fabric).await;
    let clash = json!({ "breaks": { "b": "<2.0" } });
    s.sell("a", 1, fabric("a", "1.0", clash), json!([])).await;
    s.sell("b", 1, fabric("b", "1.0", json!({})), json!([]))
        .await;
    let pack = s.pack_with(&["a", "b"]).await;
    s.crash(&pack, REFUSED);
    let Cause::Misfit { texts, off } = s.cause(&pack) else {
        panic!("{:?}", s.cause(&pack));
    };
    assert_eq!(off, Some(one("a")));
    assert_eq!(texts.len(), 1);
    assert!(texts[0].ends_with("This pack has 1.0."), "{texts:?}");
}

#[tokio::test]
async fn offers_to_undo_the_last_update() {
    let (mut s, pack) = shop().await;
    s.sell("a", 2, fabric("a", "2.0", json!({})), json!([]))
        .await;
    s.open().await;
    s.crash(&pack, BLAMES_A);
    s.check(&pack).await;
    s.date(&pack, LOG, -10);
    s.apply(&pack, &["mods/a-1.jar"]).unwrap();
    assert!(s.explain(&pack).is_none());

    s.crash(&pack, BLAMES_A);
    let crash = s.explain(&pack).unwrap();
    let Cause::Mods { mods } = crash.cause else {
        panic!("{:?}", crash.cause);
    };
    assert!(mods[0].updated);
    let undo = crash.undo.unwrap();
    s.w.store.restore(&pack.id, &undo.id, false).unwrap();
    s.date(&pack, LOG, -10);
    assert!(s.explain(&pack).is_none());
}

#[tokio::test]
async fn says_nothing_about_games_that_were_part_of_a_search() {
    let (s, pack) = shop().await;
    let store = &s.w.store;
    let mut search = store.start_search(&pack.id, None).unwrap();
    while search.step != SearchStep::NotAMod {
        s.write(&pack, LOG, REFUSED);
        assert!(s.explain(&pack).is_none());
        search = store.answer_search(&pack.id, Answer::Happens).unwrap();
    }
    store.end_search(&pack.id, false).unwrap();
    assert!(s.explain(&pack).is_none());
    s.crash(&pack, BLAMES_A);
    assert!(s.explain(&pack).is_some());
}

/// Minecraft 26 writes a crash while starting to a report, and not to its log.
#[tokio::test]
async fn a_report_counts_when_the_log_stops_short() {
    let (s, pack) = shop().await;
    s.crash(&pack, "[Render thread/INFO]: Setting user: Alex\n");
    assert!(s.explain(&pack).is_none());

    let report = "crash-reports/crash-client.txt";
    s.write(&pack, report, "Description: Initializing game\n");
    s.date(&pack, report, 2);
    assert!(s.explain(&pack).is_some());

    // Nor is that a game to go back to.
    s.w.store.note_working(&pack.id).unwrap();
    assert!(s.w.store.last_working(&pack.id).unwrap().is_none());
}

#[tokio::test]
async fn offers_to_reset_settings_that_a_mod_cant_read() {
    let mut s = Shop::new(Loader::Fabric).await;
    // One letter is too short to tell whose a file is.
    let body = fabric("alpha", "1.0", json!({}));
    s.sell("alpha", 1, body, json!([])).await;
    let pack = s.pack_with(&["alpha"]).await;
    let store = &s.w.store;
    let files = [
        "config/alpha.toml",
        "config/modpack_defaults/config/alpha.toml",
        "config/b.toml",
    ];
    for file in files {
        s.write(&pack, file, "x = nan");
    }
    let blames = BLAMES_A.replace("'a'", "'alpha'");
    s.crash(&pack, &blames);
    assert_eq!(s.explain(&pack).unwrap().reset, None);

    let unreadable = format!("{blames}\nCaused by: x: Invalid value on line 1: x = nan");
    s.crash(&pack, &unreadable);
    assert_eq!(s.explain(&pack).unwrap().reset, Some(one("alpha")));

    store
        .reset_mod_settings(&pack.id, "mods/alpha-1.jar")
        .unwrap();
    let left = files.map(|f| s.w.file(&pack, f).exists());
    assert_eq!(left, [false, false, true]);
    assert_eq!(store.backups(&pack.id).unwrap().len(), 1);
}
