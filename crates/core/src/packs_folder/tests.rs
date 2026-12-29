use std::{
    cell::Cell,
    sync::atomic::{AtomicBool, Ordering},
};

use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;

thread_local! {
    /// Lets a test act as if the new folder is on another drive.
    pub(super) static OTHER_DRIVE: Cell<bool> = const { Cell::new(false) };
}

const ID: &str = "3f0c2a52-7f0b-4c55-9a35-0d5c6f7f3b11";
const OTHER_ID: &str = "a7b1c9de-1f2e-4b3a-8c4d-5e6f7a8b9c0d";
const LIST: &str = ".minecraft/launcher_profiles.json";

fn quiet(_: usize, _: usize) {}

struct Pc {
    dir: TempDir,
    launcher: Launcher,
}

impl Pc {
    /// Has one pack with a world and two backups that share a mod.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let minecraft = dir.path().join(".minecraft");
        fs::create_dir_all(&minecraft).unwrap();
        fs::create_dir_all(dir.path().join("D")).unwrap();
        let pc = Self {
            launcher: Launcher::at(minecraft, true),
            dir,
        };
        pc.make_pack(&pc.usual(), ID);
        let game = pc.usual().join(ID).join("files");
        let profiles = json!({
            "modwright-a": { "name": "A", "gameDir": game },
            "own": { "name": "Mine", "gameDir": "somewhere" },
        });
        let root = json!({ "profiles": profiles, "version": 3 });
        fs::write(pc.dir.path().join(LIST), root.to_string()).unwrap();
        pc
    }

    fn make_pack(&self, packs: &Path, id: &str) {
        let pack = packs.join(id);
        fs::create_dir_all(pack.join("files/saves/World")).unwrap();
        let about = json!({
            "id": id, "name": "My pack", "version": "1", "minecraft": "1.21.1",
            "loader": "fabric", "loader_version": "0.16.0", "files": [],
        });
        fs::write(pack.join("pack.json"), about.to_string()).unwrap();
        fs::write(pack.join("files/saves/World/level.dat"), "my world").unwrap();
        for backup in ["one", "two"] {
            fs::create_dir_all(pack.join("backups").join(backup).join("files/mods")).unwrap();
        }
        let kept = |backup| pack.join("backups").join(backup).join("files/mods/a.jar");
        fs::write(kept("one"), "a mod").unwrap();
        fs::hard_link(kept("one"), kept("two")).unwrap();
    }

    fn packs(&self) -> PacksFolder {
        PacksFolder::new(&self.dir.path().join("Packyard"))
    }

    fn usual(&self) -> PathBuf {
        self.packs().usual()
    }

    fn drive(&self) -> PathBuf {
        self.dir.path().join("D")
    }

    fn target(&self) -> PathBuf {
        self.drive().join(NAME)
    }

    fn open(&self, busy: bool) -> Store {
        let opened = self.packs().open_with(Some(&self.launcher), &|| busy);
        opened.unwrap()
    }

    fn move_to(&self, folder: &Path) -> Result<()> {
        self.packs()
            .move_with(folder, Some(&self.launcher), &|| false, &quiet)
    }

    fn place(&self) -> PathBuf {
        self.dir.path().join("Packyard").join(PLACE)
    }

    fn write_place(&self, packs: &Path, from: Option<&Path>, arrived: bool) {
        let place = json!({
            "packs": packs, "from": from, "arrived": arrived, "since": SystemTime::now(),
        });
        fs::write(self.place(), place.to_string()).unwrap();
    }

    fn known_to_launcher(&self) -> Value {
        let list = fs::read(self.dir.path().join(LIST)).unwrap();
        let root: Value = serde_json::from_slice(&list).unwrap();
        assert_eq!(root["profiles"]["own"]["gameDir"], "somewhere");
        root["profiles"]["modwright-a"]["gameDir"].clone()
    }

    /// The pack is whole, in this folder and nowhere else.
    fn assert_only_in(&self, folder: &Path) {
        assert_eq!(self.packs().folder(), folder);
        let list = self.open(false).list().unwrap();
        assert_eq!(list.packs.len(), 1);
        assert!(list.unreadable.is_empty());
        let pack = folder.join(ID);
        let world = fs::read_to_string(pack.join("files/saves/World/level.dat"));
        assert_eq!(world.unwrap(), "my world");
        let kept = |name| identify(&pack.join("backups").join(name).join("files/mods/a.jar"));
        assert_eq!(kept("one").unwrap().0, kept("two").unwrap().0);
        assert_eq!(self.known_to_launcher(), json!(pack.join("files")));

        let all = WalkDir::new(self.dir.path()).into_iter().flatten();
        let worlds = all.filter(|e| e.file_name() == "level.dat").count();
        assert_eq!(worlds, 1, "nothing is left behind");
        for folder in [self.usual(), self.target()] {
            assert!(!part(&folder).exists() && !old(&folder).exists());
        }
    }
}

