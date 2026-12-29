//! Worlds, screenshots, logs and play time.

use flate2::{Compression, write::GzEncoder};

use super::*;
use crate::{LogKind, level::tests::write as write_level};

impl World {
    /// Makes a world whose only region file says this.
    pub(super) fn build(&self, pack: &Pack, folder: &str, region: &str) {
        let at = self.file(pack, &format!("saves/{folder}"));
        fs::create_dir_all(at.join("region")).unwrap();
        write_level(&at.join("level.dat"), &format!("The {folder}"));
        fs::write(at.join("region/r.0.0.mca"), region).unwrap();
        fs::write(at.join("session.lock"), "x").unwrap();
    }

    fn region(&self, pack: &Pack, folder: &str) -> Option<String> {
        fs::read_to_string(self.file(pack, &format!("saves/{folder}/region/r.0.0.mca"))).ok()
    }

    pub(super) fn write(&self, pack: &Pack, file: &str, body: impl AsRef<[u8]>) {
        let path = self.file(pack, file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    fn write_gz(&self, pack: &Pack, file: &str, body: &str) {
        let mut zip = GzEncoder::new(Vec::new(), Compression::fast());
        zip.write_all(body.as_bytes()).unwrap();
        self.write(pack, file, zip.finish().unwrap());
    }

    fn work_folders(&self, pack: &Pack) -> usize {
        let folder = self.file(pack, "../world-backups");
        let names = fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().file_name());
        names
            .filter(|n| n.to_string_lossy().starts_with('.'))
            .count()
    }
}

#[tokio::test]
async fn puts_one_world_back_and_can_undo_that() {
    let w = World::new().await;
    let pack = w.pack().await;
    let id = &pack.id;
    w.build(&pack, "Home", "old");
    w.build(&pack, "Other", "other");
    w.store.back_up_world(id, "Home").unwrap();
    w.build(&pack, "Home", "new");
    w.write(&pack, "saves/Home/region/r.1.1.mca", "newer part");

    let worlds = w.store.worlds(id).unwrap();
    assert_eq!(worlds.len(), 2);
    let home = worlds.iter().find(|x| x.folder == "Home").unwrap();
    assert_eq!((home.name.as_str(), home.here), ("The Home", true));
    assert_eq!(
        (home.mode, home.last_played),
        (Some("Survival"), Some(1000))
    );
    assert_eq!(home.minecraft.as_deref(), Some("1.21.1"));
    assert_eq!(home.backups.len(), 1);
    assert!(home.backups[0].by_hand);

    w.store
        .restore_world(id, "Home", &home.backups[0].id)
        .unwrap();
    assert_eq!(w.region(&pack, "Home").unwrap(), "old");
    assert!(!w.file(&pack, "saves/Home/region/r.1.1.mca").exists());
    assert_eq!(w.region(&pack, "Other").unwrap(), "other");

    let worlds = w.store.worlds(id).unwrap();
    let home = worlds.iter().find(|x| x.folder == "Home").unwrap();
    assert_eq!(home.backups.len(), 2);
    assert_eq!(home.backups[0].reason, "Before going back to a backup");
    w.store
        .restore_world(id, "Home", &home.backups[0].id)
        .unwrap();
    assert_eq!(w.region(&pack, "Home").unwrap(), "new");
    assert!(w.file(&pack, "saves/Home/region/r.1.1.mca").exists());
    assert_eq!(w.work_folders(&pack), 0);
}

#[tokio::test]
async fn brings_a_deleted_world_back_from_any_backup() {
    let w = World::new().await;
    let pack = w.pack().await;
    let id = &pack.id;
    w.build(&pack, "Home", "home");
    let whole = w.store.back_up(id).unwrap();
    w.store.delete_world(id, "Home").unwrap();
    assert!(w.region(&pack, "Home").is_none());

    let worlds = w.store.worlds(id).unwrap();
    assert_eq!((worlds[0].folder.as_str(), worlds[0].here), ("Home", false));
    assert_eq!(worlds[0].name, "The Home");
    assert!(worlds[0].backups[0].of_pack);
    // Only the backups of single worlds can be deleted here.
    assert!(w.store.delete_world_backup(id, &whole.id).is_err());

    w.store.restore_world(id, "Home", &whole.id).unwrap();
    assert_eq!(w.region(&pack, "Home").unwrap(), "home");
    let worlds = w.store.worlds(id).unwrap();
    assert!(worlds[0].here);
    assert_eq!(worlds[0].backups.len(), 1, "there was nothing to set aside");
    assert_eq!(w.store.backups(id).unwrap(), [whole]);
}

#[tokio::test]
async fn copies_a_world_without_replacing_one() {
    let w = World::new().await;
    let (pack, other) = (w.pack().await, w.pack().await);
    w.build(&pack, "Home", "mine");
    w.build(&other, "Home", "theirs");
    let copy = || w.store.copy_world(&pack.id, "Home", &other.id).unwrap();
    assert_eq!((copy(), copy()), ("Home (2)".into(), "Home (3)".into()));
    assert_eq!(w.region(&other, "Home").unwrap(), "theirs");
    assert_eq!(w.region(&other, "Home (2)").unwrap(), "mine");
    assert_eq!(w.region(&pack, "Home").unwrap(), "mine");
    assert!(!w.file(&other, "saves/Home (2)/session.lock").exists());
    assert_eq!(w.work_folders(&other), 0);
}

#[tokio::test]
async fn keeps_five_automatic_backups_of_a_world_and_all_others() {
    let w = World::new().await;
    let pack = w.pack().await;
    w.build(&pack, "Home", "home");
    w.store.back_up_world(&pack.id, "Home").unwrap();
    let mine = w.store.worlds(&pack.id).unwrap()[0].backups[0].id.clone();
    for _ in 0..7 {
        w.store.restore_world(&pack.id, "Home", &mine).unwrap();
    }
    let backups = &w.store.worlds(&pack.id).unwrap()[0].backups;
    assert_eq!(backups.iter().filter(|b| !b.by_hand).count(), 5);
    assert!(backups.iter().any(|b| b.id == mine));

    w.store.delete_world_backup(&pack.id, &mine).unwrap();
    assert_eq!(w.store.worlds(&pack.id).unwrap()[0].backups.len(), 5);
}

#[tokio::test]
async fn refuses_worlds_and_files_that_are_not_in_the_pack() {
    let w = World::new().await;
    let pack = w.pack().await;
    let id = &pack.id;
    w.build(&pack, "Home", "home");
    w.write(&pack, "saves/not a world/x", "x");
    w.write(&pack, "options.txt", "x");
    assert_eq!(w.store.worlds(id).unwrap().len(), 1);
    for bad in [
        "",
        ".",
        "..",
        "../saves/Home",
        "Home/region",
        "not a world",
        "Gone",
    ] {
        assert!(w.store.back_up_world(id, bad).is_err(), "{bad}");
        assert!(w.store.delete_world(id, bad).is_err(), "{bad}");
        assert!(w.store.copy_world(id, bad, id).is_err(), "{bad}");
        assert!(w.store.restore_world(id, bad, bad).is_err(), "{bad}");
        assert!(w.store.delete_world_backup(id, bad).is_err(), "{bad}");
    }
    assert!(w.store.delete_screenshot(id, "../options.txt").is_err());
    assert!(w.store.read_log(id, "../options.txt").is_err());
    assert_eq!(w.region(&pack, "Home").unwrap(), "home");
}

#[cfg(unix)]
#[tokio::test]
async fn leaves_worlds_alone_while_the_game_runs() {
    let _turn = GAMES.lock().await;
    let w = World::new().await;
    let pack = w.pack().await;
    let id = &pack.id;
    w.build(&pack, "Home", "home");
    w.store.back_up_world(id, "Home").unwrap();
    let backup = w.store.worlds(id).unwrap()[0].backups[0].id.clone();
    let mut game = std::process::Command::new("sh")
        .args(["-c", "read wait; true", "sh", "--gameDir"])
        .arg(w.file(&pack, ""))
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    while !crate::playing().contains(id) {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let results = [
        w.store.back_up_world(id, "Home"),
        w.store.restore_world(id, "Home", &backup),
        w.store.delete_world(id, "Home"),
        w.store.copy_world(id, "Home", id).map(drop),
    ];
    game.kill().unwrap();
    game.wait().unwrap();
    for result in results {
        let error = result.unwrap_err().to_string();
        assert!(error.contains("Close Minecraft first"), "{error}");
    }
    assert_eq!(w.region(&pack, "Home").unwrap(), "home");
}

#[tokio::test]
async fn lists_and_deletes_screenshots() {
    let w = World::new().await;
    let pack = w.pack().await;
    assert!(w.store.screenshots(&pack.id).unwrap().is_empty());
    for name in [
        "2026-12-01_10.00.00.png",
        "2026-12-02_10.00.00.png",
        "notes.txt",
    ] {
        w.write(&pack, &format!("screenshots/{name}"), "x");
    }
    let names = || -> Vec<String> {
        let all = w.store.screenshots(&pack.id).unwrap();
        all.into_iter().map(|s| s.name).collect()
    };
    assert_eq!(names().len(), 2);
    w.store
        .delete_screenshot(&pack.id, "2026-12-01_10.00.00.png")
        .unwrap();
    assert_eq!(names(), ["2026-12-02_10.00.00.png"]);
}

#[tokio::test]
async fn shows_logs_in_order_and_explains_a_crash() {
    let w = World::new().await;
    let mut pack = w.pack().await;
    w.write(&pack, "logs/latest.log", "[12:00:00] [main/INFO]: Hi\n");
    w.write_gz(&pack, "logs/2026-12-22-9.log.gz", "nine\n");
    w.write_gz(&pack, "logs/2026-12-22-10.log.gz", "ten\n");
    w.write_gz(&pack, "logs/debug-1.log.gz", "noise\n");
    let report = "---- Minecraft Crash Report ----\nDescription: Oops\n\n\
        java.lang.Error: no, provided by 'shiny'\n\
        \tat a.B.c(C:\\Users\\Jan\\x.jar)\n\n\
        A detailed walkthrough of the error, its code path and all known details is as follows:\n";
    w.write(&pack, "crash-reports/crash-2026-12-22-client.txt", report);

    w.publish("shiny", json!([])).await;
    w.titles(&["shiny"]).await;
    pack = w.add(&pack, "shiny").await.unwrap().pack;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(br#"{"schemaVersion":1,"id":"shiny","version":"1.0"}"#)
        .unwrap();
    w.write(&pack, "mods/shiny.jar", zip.finish().unwrap().into_inner());

    let logs = w.store.logs(&pack.id).unwrap();
    let names: Vec<_> = logs.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "crash-2026-12-22-client.txt",
            "latest.log",
            "2026-12-22-10.log.gz",
            "2026-12-22-9.log.gz",
        ]
    );
    assert_eq!(logs[0].kind, LogKind::Crash);

    let crash = w.store.read_log(&pack.id, names[0]).unwrap();
    assert!(crash.crashed && !crash.cut);
    assert_eq!(crash.suspects, ["SHINY"]);
    assert!(crash.details.starts_with("Description: Oops"));
    assert!(
        crash.text.contains(r"C:\Users\(user)\x.jar"),
        "{}",
        crash.text
    );
    let old = w.store.read_log(&pack.id, names[2]).unwrap();
    assert_eq!((old.text.as_str(), old.crashed), ("ten\n", false));

    let line = "é".repeat(50) + "\n";
    w.write(&pack, "logs/latest.log", line.repeat(30_000));
    let long = w.store.read_log(&pack.id, "latest.log").unwrap();
    assert!(long.cut && long.text.len() <= 2 * 1024 * 1024);
    assert!(long.text.starts_with(&line) && long.text.ends_with(&line));
}

#[tokio::test]
async fn counts_play_time_from_the_logs() {
    let w = World::new().await;
    let pack = w.pack().await;
    let seconds = || w.store.play_time(&pack.id).unwrap().seconds;
    assert_eq!(seconds(), 0);
    let hour = "[10:00:00] [main/INFO]: a\n\tat no.time(X.java)\n[10:59:59] [x]: b\n[10:59:58] [x]: c\n[11:00:00] [x]: d\n";
    w.write_gz(&pack, "logs/2026-12-20-1.log.gz", hour);
    // Past midnight, as NeoForge writes it.
    let night = "[20Dec2026 23:50:00.123] [main/INFO]: a\n[21Dec2026 00:20:00.001] [x]: b\n";
    w.write_gz(&pack, "logs/2026-12-20-2.log.gz", night);
    w.write_gz(&pack, "logs/debug-1.log.gz", hour);
    assert_eq!(seconds(), 3600 + 1800);
    w.write(
        &pack,
        "logs/latest.log",
        "[09:00:00] [x]: a\n[09:00:30] [x]: b\n",
    );
    assert_eq!(seconds(), 3600 + 1800 + 30);

    // Logs that get another name or go away still count, and only once.
    fs::rename(
        w.file(&pack, "logs/2026-12-20-2.log.gz"),
        w.file(&pack, "logs/2026-12-20-1.log.gz"),
    )
    .unwrap();
    assert_eq!(seconds(), 3600 + 1800 + 30);
    assert!(w.store.play_time(&pack.id).unwrap().last_played.is_some());
}
