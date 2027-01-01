use std::{fs, path::Path};

use serde_json::{Value, json};

use super::*;
use crate::{
    PackFile,
    store::tests::updates::{fabric, jar},
};

/// A game that crashes when its rule says so, going by the files that are there.
struct Fake<F: Fn(&Path) -> Option<String>> {
    crashes: F,
}

impl<F: Fn(&Path) -> Option<String> + Send> Starter for Fake<F> {
    async fn start(&mut self, game: &Path) -> Result<Went> {
        Ok(match (self.crashes)(game) {
            Some(text) => Went::Crashed(text),
            None => Went::Started,
        })
    }
}

const MODS_HERE: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "h"];

fn game() -> (tempfile::TempDir, Pack) {
    game_with(&MODS_HERE.map(|id| (id.to_owned(), json!({}))))
}

/// A game folder with these mods, each with what its file says.
fn game_with(mods: &[(String, Value)]) -> (tempfile::TempDir, Pack) {
    let dir = tempfile::tempdir().unwrap();
    let game = dir.path().join("files");
    fs::create_dir_all(game.join("mods")).unwrap();
    fs::create_dir_all(game.join("config/d")).unwrap();
    for (id, rules) in mods {
        fs::write(
            game.join(format!("mods/{id}.jar")),
            fabric(id, "1.0", rules.clone()),
        )
        .unwrap();
    }
    for name in ["c-client.toml", "d/options.json", "other.txt"] {
        fs::write(game.join("config").join(name), "mine").unwrap();
    }
    fs::write(game.join("config/picture.png"), "not settings").unwrap();
    let files = mods.iter().map(|(id, _)| PackFile {
        path: format!("mods/{id}.jar"),
        title: id.to_uppercase(),
        version_number: None,
        project_id: Some(id.clone()),
        version_id: None,
        url: String::new(),
        sha1: String::new(),
        sha512: String::new(),
        size: 0,
        automatic: false,
        pinned: false,
        icon_url: None,
        dependencies: Vec::new(),
    });
    let files: Vec<PackFile> = files.collect();
    let pack = Pack {
        id: "x".into(),
        name: "Test".into(),
        minecraft: "1.21.1".into(),
        loader: Loader::Fabric,
        loader_version: "0.16.14".into(),
        version: Default::default(),
        files,
        stand_ins: Default::default(),
        origin: None,
    };
    (dir, pack)
}

async fn run(crashes: impl Fn(&Path) -> Option<String> + Send) -> Found {
    let (dir, pack) = game();
    let mut fake = Fake { crashes };
    let (game, aside) = (dir.path().join("files"), dir.path().join("aside"));
    search(&mut fake, &game, &aside, &pack, &|_| {})
        .await
        .unwrap()
}

fn has(game: &Path, file: &str) -> bool {
    game.join(file).is_file()
}

#[tokio::test]
async fn says_when_it_just_starts() {
    let found = run(|_| None).await;
    assert_eq!(found.report.outcome, TestOutcome::Starts);
    assert!(found.off.is_empty() && found.reset.is_empty());
}

#[tokio::test]
async fn finds_two_mods_that_clash_without_saying_so() {
    let both = |game: &Path| {
        (has(game, "mods/b.jar") && has(game, "mods/f.jar")).then(|| "boom".to_owned())
    };
    let found = run(both).await;
    assert_eq!(found.report.outcome, TestOutcome::StartsWithChanges);
    assert_eq!(found.off.len(), 1, "{:?}", found.off);
    assert!(["mods/b.jar", "mods/f.jar"].contains(&found.off[0].as_str()));
    assert!(found.reset.is_empty());
}

#[tokio::test]
async fn resets_the_settings_of_the_mod_that_the_crash_names() {
    let found = run(|game| {
        let old = fs::read_to_string(game.join("config/c-client.toml")).ok();
        (old.as_deref() == Some("mine")).then(|| "Mixin apply for mod c failed".to_owned())
    })
    .await;
    assert_eq!(found.reset, ["config/c-client.toml"]);
    assert!(found.off.is_empty(), "the mod itself stays");
}