#[test]
fn moves_the_packs_and_back_again() {
    for other_drive in [false, true] {
        OTHER_DRIVE.set(other_drive);
        let pc = Pc::new();
        fs::write(pc.usual().with_file_name("settings.json"), "{}").unwrap();
        assert!(pc.packs().is_usual());
        pc.assert_only_in(&pc.usual());

        let place = pc.packs().check(&pc.drive()).unwrap();
        assert_eq!((&place.folder, place.packs), (&pc.target(), 0));
        pc.move_to(&place.folder).unwrap();
        pc.assert_only_in(&pc.target());
        assert!(!pc.packs().is_usual());
        assert!(pc.usual().with_file_name("settings.json").is_file());

        let place = pc.packs().check_usual().unwrap();
        pc.move_to(&place.folder).unwrap();
        pc.assert_only_in(&pc.usual());
        assert!(!pc.place().exists());
    }
}

#[test]
fn changes_nothing_when_it_cannot_move() {
    for other_drive in [false, true] {
        OTHER_DRIVE.set(other_drive);
        let pc = Pc::new();
        let list = pc.dir.path().join(LIST);
        let before = fs::read(&list).unwrap();
        // The launcher can't be told.
        fs::write(&list, "{ damaged").unwrap();
        assert!(pc.move_to(&pc.target()).is_err());
        fs::write(&list, before).unwrap();
        pc.assert_only_in(&pc.usual());

        // It is open, or was opened during the copying.
        let asked = Cell::new(0);
        for opened_at in [0, 1] {
            asked.set(0);
            let busy = || asked.replace(asked.get() + 1) >= opened_at;
            let moved = pc
                .packs()
                .move_with(&pc.target(), Some(&pc.launcher), &busy, &quiet);
            if opened_at == 0 || other_drive {
                assert!(moved.is_err());
                pc.assert_only_in(&pc.usual());
            }
        }
    }
}

#[test]
fn stops_halfway_the_copying() {
    OTHER_DRIVE.set(true);
    let pc = Pc::new();
    let stop = crate::Stop::default();
    let moved = stop.during(|| {
        pc.packs()
            .move_with(&pc.target(), Some(&pc.launcher), &|| false, &|done, _| {
                if done == 3 {
                    stop.stop();
                }
            })
    });
    assert!(matches!(moved, Err(Error::Stopped)));
    pc.assert_only_in(&pc.usual());
}

#[test]
fn takes_along_what_changes_during_the_copying() {
    OTHER_DRIVE.set(true);
    let pc = Pc::new();
    let game = pc.usual().join(ID).join("files");
    fs::write(game.join("gone.txt"), "old").unwrap();
    let changed = AtomicBool::new(false);
    let change = |done, total| {
        if done == total && !changed.swap(true, Ordering::Relaxed) {
            fs::write(game.join("new.txt"), "new").unwrap();
            fs::write(game.join("saves/World/level.dat"), "played on").unwrap();
            fs::remove_file(game.join("gone.txt")).unwrap();
        }
    };
    pc.packs()
        .move_with(&pc.target(), None, &|| false, &change)
        .unwrap();
    let game = pc.target().join(ID).join("files");
    let read = |name| fs::read_to_string(game.join(name)).unwrap();
    assert_eq!(read("new.txt"), "new");
    assert_eq!(read("saves/World/level.dat"), "played on");
    assert!(!game.join("gone.txt").exists());
}

