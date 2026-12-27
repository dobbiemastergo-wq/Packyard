use std::{fs, io::Read};

use super::*;

#[tokio::test]
async fn holds_what_a_helper_needs_and_nothing_private() {
    let w = World::new().await;
    let pack = w.pack_for(Loader::Fabric).await;
    let game = w.store.game_folder(&pack.id).unwrap();
    fs::create_dir_all(game.join("logs")).unwrap();
    fs::create_dir_all(game.join("mods")).unwrap();
    fs::write(game.join("mods/own.jar"), "").unwrap();
    fs::write(
        game.join("options.txt"),
        "fov:0.5\nlastServer:home.example.org\n",
    )
    .unwrap();
    let log = "Loading\n--accessToken eyJabcdefgh.secret\n";
    fs::write(game.join("logs/latest.log"), log).unwrap();
    fs::write(game.join("launcher_accounts.json"), "secret").unwrap();

    let to = game.join("help.zip");
    w.store.help_file(&pack.id, "1.0.0", &to).unwrap();

    let mut zip = zip::ZipArchive::new(fs::File::open(&to).unwrap()).unwrap();
    let mut read = |name: &str| {
        let mut text = String::new();
        zip.by_name(name)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        text
    };
    let about = read("pack.txt");
    assert!(about.contains("Packyard: 1.0.0") && about.contains("- own.jar"));
    assert_eq!(read("options.txt"), "fov:0.5");
    let log = read("latest.log");
    assert!(log.contains("Loading") && !log.contains("secret"), "{log}");
    assert_eq!(zip.len(), 3);
}
