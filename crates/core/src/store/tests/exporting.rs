use super::*;
use crate::{Extra, LaunchOptions, store::origin::Known};

fn write(w: &World, pack: &Pack, files: &[(&str, &str)]) {
    for (at, body) in files {
        let file = w.file(pack, at);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, body).unwrap();
    }
}

/// What a pack file puts in the game folder.
fn inside(file: &Path) -> Vec<String> {
    let mut zip = zip::ZipArchive::new(fs::File::open(file).unwrap()).unwrap();
    let mut names = Vec::new();
    for i in 0..zip.len() {
        let entry = zip.by_index(i).unwrap();
        let name = entry.name().unwrap().into_owned();
        names.extend(name.strip_prefix("overrides/").map(str::to_owned));
    }
    names.sort();
    names
}

async fn knows_nothing(w: &World) {
    Mock::given(method("POST"))
        .and(path("/version_files"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(&w.server)
        .await;
    w.titles(&[]).await;
}

#[tokio::test]
async fn private_files_only_go_in_when_the_player_says_so() {
    let w = World::new().await;
    knows_nothing(&w).await;
    let pack = w.pack().await;
    write(
        &w,
        &pack,
        &[
            ("config/a.toml", "x = 1"),
            ("options.txt", "fov:1\nlastServer:play.example.com\n"),
            ("patchouli_books/guide/book.json", "{}"),
            ("saves/World/level.dat", "world"),
            ("saves/World/session.lock", "locked"),
            ("servers.dat", "servers"),
            ("journeymap/data/play.example.com/map.png", "map"),
            ("logs/latest.log", "log"),
            ("usercache.json", "[]"),
            ("launcher_accounts.json", "secret"),
        ],
    );
    fs::create_dir(w.file(&pack, "empty")).unwrap();
    let extra = |name: &str, included| Extra {
        name: name.into(),
        included,
    };
    assert_eq!(
        w.store.extras(&pack.id).unwrap(),
        [
            extra("options.txt", true),
            extra("patchouli_books", true),
            extra("journeymap", false),
            extra("saves", false),
            extra("servers.dat", false),
        ]
    );

    let out = w.dir.path().join("out.mrpack");
    w.store.export(&w.api, &pack.id, &out).unwrap();
    let usual = [
        "config/a.toml",
        "options.txt",
        "patchouli_books/guide/book.json",
    ];
    assert_eq!(inside(&out), usual);
    let copy = w.store.import(&w.api, &out, &quiet).await.unwrap();
    let options = fs::read_to_string(w.file(&copy, "options.txt")).unwrap();
    assert_eq!(options, "fov:1\n", "without the last server");

    let out = w.dir.path().join("out.zip");
    let left_out = w.store.export_curseforge(&w.api, &pack.id, &out).await;
    assert!(left_out.unwrap().is_empty());
    assert_eq!(inside(&out), usual);

    let chosen = ["saves".to_owned()];
    w.store
        .export_with(&w.api, &pack.id, Some(&chosen), &out)
        .unwrap();
    assert_eq!(inside(&out), ["config/a.toml", "saves/World/level.dat"]);

    for wrong in ["logs", "../pack.json", "launcher_accounts.json", "gone"] {
        let chosen = [wrong.to_owned()];
        let result = w.store.export_with(&w.api, &pack.id, Some(&chosen), &out);
        assert!(result.is_err(), "{wrong}");
    }
}

#[tokio::test]
async fn packs_in_extra_folders_stay_out_of_curseforge_files() {
    let w = World::new().await;
    knows_nothing(&w).await;
    let pack = w.pack().await;
    write(
        &w,
        &pack,
        &[
            ("global_packs/theirs.zip", "?"),
            ("global_packs/order.json", "[]"),
        ],
    );
    let out = w.dir.path().join("out.zip");
    let left_out = w.store.export_curseforge(&w.api, &pack.id, &out).await;
    assert_eq!(left_out.unwrap(), ["global_packs/theirs.zip"]);
    assert_eq!(inside(&out), ["global_packs/order.json"]);
}

/// Everything in a zip, with changes to the text that says what the pack is.
fn rezip(w: &World, file: &Path, change: impl Fn(&mut Value)) -> PathBuf {
    let mut zip = zip::ZipArchive::new(fs::File::open(file).unwrap()).unwrap();
    let mut all = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).unwrap();
        let name = entry.name().unwrap().into_owned();
        let mut body = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut body).unwrap();
        if name == "packyard/pack.json" {
            let mut about = serde_json::from_slice(&body).unwrap();
            change(&mut about);
            body = about.to_string().into_bytes();
        }
        all.push((name, body));
    }
    let all: Vec<(&str, &[u8])> = all.iter().map(|(n, b)| (n.as_str(), &b[..])).collect();
    w.zip_of("changed.zip", &all)
}