#[test]
fn finishes_or_undoes_an_interrupted_move() {
    // The PC went off during the copying.
    let pc = Pc::new();
    pc.write_place(&pc.target(), Some(&pc.usual()), false);
    pc.make_pack(&part(&pc.target()), ID);
    assert_eq!(pc.packs().folder(), pc.usual());
    pc.open(true);
    pc.assert_only_in(&pc.usual());

    // Everything was copied, but the launcher didn't know yet.
    let pc = Pc::new();
    pc.write_place(&pc.target(), Some(&pc.usual()), false);
    pc.make_pack(&pc.target(), ID);
    assert_eq!(pc.packs().folder(), pc.target());
    assert_eq!(pc.open(true).list().unwrap().packs.len(), 1);
    assert!(pc.usual().join(ID).exists(), "the launcher still uses it");
    pc.open(false);
    pc.assert_only_in(&pc.target());

    // The old ones were partly deleted.
    let pc = Pc::new();
    pc.move_to(&pc.target()).unwrap();
    pc.write_place(&pc.target(), Some(&pc.usual()), true);
    fs::create_dir_all(old(&pc.usual()).join("rest")).unwrap();
    pc.open(false);
    pc.assert_only_in(&pc.target());
}

#[test]
fn keeps_worlds_that_were_played_in_the_old_folder() {
    // The PC went off before the launcher knew the new folder, and then it started
    // the game in the old one.
    let pc = Pc::new();
    pc.write_place(&pc.target(), Some(&pc.usual()), false);
    pc.make_pack(&pc.target(), ID);
    let world = pc.usual().join(ID).join("files/saves/World/level.dat");
    let play = |body: &str, seconds: u64| {
        fs::write(&world, body).unwrap();
        let file = File::options().write(true).open(&world).unwrap();
        let later = SystemTime::now() + std::time::Duration::from_secs(seconds);
        file.set_modified(later).unwrap();
    };
    play("played on", 60);
    pc.open(true);
    // And again while Packyard couldn't tell the launcher.
    play("played more", 120);
    let store = pc.open(false);
    assert!(!pc.usual().exists());
    let worlds = store.worlds(ID).unwrap();
    assert_eq!(worlds.len(), 1);
    let read = |file: &Path| fs::read_to_string(file).unwrap();
    let pack = pc.target().join(ID);
    assert_eq!(read(&pack.join("files/saves/World/level.dat")), "my world");
    let newest = &worlds[0].backups[0];
    assert!(newest.by_hand);
    let kept = pack.join("world-backups").join(&newest.id);
    assert_eq!(read(&kept.join("saves/World/level.dat")), "played more");
}

#[test]
fn leaves_folders_with_almost_the_same_name_alone() {
    for other_drive in [false, true] {
        OTHER_DRIVE.set(other_drive);
        let pc = Pc::new();
        // The player gave the folder a name of their own, next to others.
        let mine = pc.drive().join("Minecraft");
        fs::rename(pc.usual(), &mine).unwrap();
        pc.move_to(&mine).unwrap();
        for name in ["Minecraft.old", "Packyard packs.part", "Packyard packs.old"] {
            fs::create_dir(pc.drive().join(name)).unwrap();
            fs::write(pc.drive().join(name).join("world.zip"), "mine").unwrap();
        }
        pc.move_to(&pc.target()).unwrap();
        pc.open(false);
        for name in ["Minecraft.old", "Packyard packs.part", "Packyard packs.old"] {
            assert!(pc.drive().join(name).join("world.zip").is_file(), "{name}");
        }
        assert!(!mine.exists());
    }
}

