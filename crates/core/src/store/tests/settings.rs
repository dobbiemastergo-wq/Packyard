use super::*;
use crate::{Cover, Defaults, PackSettings, Window};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nicon";
const JPEG: &[u8] = b"\xff\xd8\xffpicture";

fn base64(bytes: &[u8]) -> String {
    use base64::{Engine, prelude::BASE64_STANDARD};
    BASE64_STANDARD.encode(bytes)
}

fn own(value: Value) -> PackSettings {
    serde_json::from_value(value).unwrap()
}

#[tokio::test]
async fn settings_reach_the_official_launcher() {
    let w = World::new().await;
    let pack = w.pack().await;
    let game = w.store.game_folder(&pack.id).unwrap();
    w.get(
        "/versions/loader/1.21.1/0.16.14/profile/json",
        json!({ "id": "fabric", "inheritsFrom": "1.21.1" }),
    )
    .await;
    let folder = w.dir.path().join(".minecraft");
    fs::create_dir(&folder).unwrap();
    let list = folder.join("launcher_profiles.json");
    let key = format!("modwright-{}", pack.id);
    // The player changed this pack in the launcher itself.
    let theirs = json!({ "javaArgs": "-Xmx9G", "javaDir": "mine", "icon": "Grass" });
    fs::write(&list, json!({ "profiles": { &key: theirs } }).to_string()).unwrap();
    let launcher = Launcher::at(folder, true);
    let play = async || -> Result<Value> {
        let options = w.store.launch_options(&pack.id)?;
        launcher.add(&w.api, &pack, &game, &options).await?;
        let all: Value = serde_json::from_slice(&fs::read(&list)?)?;
        Ok(all["profiles"][&key].clone())
    };

    let entry = play().await.unwrap();
    assert_eq!(entry["javaArgs"], "-Xmx9G");
    assert_eq!(entry["javaDir"], "mine");
    assert_eq!(entry["icon"], "Grass");

    // What Packyard chose itself is chosen again, because the pack may have grown.
    let mut earlier = theirs.clone();
    earlier["javaArgs"] = json!("-Xmx1G -XX:+UseG1GC");
    fs::write(&list, json!({ "profiles": { &key: earlier } }).to_string()).unwrap();
    let entry = play().await.unwrap();
    let suggested = w.store.settings(&pack.id).unwrap().suggested;
    let automatic = format!("-Xmx{suggested}G -XX:+UseG1GC");
    assert_eq!(entry["javaArgs"], automatic);
    assert_eq!(entry["icon"], "Grass");

    let defaults = Defaults {
        memory: Some(5),
        window: Some(Window {
            width: 1600,
            height: 900,
        }),
        java_args: "-Da=b".into(),
        windows_chooses_card: false,
        official_launcher: false,
    };
    w.store.save_defaults(&defaults).unwrap();
    assert_eq!(fs::read_dir(w.dir.path().join("packs")).unwrap().count(), 1);
    let entry = play().await.unwrap();
    assert_eq!(entry["javaArgs"], "-Xmx5G -XX:+UseG1GC -Da=b");
    assert_eq!(entry["resolution"], json!({ "width": 1600, "height": 900 }));
    assert!(entry.get("javaDir").is_none());

    let java = w.dir.path().join("javaw.exe");
    fs::write(&java, "").unwrap();
    let settings = own(json!({ "memory": 7, "window": null, "java": java }));
    w.store.save_settings(&pack.id, &settings).unwrap();
    w.store
        .set_picture(&pack.id, &base64(JPEG), &base64(PNG))
        .unwrap();
    let entry = play().await.unwrap();
    assert_eq!(entry["javaArgs"], "-Xmx7G -XX:+UseG1GC -Da=b");
    assert!(entry.get("resolution").is_none());
    assert_eq!(entry["javaDir"], json!(java));
    let icon = format!("data:image/png;base64,{}", base64(PNG));
    assert_eq!(entry["icon"], icon);

    w.store.remove_picture(&pack.id).unwrap();
    assert_ne!(play().await.unwrap()["icon"], icon);

    fs::remove_file(&java).unwrap();
    let error = play().await.unwrap_err().to_string();
    assert!(error.contains("Java this pack uses is gone"), "{error}");
}

#[tokio::test]
async fn keeps_settings_apart_from_the_pack_itself() {
    let w = World::new().await;
    let pack = w.pack().await;
    let folder = w.dir.path().join("packs").join(&pack.id);
    fs::create_dir_all(folder.join("files/mods")).unwrap();
    for name in ["a.jar", "b.jar", "notes.txt"] {
        fs::write(folder.join("files/mods").join(name), "").unwrap();
    }
    let page = w.store.settings(&pack.id).unwrap();
    assert_eq!((page.mods, page.java_needed), (2, 21));
    assert_eq!(page.own, PackSettings::default());

    let settings = own(json!({ "memory": 6 }));
    w.store.save_settings(&pack.id, &settings).unwrap();
    assert_eq!(w.store.settings(&pack.id).unwrap().own, settings);
    let bad = own(json!({ "window": { "width": 1, "height": 1 } }));
    assert!(w.store.save_settings(&pack.id, &bad).is_err());
    assert_eq!(w.store.settings(&pack.id).unwrap().own, settings);

    // Going back to a backup undoes changes to the mods, not to the name.
    let backup = w.store.back_up(&pack.id).unwrap();
    let renamed = w.store.rename(&pack.id, " New name ").unwrap();
    assert_eq!(renamed.name, "New name");
    let restored = w.store.restore(&pack.id, &backup.id, false).unwrap();
    assert_eq!(restored.name, "New name");
    assert_eq!(w.store.settings(&pack.id).unwrap().own, settings);
    assert!(w.store.rename(&pack.id, "  ").is_err());

    assert_eq!(w.store.picture(&pack.id).unwrap(), None);
    assert!(w.store.set_picture(&pack.id, "junk", "junk").is_err());
    let (picture, icon) = (base64(JPEG), base64(PNG));
    w.store.set_picture(&pack.id, &picture, &icon).unwrap();
    assert_eq!(w.store.picture(&pack.id).unwrap(), Some(picture));
    assert_eq!(w.store.list().unwrap().packs.len(), 1);

    // A landscape and a picture replace each other.
    let cover = Cover {
        look: "desert".into(),
        seed: 3,
    };
    assert_eq!(w.store.cover(&pack.id).unwrap(), None);
    w.store.set_cover(&pack.id, &cover, &icon).unwrap();
    assert_eq!(w.store.cover(&pack.id).unwrap(), Some(cover.clone()));
    assert_eq!(w.store.picture(&pack.id).unwrap(), None);
    w.store.set_picture(&pack.id, &base64(JPEG), &icon).unwrap();
    assert_eq!(w.store.cover(&pack.id).unwrap(), None);
    w.store.set_cover(&pack.id, &cover, &icon).unwrap();
    w.store.remove_picture(&pack.id).unwrap();
    assert_eq!(w.store.cover(&pack.id).unwrap(), None);
    assert!(!folder.join("icon.png").exists());
}