#[tokio::test]
async fn a_plain_zip_brings_everything_back() {
    let w = World::new().await;
    knows_nothing(&w).await;
    let mut pack = w.pack().await;
    write(
        &w,
        &pack,
        &[
            ("mods/a.jar", "a"),
            ("mods/off.jar.disabled", "off"),
            ("config/a.toml", "x = 1"),
            ("options.txt", "fov:1\nlastServer:play.example.com\n"),
            ("saves/World/level.dat", "world"),
            ("logs/latest.log", "log"),
            ("packyard/pack.json", "from an older zip"),
        ],
    );
    let folder = w.dir.path().join("packs").join(&pack.id);
    crate::content::list_rest(&w.api, &mut pack.files, &folder.join("files"), pack.loader)
        .await
        .unwrap();
    assert_eq!(pack.files.len(), 2);
    pack.files[0].pinned = true;
    pack.files[1].automatic = true;
    let source = Source::Modrinth {
        project: "p".into(),
        version: "v".into(),
    };
    pack.origin = Some(
        Origin::save(&folder, source.clone(), Known::default())
            .await
            .unwrap(),
    );
    write_pack(&folder, &pack).unwrap();
    let own = crate::PackSettings {
        memory: Some(Some(1)),
        java_args: Some("-Da=secret".into()),
        java: Some("java.exe".into()),
        ..Default::default()
    };
    w.store.save_settings(&pack.id, &own).unwrap();
    fs::write(folder.join("picture.jpg"), b"\xff\xd8\xffpicture").unwrap();
    fs::write(folder.join("icon.png"), b"\x89PNG\r\n\x1a\nicon").unwrap();

    let out = w.dir.path().join("out.zip");
    let left_out = w.store.export_zip(&pack.id, None, &out).unwrap();
    assert!(left_out.is_empty());
    let mut zip = zip::ZipArchive::new(fs::File::open(&out).unwrap()).unwrap();
    let mut names = Vec::new();
    for i in 0..zip.len() {
        names.push(zip.by_index(i).unwrap().name().unwrap().into_owned());
    }
    names.sort();
    assert_eq!(
        names,
        [
            "config/a.toml",
            "mods/a.jar",
            "mods/off.jar.disabled",
            "options.txt",
            "packyard/icon.png",
            "packyard/pack.json",
            "packyard/picture.jpg",
        ]
    );
    let mut about = String::new();
    let mut entry = zip.by_name("packyard/pack.json").unwrap();
    std::io::Read::read_to_string(&mut entry, &mut about).unwrap();
    for private in ["secret", "java.exe", pack.id.as_str()] {
        assert!(!about.contains(private), "{private}");
    }

    let copy = w.store.import(&w.api, &out, &quiet).await.unwrap();
    let origin = copy.origin.clone().unwrap();
    assert_eq!(origin.source, source);
    let same = Pack {
        id: copy.id.clone(),
        origin: copy.origin.clone(),
        ..pack.clone()
    };
    assert_eq!(copy, same);
    let made = w.dir.path().join("packs").join(&copy.id);
    assert_eq!(
        origin.files(&made),
        pack.origin.as_ref().unwrap().files(&folder)
    );
    assert!(!made.join("files").join("packyard").exists());
    assert_eq!(
        w.store.picture(&copy.id).unwrap(),
        w.store.picture(&pack.id).unwrap()
    );
    let settings = w.store.settings(&copy.id).unwrap().own;
    assert_eq!(settings.memory, Some(Some(1)));
    assert_eq!((settings.java, settings.java_args), (None, None));

    // One that asks for more than any PC has, and wants to run something.
    let greedy = rezip(&w, &out, |about| {
        about["memory"] = json!(100_000);
        about["java_args"] = json!("-javaagent:mods/a.jar");
        about["follows"][1]["../../evil"] = json!("x");
    });
    let copy = w.store.import(&w.api, &greedy, &quiet).await.unwrap();
    let settings = w.store.settings(&copy.id).unwrap().own;
    assert_eq!(settings, crate::PackSettings::default());
    let made = w.dir.path().join("packs").join(&copy.id);
    let record = copy.origin.unwrap().files(&made).unwrap();
    assert!(!record.contains_key("../../evil"));

    let newer = rezip(&w, &out, |about| {
        *about = json!({ "format": 99, "loader": "something new" });
    });
    let error = w.store.import(&w.api, &newer, &quiet).await.unwrap_err();
    assert!(error.to_string().contains("newer Packyard"), "{error}");
    w.assert_tidy();
}

#[tokio::test]
async fn a_plain_zip_says_what_the_pack_itself_lacks() {
    let w = World::new().await;
    knows_nothing(&w).await;
    let mut pack = w.pack().await;
    write(&w, &pack, &[("mods/a.jar", "a")]);
    let folder = w.dir.path().join("packs").join(&pack.id);
    crate::content::list_rest(&w.api, &mut pack.files, &folder.join("files"), pack.loader)
        .await
        .unwrap();
    write_pack(&folder, &pack).unwrap();
    fs::remove_file(w.file(&pack, "mods/a.jar")).unwrap();
    let out = w.dir.path().join("out.zip");
    assert_eq!(w.store.export_zip(&pack.id, None, &out).unwrap(), ["a.jar"]);
}