#[test]
fn waits_for_a_drive_that_is_not_there() {
    let pc = Pc::new();
    pc.move_to(&pc.target()).unwrap();
    let away = pc.dir.path().join("unplugged");
    fs::rename(pc.drive(), &away).unwrap();
    let store = pc.open(false);
    assert!(store.is_away());
    let error = store.list().unwrap_err().to_string();
    assert!(error.contains("another drive"), "{error}");
    assert!(store.get(ID).is_err() && !pc.usual().exists());
    // An empty folder would look as if every pack is gone.
    let elsewhere = pc.dir.path().join("E");
    fs::create_dir(&elsewhere).unwrap();
    assert!(pc.packs().check(&elsewhere).is_err());

    fs::rename(&away, pc.drive()).unwrap();
    assert_eq!(store.list().unwrap().packs.len(), 1);

    // Windows gave the drive another letter.
    fs::rename(pc.drive(), &away).unwrap();
    let place = pc.packs().check(&away).unwrap();
    assert_eq!(place.packs, 1);
    pc.move_to(&place.folder).unwrap();
    assert_eq!(pc.open(false).list().unwrap().packs.len(), 1);
    let game = away.join(NAME).join(ID).join("files");
    assert_eq!(pc.known_to_launcher(), json!(game));

    // Or it is broken, and the player starts over.
    fs::remove_dir_all(&away).unwrap();
    let place = pc.packs().check_usual().unwrap();
    pc.move_to(&place.folder).unwrap();
    assert!(pc.open(false).list().unwrap().packs.is_empty());
}

#[test]
fn uses_packs_that_are_there_already() {
    let pc = Pc::new();
    pc.make_pack(&pc.target(), OTHER_ID);
    // They could get mixed up.
    assert!(pc.packs().check(&pc.drive()).is_err());
    fs::remove_dir_all(pc.usual().join(ID)).unwrap();
    // Something that Packyard can't read isn't thrown away.
    fs::create_dir(pc.usual().join("damaged")).unwrap();
    for chosen in [pc.drive(), pc.target()] {
        let place = pc.packs().check(&chosen).unwrap();
        assert_eq!((place.folder, place.packs), (pc.target(), 1));
    }
    pc.move_to(&pc.target()).unwrap();
    assert_eq!(pc.open(false).list().unwrap().packs[0].id, OTHER_ID);
    assert!(pc.usual().join("damaged").is_dir());
}

#[test]
fn refuses_folders_that_cannot_work() {
    let pc = Pc::new();
    let refused = |folder: PathBuf| {
        let error = pc.packs().check(&folder).unwrap_err();
        assert!(matches!(error, Error::Message(_)), "{error}");
    };
    refused(pc.usual());
    refused(pc.usual().join(ID));
    refused(pc.dir.path().join("Packyard"));
    refused(pc.drive().join("Games!"));
    refused(PathBuf::from(r"\\server\share"));
    fs::create_dir(pc.target()).unwrap();
    fs::write(pc.target().join("notes.txt"), "mine").unwrap();
    refused(pc.drive());
    assert!(pc.move_to(&pc.target()).is_err());
    pc.assert_only_in(&pc.usual());
    assert!(pc.target().join("notes.txt").is_file());
}

#[test]
fn nothing_can_change_a_pack_during_a_move() {
    let pc = Pc::new();
    let store = pc.open(false);
    let one = store.claim(ID).unwrap();
    assert!(store.claim_all().is_err());
    drop(one);
    let all = store.claim_all().unwrap();
    assert!(pc.packs().move_to(&store, &pc.target(), &quiet).is_err());
    assert!(store.claim(ID).is_err() && store.rename(ID, "New").is_err());
    assert!(store.claim_all().is_err() && store.check_free(ID).is_err());
    assert_eq!(store.list().unwrap().packs.len(), 1);
    drop(all);
    store.rename(ID, "New").unwrap();
}