#[tokio::test]
async fn finds_a_settings_file_that_nothing_points_at() {
    let found = run(|game| has(game, "config/other.txt").then(|| "boom".to_owned())).await;
    assert_eq!(found.reset, ["config/other.txt"]);
    assert_eq!(found.report.settings, ["config/other.txt"]);
    assert!(found.off.is_empty());
}

#[tokio::test]
async fn gives_up_when_it_is_not_the_pack() {
    let found = run(|_| Some("java.lang.Error: the graphics card".into())).await;
    assert_eq!(found.report.outcome, TestOutcome::Crashes);
    assert!(found.report.details.contains("graphics card"));
    assert!(found.off.is_empty() && found.reset.is_empty());
}

/// Runs the search over many mods and says what it found and in how many starts.
async fn among(
    mods: &[(String, Value)],
    crashes: impl Fn(&Path) -> Option<String> + Send + Sync,
) -> (Found, usize) {
    let (dir, pack) = game_with(mods);
    let starts = std::sync::atomic::AtomicUsize::new(0);
    let mut fake = Fake {
        crashes: |game: &Path| {
            starts.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            crashes(game)
        },
    };
    let (game, aside) = (dir.path().join("files"), dir.path().join("aside"));
    let found = search(&mut fake, &game, &aside, &pack, &|_| {})
        .await
        .unwrap();
    (found, starts.into_inner())
}

fn many(count: usize) -> Vec<(String, Value)> {
    (0..count)
        .map(|i| (format!("mod{i:03}"), json!({})))
        .collect()
}

#[tokio::test]
async fn finds_one_mod_among_three_hundred() {
    for culprit in [0, 137, 299] {
        let jar = format!("mods/mod{culprit:03}.jar");
        let (found, starts) = among(&many(300), |game| {
            has(game, &jar).then(|| "boom".to_owned())
        })
        .await;
        assert_eq!(found.off, std::slice::from_ref(&jar));
        assert!(starts <= 16, "{starts} starts");
    }
}

#[tokio::test]
async fn finds_a_clash_among_a_large_pack() {
    let both = |game: &Path| {
        (has(game, "mods/mod011.jar") && has(game, "mods/mod200.jar")).then(|| "boom".to_owned())
    };
    let (found, starts) = among(&many(250), both).await;
    assert_eq!(found.report.outcome, TestOutcome::StartsWithChanges);
    assert_eq!(found.off.len(), 1, "{:?}", found.off);
    assert!(starts <= 24, "{starts} starts");
}

#[tokio::test]
async fn switches_off_several_broken_mods_that_the_crashes_name_in_turn() {
    let (found, starts) = among(&many(100), |game| {
        [11, 40, 77]
            .into_iter()
            .find(|i| has(game, &format!("mods/mod{i:03}.jar")))
            .map(|i| format!("Mixin apply for mod mod{i:03} failed"))
    })
    .await;
    assert_eq!(found.report.outcome, TestOutcome::StartsWithChanges);
    assert_eq!(
        found.off,
        ["mods/mod011.jar", "mods/mod040.jar", "mods/mod077.jar"]
    );
    assert!(starts <= 8, "{starts} starts");
}

#[tokio::test]
async fn says_which_mods_the_crashes_named_when_nothing_helps() {
    let (found, starts) = among(&many(20), |game| {
        let first = has(game, "mods/mod004.jar");
        let named = if first { 4 } else { 12 };
        Some(format!(
            "[12:00:00] [main/ERROR]: Mixin apply for mod mod{named:03} failed: java.lang.Exception"
        ))
    })
    .await;
    assert_eq!(found.report.outcome, TestOutcome::Crashes);
    assert_eq!(found.report.tried, starts);
    let titles: Vec<&str> = found.report.broke.iter().map(|b| &*b.title).collect();
    assert_eq!(titles, ["MOD004", "MOD012"]);
    assert!(
        found.report.broke[0]
            .reason
            .starts_with("Mixin apply for mod mod004")
    );
}