#[tokio::test]
async fn a_pack_without_a_mod_loader_works_everywhere() {
    let w = World::new().await;
    knows_nothing(&w).await;
    let made = w
        .store
        .create(&w.api, "Plain", "1.21.1", Loader::Vanilla, None);
    let pack = made.await.unwrap();
    write(&w, &pack, &[("options.txt", "fov:1")]);
    let is_same = |copy: &Pack| {
        assert_eq!(
            (copy.minecraft.as_str(), copy.loader),
            ("1.21.1", Loader::Vanilla)
        );
        assert_eq!(copy.loader_version, "");
        assert_eq!(w.store.get(&copy.id).unwrap(), *copy);
    };
    is_same(&pack);

    let out = w.dir.path().join("out.mrpack");
    w.store.export(&w.api, &pack.id, &out).unwrap();
    is_same(&w.store.import(&w.api, &out, &quiet).await.unwrap());
    w.store
        .export_curseforge(&w.api, &pack.id, &out)
        .await
        .unwrap();
    is_same(&w.store.import(&w.api, &out, &quiet).await.unwrap());
    let shared = w.store.share(&w.api, &pack.id).await.unwrap();
    let copy = w.store.install_shared(&w.api, &shared.code, &quiet).await;
    is_same(&copy.unwrap());
    let prism = json!({ "components": [
        { "uid": "org.lwjgl3", "version": "3.3.3" },
        { "uid": "net.minecraft", "version": "1.21.1" },
    ]});
    let file = w.zip_of("p.zip", &[("mmc-pack.json", prism.to_string().as_bytes())]);
    is_same(&w.store.import(&w.api, &file, &quiet).await.unwrap());

    let report = w.store.check_updates(&w.api, &pack.id, &quiet).await;
    assert!(report.unwrap().updates.is_empty());

    let folder = w.dir.path().join(".minecraft");
    fs::create_dir(&folder).unwrap();
    let list = folder.join("launcher_profiles.json");
    fs::write(&list, r#"{"profiles":{}}"#).unwrap();
    let game = w.store.game_folder(&pack.id).unwrap();
    let launcher = Launcher::at(folder, true);
    launcher
        .add(&w.api, &pack, &game, &LaunchOptions::default())
        .await
        .unwrap();
    let list: Value = serde_json::from_slice(&fs::read(list).unwrap()).unwrap();
    let entry = &list["profiles"][format!("modwright-{}", pack.id)];
    assert_eq!(entry["lastVersionId"], "1.21.1");
}

#[tokio::test]
async fn a_pack_with_an_unknown_loader_is_refused() {
    let w = World::new().await;
    let mut index = w.index(json!([]));
    index["dependencies"] = json!({ "minecraft": "1.21.1", "liteloader": "1" });
    let file = w.zip(&index, &[]);
    let error = w.store.import(&w.api, &file, &quiet).await.unwrap_err();
    assert!(error.to_string().contains("mod loader"), "{error}");
}

#[tokio::test]
async fn only_offers_loaders_that_exist() {
    let w = World::new().await;
    // What Fabric's server answers for a version it doesn't have.
    Mock::given(path("/versions/loader/1.8.9"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!([])))
        .mount(&w.server)
        .await;
    w.get(
        "/versions/releases/net/neoforged/neoforge",
        json!({ "versions": ["21.1.77"] }),
    )
    .await;
    w.get(
        "/forge/promotions_slim.json",
        json!({ "promos": { "1.8.9-latest": "11.15.1.2318" } }),
    )
    .await;
    assert_eq!(w.api.available_loaders("1.8.9").await, [Loader::Forge]);
    assert_eq!(
        w.api.available_loaders("1.21.1").await,
        [Loader::Fabric, Loader::NeoForge]
    );
}

#[tokio::test]
async fn still_offers_a_loader_whose_server_is_down() {
    let w = World::new().await;
    w.get("/forge/promotions_slim.json", json!({ "promos": {} }))
        .await;
    Mock::given(path("/versions/releases/net/neoforged/neoforge"))
        .respond_with(ResponseTemplate::new(400))
        .mount(&w.server)
        .await;
    assert_eq!(
        w.api.available_loaders("1.21.1").await,
        [Loader::Fabric, Loader::NeoForge]
    );
    // It was never made for these.
    for minecraft in ["1.12.2", "1.20"] {
        let found = w.api.available_loaders(minecraft).await;
        assert!(!found.contains(&Loader::NeoForge), "{minecraft}");
    }
}

#[tokio::test]
#[ignore = "needs the internet"]
async fn live_available_loaders() {
    let api = Api::new(Endpoints::default()).unwrap();
    for (minecraft, expected) in [
        ("1.21.1", Loader::ALL.to_vec()),
        ("1.12.2", vec![Loader::Forge]),
        ("1.0", vec![]),
    ] {
        let found = api.available_loaders(minecraft).await;
        assert_eq!(found, expected, "{minecraft}");
    }
}
