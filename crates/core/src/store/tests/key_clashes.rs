//! Keys that more than one mod uses.

use super::*;

const OPTIONS: &str = "version:3955\r\nfov:0.5\r\nkey_key.inventory:key.keyboard.e\r\nkey_key.map.open:key.keyboard.m\r\nkey_key.radio.mute:key.keyboard.m\r\nkey_key.radio.talk:key.keyboard.e\r\nkey_key.map.zoom:key.keyboard.z\r\nkey_key.map.pin:key.keyboard.z\r\nkey_key.radio.off:key.keyboard.unknown\r\nkey_key.map.off:key.keyboard.unknown\r\nkey_key.radio.list:key.keyboard.m:CONTROL\r\n";

fn jar(texts: Value) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("assets/x/lang/en_us.json", options).unwrap();
    zip.write_all(texts.to_string().as_bytes()).unwrap();
    zip.finish().unwrap().into_inner()
}

#[tokio::test]
async fn finds_and_changes_keys_that_two_mods_use() {
    let w = World::new().await;
    let pack = w.pack().await;
    assert!(
        w.store.keys(&pack.id).unwrap().used.is_empty(),
        "not played yet"
    );
    w.write(&pack, "options.txt", OPTIONS);
    let map = json!({ "key.map.open": "Open map", "key.map.zoom": "Zoom", "key.map.pin": "Pin" });
    w.write(&pack, "mods/map.jar", jar(map));
    w.write(&pack, "mods/broken.jar", "not a zip");
    assert!(w.store.keys(&pack.id).unwrap().clashes.is_empty());
    let radio = json!({ "key.radio.mute": "Mute", "key.radio.talk": "Talk", "other": 1 });
    w.write(&pack, "mods/radio.jar", jar(radio));

    // Not Z, which one mod uses twice, nor E, which the game itself uses.
    let keys = w.store.keys(&pack.id).unwrap();
    assert_eq!(keys.clashes.len(), 1, "{keys:?}");
    let clash = &keys.clashes[0];
    assert_eq!(clash.key, "key.keyboard.m");
    let uses: Vec<_> = clash.uses.iter().map(|u| (&*u.name, &*u.title)).collect();
    assert_eq!(uses, [("Open map", "map"), ("Mute", "radio")]);
    let used: Vec<_> = keys.used.iter().map(String::as_str).collect();
    assert_eq!(used, ["key.keyboard.e", "key.keyboard.m", "key.keyboard.z"]);

    let change = |from: &str, to: &str| w.store.change_key(&pack.id, "key.radio.mute", from, to);
    assert!(
        change("key.keyboard.x", "key.keyboard.k").is_err(),
        "changed since"
    );
    for odd in [
        "key.keyboard.k\nfov:1",
        "key.keyboard.",
        "k",
        "key.keyboard.nothing",
    ] {
        assert!(change("key.keyboard.m", odd).is_err(), "{odd}");
    }
    let keys = change("key.keyboard.m", "key.keyboard.page.up").unwrap();
    assert!(keys.clashes.is_empty());
    let text = fs::read_to_string(w.file(&pack, "options.txt")).unwrap();
    let expected = OPTIONS.replace("mute:key.keyboard.m", "mute:key.keyboard.page.up");
    assert_eq!(text, expected, "nothing else changes");
}