#[tokio::test]
async fn switches_a_mod_back_on_when_it_did_not_matter() {
    // The first crash names one that is only a bystander.
    let (found, _) = among(&many(20), |game| {
        has(game, "mods/mod009.jar").then(|| {
            let named = if has(game, "mods/mod002.jar") { 2 } else { 9 };
            format!("Mixin apply for mod mod{named:03} failed")
        })
    })
    .await;
    assert_eq!(found.off, ["mods/mod009.jar"]);
}

#[tokio::test]
async fn switches_off_what_needs_the_culprit_too() {
    let mut mods = many(10);
    mods[7].1 = json!({ "depends": { "mod003": "*" } });
    let (found, _) = among(&mods, |game| {
        // Without its library, the one that needs it would stop the game as well.
        let alone = has(game, "mods/mod007.jar") && !has(game, "mods/mod003.jar");
        (alone || has(game, "mods/mod003.jar")).then(|| "boom".to_owned())
    })
    .await;
    assert_eq!(found.off, ["mods/mod003.jar", "mods/mod007.jar"]);
}

#[tokio::test]
async fn finds_two_mods_that_each_crash_on_their_own() {
    let (found, _) = among(&many(40), |game| {
        (has(game, "mods/mod005.jar") || has(game, "mods/mod031.jar")).then(|| "boom".to_owned())
    })
    .await;
    let mut off = found.off;
    off.sort();
    assert_eq!(off, ["mods/mod005.jar", "mods/mod031.jar"]);
}

#[tokio::test]
async fn says_unclear_when_the_game_never_gets_there() {
    struct Stuck;
    impl Starter for Stuck {
        async fn start(&mut self, _: &Path) -> Result<Went> {
            Ok(Went::Stuck)
        }
    }
    let (dir, pack) = game();
    let (files, aside) = (dir.path().join("files"), dir.path().join("aside"));
    let found = search(&mut Stuck, &files, &aside, &pack, &|_| {})
        .await
        .unwrap();
    assert_eq!(found.report.outcome, TestOutcome::Unclear);
    assert!(found.off.is_empty() && found.reset.is_empty());
}

#[tokio::test]
async fn watches_a_game_for_how_it_goes() {
    let went = |log: &'static str, open: bool, report: bool| async move {
        let dir = tempfile::tempdir().unwrap();
        let since = SystemTime::now() - Duration::from_secs(5);
        fs::create_dir_all(dir.path().join("logs")).unwrap();
        fs::write(dir.path().join("logs/latest.log"), log).unwrap();
        if report {
            fs::create_dir_all(dir.path().join("crash-reports")).unwrap();
            let text = "Description: Rendering overlay\nboom";
            fs::write(dir.path().join("crash-reports/crash-1.txt"), text).unwrap();
        }
        watch(dir.path(), since, || open).await.unwrap()
    };
    let menu = went("Sound engine started", true, false).await;
    assert_eq!(menu, Went::Started);
    let reported = went("Loading", true, true).await;
    assert!(matches!(reported, Went::Crashed(text) if text.starts_with("Description:")));
    let closed = went("Loading", false, false).await;
    assert!(matches!(closed, Went::Crashed(_)));
}

#[test]
fn makes_the_test_game_quiet_and_keeps_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("options.txt");
    fs::write(&file, "soundCategory_master:1.0\nfov:0.5\n").unwrap();
    quiet_options(dir.path()).unwrap();
    let text = fs::read_to_string(file).unwrap();
    assert!(
        text.starts_with("fov:0.5\nsoundCategory_master:0.0\n"),
        "{text}"
    );
}

