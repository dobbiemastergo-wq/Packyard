//! Sharing between versions of Minecraft, and after a change of version.

use super::*;
use crate::SharingChoices;

const NEW: &str = "version:3955\nfov:0.5\nlang:nl_nl\nao:true\nkey_key.jump:key.keyboard.j\n";
const OLD: &str = "version:512\nfov:0.0\nlang:en_US\nao:2\nkey_key.jump:57\n";

fn on() -> SharingChoices {
    SharingChoices {
        options: true,
        ..SharingChoices::default()
    }
}

#[tokio::test]
async fn each_version_gets_what_it_can_read() {
    let w = World::new().await;
    let (new, old) = (w.pack().await, w.pack().await);
    let options = |pack: &Pack| fs::read_to_string(w.file(pack, "options.txt")).unwrap();
    w.write(&new, "options.txt", NEW);
    w.write(&old, "options.txt", OLD);
    w.store.choose_sharing(on(), Some(&new.id)).unwrap();
    assert_eq!(
        options(&old),
        "version:512\nfov:0.5\nlang:nl_NL\nao:2\nkey_key.jump:57\n"
    );

    // A change in the old one comes along, in the newer form.
    w.write(
        &old,
        "options.txt",
        options(&old)
            .replace("nl_NL", "de_DE")
            .replace("ao:2", "ao:0"),
    );
    w.store.share_settings().unwrap();
    assert!(options(&new).contains("lang:de_de\nao:true\n"));
}

#[tokio::test]
async fn keys_do_not_start_from_a_game_that_numbers_them() {
    let w = World::new().await;
    let (old, new) = (w.pack().await, w.pack().await);
    w.write(&old, "options.txt", OLD);
    w.write(&new, "options.txt", NEW);
    assert_eq!(w.store.sharing_offer().unwrap()[0], new.id);
    w.store.choose_sharing(on(), Some(&old.id)).unwrap();
    // The keys then come from a pack that names them.
    let other = w.pack().await;
    w.write(
        &other,
        "options.txt",
        "version:3955\nkey_key.jump:key.keyboard.space\n",
    );
    w.store.share_settings().unwrap();
    let text = fs::read_to_string(w.file(&other, "options.txt")).unwrap();
    assert!(text.contains("key_key.jump:key.keyboard.j\n"), "{text}");
}

#[tokio::test]
async fn what_an_upgrade_rewrites_is_not_the_players() {
    let w = World::new().await;
    let (new, old) = (w.pack().await, w.pack().await);
    w.write(&new, "options.txt", NEW);
    w.write(&old, "options.txt", OLD);
    w.store.choose_sharing(on(), Some(&new.id)).unwrap();
    // A newer Minecraft converts the file, and names the keys.
    w.write(
        &old,
        "options.txt",
        "version:3955\nfov:0.5\nlang:nl_nl\nkey_key.jump:key.keyboard.space\n",
    );
    w.store.share_settings().unwrap();
    for pack in [&new, &old] {
        let text = fs::read_to_string(w.file(pack, "options.txt")).unwrap();
        assert!(text.contains("key_key.jump:key.keyboard.j\n"), "{text}");
    }
}

/// Someone who updates Packyard can still have a copy of options to undo.
#[tokio::test]
async fn an_earlier_copy_is_not_undone_into_every_pack() {
    let w = World::new().await;
    let (mine, theirs) = (w.pack().await, w.pack().await);
    w.write(&mine, "options.txt", NEW);
    w.write(&theirs, "options.txt", "version:3955\nfov:0.1\n");
    let to = [theirs.id.clone()];
    w.store.copy_game_settings(&mine.id, &to, false).unwrap();
    assert!(w.store.can_undo_game_settings(&theirs.id).unwrap());
    w.store.choose_sharing(on(), Some(&mine.id)).unwrap();
    assert!(!w.store.can_undo_game_settings(&theirs.id).unwrap());
}