/// One real test start: `PACKYARD_MOVE` says which pack and where it goes, as in
/// `fabric 1.21.1 1.21.4 sodium,lithium` or `modpack:fabulously-optimized 1.21.1`.
/// `PACKYARD_BREAK` is `path=text`, a settings file to write first. Everything is
/// kept in `PACKYARD_WORK`, so that a next run downloads less.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the internet and a screen"]
async fn live_test_a_move() {
    let (Ok(wanted), Ok(work)) = (
        std::env::var("PACKYARD_MOVE"),
        std::env::var("PACKYARD_WORK"),
    ) else {
        return;
    };
    let work = std::path::PathBuf::from(work);
    let store = crate::Store::open(work.join("packs")).unwrap();
    let api = crate::Api::new(crate::Endpoints::default()).unwrap();
    let quiet = |_: usize, _: usize| {};
    let wanted: Vec<&str> = wanted.split(' ').collect();
    let (mut pack, to) = match wanted[0].strip_prefix("modpack:") {
        Some(project) => {
            let pack = store
                .install_modpack(&api, project, wanted.get(2).copied(), &quiet)
                .await
                .unwrap();
            (pack, wanted[1])
        }
        None => {
            let loader: Loader = serde_json::from_value(json!(wanted[0])).unwrap();
            let pack = store.create(&api, "Move", wanted[1], loader, None).await;
            let pack = pack.unwrap();
            for project in wanted
                .get(3)
                .unwrap_or(&"")
                .split(',')
                .filter(|p| !p.is_empty())
            {
                let kind = match project.split_once(':') {
                    Some(("pack", project)) => (crate::Kind::ResourcePack, project),
                    Some(("shader", project)) => (crate::Kind::Shader, project),
                    _ => (crate::Kind::Mod, project),
                };
                let added = store
                    .add(&api, &pack.id, kind.0, kind.1, false, &quiet)
                    .await;
                added.unwrap();
            }
            (pack, wanted[2])
        }
    };
    pack = store.get(&pack.id).unwrap();
    println!(
        "{} files on {} {}",
        pack.files.len(),
        pack.minecraft,
        pack.loader_version
    );
    let broken = std::env::var("PACKYARD_BREAK").unwrap_or_default();
    if let Some((path, text)) = broken.split_once('=') {
        let file = store.game_folder(&pack.id).unwrap().join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    // A mod that was put there by hand, and stops the game as it starts.
    if std::env::var_os("PACKYARD_BROKEN_MOD").is_some() {
        let info = json!({ "schemaVersion": 1, "id": "broken", "version": "1",
            "entrypoints": { "client": ["no.such.Class"] } });
        let jar = jar(&[("fabric.mod.json", info.to_string().as_bytes())]);
        let mods = store.game_folder(&pack.id).unwrap().join("mods");
        fs::create_dir_all(&mods).unwrap();
        fs::write(mods.join("broken.jar"), jar).unwrap();
    }
    // Another mod loader, if the move changes that too.
    let loader = std::env::var("PACKYARD_TO_LOADER");
    let loader = loader.map_or(pack.loader, |l| serde_json::from_value(json!(l)).unwrap());
    let report = store
        .check_move(
            &api,
            &pack.id,
            (to, loader),
            None,
            Default::default(),
            &quiet,
        )
        .await
        .unwrap();
    for m in report.mods.iter().chain(&report.packs) {
        if m.fate != crate::Fate::Works {
            println!("{:?} {}: {:?}", m.fate, m.title, m.reasons);
        }
    }
    let folder = work.join(".minecraft");
    let java = std::env::var_os("JAVA_HOME").map(Into::into);
    let launcher = Launcher::with_java_at(folder, java);
    let say = |text: String| println!("{:?} {text}", Instant::now());
    let turn = Mutex::new(());
    let begun = Instant::now();
    let test = store
        .test_move(&api, &pack.id, (to, loader), &launcher, &turn, &say, &quiet)
        .await
        .unwrap();
    println!("RESULT after {}s: {test:?}", begun.elapsed().as_secs());
}
