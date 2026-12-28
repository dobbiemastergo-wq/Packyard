//! Minecraft's own settings, in `options.txt`, and how to give them to a pack
//! for another version of Minecraft.
//!
//! The file says which version wrote it, as a data version. A newer game converts
//! an older file by itself, but no game can convert a newer file back. Minecraft
//! 1.13 also gave keys other names, and stops reading at a key it doesn't know.

use std::collections::BTreeMap;

use crate::Loader;

/// These belong to a pack or a moment, not to the player.
const NOT_SHARED: [&str; 3] = ["resourcePacks", "incompatibleResourcePacks", "lastServer"];
const VERSION: &str = "version";
const USED: &str = NOT_SHARED[0];
/// The ones that the player wants although they are for another version.
const ACCEPTED: &str = NOT_SHARED[1];
/// Minecraft 1.13, the first with named keys.
const NAMED_KEYS: u32 = 1519;
/// Minecraft 1.11, the first with `en_us` for `en_US`.
const LOWER_LANGUAGES: u32 = 819;
/// The newest that is in the list of [`data_version`].
const NEWEST: u32 = 4671;
/// What the game takes a file for that is older than data versions.
const OLDEST: u32 = 100;

struct Options {
    lines: Vec<(String, String)>,
    version: u32,
}

impl Options {
    /// Returns nothing if the game didn't write this, so its format isn't known.
    fn parse(text: &str) -> Option<Self> {
        let lines: Vec<(String, String)> = text
            .lines()
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.to_owned(), value.trim_end().to_owned()))
            .collect();
        let find = |name| lines.iter().find(|(n, _)| n == name);
        let version = match find(VERSION) {
            Some((_, version)) => version.parse().ok()?,
            // Before Minecraft 1.9 there was no version, and keys were numbers.
            None => {
                let mut keys = lines.iter().filter(|(name, _)| is_key(name));
                let numbers = keys.next().is_some_and(|(_, v)| v.parse::<i32>().is_ok());
                numbers.then_some(OLDEST)?
            }
        };
        Some(Self { lines, version })
    }

    fn has(&self, name: &str) -> bool {
        self.lines.iter().any(|(n, _)| n == name)
    }

    fn write(self) -> String {
        let lines = self.lines.into_iter().filter(|(name, _)| name != VERSION);
        lines.fold(format!("{VERSION}:{}\n", self.version), |text, (n, v)| {
            text + &n + ":" + &v + "\n"
        })
    }
}

fn is_key(name: &str) -> bool {
    name.starts_with("key_")
}

/// Whether a file has settings that can be given to other packs.
pub(crate) fn usable(text: &str) -> bool {
    Options::parse(text).is_some()
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Shared {
    pub text: String,
    /// False when the keys couldn't come along.
    pub keys: bool,
}

/// Puts one pack's settings into those of another, which may not have any yet.
/// Returns nothing if the first aren't [`usable`].
pub(crate) fn share(
    from: &str,
    to: Option<&str>,
    minecraft: &str,
    loader: Loader,
) -> Option<Shared> {
    let mut from = Options::parse(from)?;
    let to = to.and_then(Options::parse);
    let game = to
        .as_ref()
        .map_or_else(|| data_version(minecraft), |to| to.version);
    let named = |version| version >= NAMED_KEYS;
    // The game itself converts the keys, but only for a file that is all old.
    let keys = named(from.version) == named(game) || (from.version < game && to.is_none());

    // Only these loaders understand a key together with Ctrl, Shift or Alt.
    let combinations = matches!(loader, Loader::Forge | Loader::NeoForge);
    from.lines.retain(|(name, value)| {
        !NOT_SHARED.contains(&name.as_str())
            && (!is_key(name) || (keys && (combinations || !value.contains(':'))))
    });

    let shared = match to {
        None => Options {
            version: from.version.min(game),
            ..from
        },
        // The result is an older file, so what only a newer one has can't be in it.
        Some(to) if from.version < game && keys => {
            for (name, value) in to.lines {
                let stays = is_key(&name) || NOT_SHARED.contains(&name.as_str());
                if stays && !from.has(&name) {
                    from.lines.push((name, value));
                }
            }
            from
        }
        Some(mut to) => {
            let same = from.version == to.version;
            for (name, value) in from.lines {
                if name == VERSION {
                    continue;
                }
                match to.lines.iter_mut().find(|(n, _)| *n == name) {
                    Some(line) => line.1 = value,
                    // This game may not know it.
                    None if !same && !is_key(&name) => {}
                    None => to.lines.push((name, value)),
                }
            }
            to
        }
    };
    Some(Shared {
        text: shared.write(),
        keys,
    })
}

/// What is in a file that the game wrote, and the version that wrote it. Only the
/// settings that are the player's, which leaves out [`NOT_SHARED`].
pub(crate) fn players(text: &str) -> Option<(BTreeMap<String, String>, u32)> {
    let options = Options::parse(text)?;
    let lines = options
        .lines
        .into_iter()
        .filter(|(name, _)| name != VERSION && !NOT_SHARED.contains(&name.as_str()));
    Some((lines.collect(), options.version))
}

/// Whether a game that writes `version` can be given `value` for `name`, where it
/// has `old` now. Without `old` only keys are given, as the game may not know the rest.
pub(crate) fn takes(
    name: &str,
    value: &str,
    old: Option<&str>,
    version: u32,
    loader: Loader,
) -> bool {
    if is_key(name) {
        let combinations = matches!(loader, Loader::Forge | Loader::NeoForge);
        return version >= NAMED_KEYS
            && is_known_key(value)
            && (combinations || !value.contains(':'));
    }
    old.is_some_and(|old| same_form(old, value))
}

/// Some settings are written another way in another version of the game, which
/// can't read the other way.
pub(crate) fn same_form(a: &str, b: &str) -> bool {
    let form = |v: &str| {
        (
            v.starts_with('"'),
            v.parse::<f64>().is_ok(),
            v == "true" || v == "false",
        )
    };
    form(a) == form(b)
}

/// The value as a game that writes `version` spells it. Before Minecraft 1.11 the
/// country of a language had capitals: `en_US`.
pub(crate) fn spelled(name: &str, value: &str, version: u32) -> String {
    match value.split_once('_') {
        Some((language, country)) if name == "lang" => {
            let country = if version < LOWER_LANGUAGES {
                country.to_uppercase()
            } else {
                country.to_lowercase()
            };
            format!("{language}_{country}")
        }
        _ => value.to_owned(),
    }
}

/// Whether keys are written by name, which is how they can be shared.
pub(crate) fn named_keys(version: u32) -> bool {
    version >= NAMED_KEYS
}

/// Changes some lines and leaves everything else as it is, also what isn't UTF-8.
/// Nothing as a value takes the line out.
pub(crate) fn with_lines(options: &[u8], changes: &BTreeMap<String, Option<String>>) -> Vec<u8> {
    let mut left = changes.clone();
    let mut after = Vec::with_capacity(options.len());
    for line in options.split_inclusive(|b| *b == b'\n') {
        let text = line.trim_ascii_end();
        let name = text.split(|b| *b == b':').next().unwrap_or_default();
        match std::str::from_utf8(name)
            .ok()
            .and_then(|n| left.remove_entry(n))
        {
            Some((name, Some(value))) => {
                after.extend_from_slice(format!("{name}:{value}").as_bytes());
                after.extend_from_slice(&line[text.len()..]);
            }
            Some((_, None)) => {}
            None => after.extend_from_slice(line),
        }
    }
    for (name, value) in left {
        if let Some(value) = value {
            if !after.is_empty() && !after.ends_with(b"\n") {
                after.push(b'\n');
            }
            after.extend_from_slice(format!("{name}:{value}\n").as_bytes());
        }
    }
    after
}

/// What a key does.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct KeyLine {
    /// Such as `key.jump`.
    pub id: String,
    /// Such as `key.keyboard.space`, and with some loaders a Ctrl, Shift or Alt.
    pub key: String,
}

/// Everything that has a key. Nothing for a file from before keys had names.
pub(crate) fn keys(options: &[u8]) -> Vec<KeyLine> {
    let text = String::from_utf8_lossy(options);
    let lines = text.lines().filter_map(|line| {
        let (id, key) = line.strip_prefix("key_")?.split_once(':')?;
        let named = key.starts_with("key.") && !key.starts_with("key.keyboard.unknown");
        named.then(|| KeyLine {
            id: id.to_owned(),
            key: key.trim_end().to_owned(),
        })
    });
    lines.collect()
}

/// The same settings with another key for one thing. Nothing if it doesn't have the
/// key `from`, or the game wouldn't know `to`.
pub(crate) fn with_key(options: &[u8], id: &str, from: &str, to: &str) -> Option<Vec<u8>> {
    if !is_known_key(to) {
        return None;
    }
    let old = format!("key_{id}:{from}");
    let new = format!("key_{id}:{to}");
    let mut found = false;
    let mut after = Vec::with_capacity(options.len() + new.len());
    for line in options.split_inclusive(|b| *b == b'\n') {
        let text = line.trim_ascii_end();
        if text == old.as_bytes() {
            found = true;
            after.extend_from_slice(new.as_bytes());
            after.extend_from_slice(&line[text.len()..]);
        } else {
            after.extend_from_slice(line);
        }
    }
    found.then_some(after)
}

/// The game stops reading its settings at a key that it doesn't know. With a Ctrl,
/// Shift or Alt behind it, it is one that some loader wrote.
fn is_known_key(key: &str) -> bool {
    let (key, with) = key.split_once(':').unwrap_or((key, "NONE"));
    let Some(key) = key.strip_prefix("key.keyboard.") else {
        return matches!(
            key,
            "key.mouse.left" | "key.mouse.right" | "key.mouse.middle"
        ) || matches!(
            key.strip_prefix("key.mouse."),
            Some("4" | "5" | "6" | "7" | "8")
        );
    };
    let one = |text: &str| {
        text.len() == 1
            && text
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    };
    let known = one(key)
        || (key.strip_prefix("keypad."))
            .is_some_and(|k| one(k) && k.as_bytes()[0].is_ascii_digit())
        || key
            .strip_prefix('f')
            .and_then(|n| n.parse().ok())
            .is_some_and(|n: u32| (1..=25).contains(&n) && key == format!("f{n}"))
        || NAMED.contains(&key);
    known && matches!(with, "NONE" | "CONTROL" | "SHIFT" | "ALT")
}

/// The keys of the game that have a word for a name.
const NAMED: [&str; 47] = [
    "space",
    "tab",
    "enter",
    "backspace",
    "insert",
    "delete",
    "home",
    "end",
    "page.up",
    "page.down",
    "up",
    "down",
    "left",
    "right",
    "caps.lock",
    "scroll.lock",
    "num.lock",
    "print.screen",
    "pause",
    "menu",
    "left.shift",
    "right.shift",
    "left.control",
    "right.control",
    "left.alt",
    "right.alt",
    "left.win",
    "right.win",
    "comma",
    "period",
    "slash",
    "semicolon",
    "apostrophe",
    "left.bracket",
    "right.bracket",
    "backslash",
    "grave.accent",
    "minus",
    "equal",
    "world.1",
    "keypad.add",
    "keypad.subtract",
    "keypad.multiply",
    "keypad.divide",
    "keypad.decimal",
    "keypad.enter",
    "keypad.equal",
];

/// The resource packs that the game uses. Unlike the rest of this file, this leaves
/// everything else in the settings exactly as it is, also what isn't UTF-8.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ResourcePacks {
    /// The last one wins. Those of the player start with `file/` from Minecraft 1.13.
    pub used: Vec<String>,
    pub accepted: Vec<String>,
}

impl ResourcePacks {
    pub fn read(options: &[u8]) -> Self {
        let list = |name: &str| {
            let mut lines = options.split(|b| *b == b'\n');
            let value =
                lines.find_map(|line| line.strip_prefix(name.as_bytes())?.strip_prefix(b":"));
            let read = |value: &[u8]| {
                // Before Minecraft 1.13 this wasn't always UTF-8.
                let text = String::from_utf8(value.to_vec())
                    .unwrap_or_else(|_| value.iter().map(|b| char::from(*b)).collect());
                serde_json::from_str(&text).ok()
            };
            value.and_then(read).unwrap_or_default()
        };
        Self {
            used: list(USED),
            accepted: list(ACCEPTED),
        }
    }

    /// Puts these in the settings. The game fills in the rest of a new file.
    pub fn write(&self, options: Option<&[u8]>, minecraft: &str) -> Vec<u8> {
        let mut text = match options {
            Some(options) => options.to_vec(),
            // For an unknown version an older number is fine, as the game converts it.
            None => format!("{VERSION}:{}\n", data_version(minecraft).min(NEWEST)).into_bytes(),
        };
        for (name, list) in [(USED, &self.used), (ACCEPTED, &self.accepted)] {
            let line = [name.as_bytes(), b":", ascii_json(list).as_bytes()].concat();
            let start = [name.as_bytes(), b":"].concat();
            let mut lines: Vec<&[u8]> = text.split(|b| *b == b'\n').collect();
            let ending: &[u8] = if lines[0].ends_with(b"\r") {
                b"\r"
            } else {
                b""
            };
            let line = [&line, ending].concat();
            match lines.iter_mut().find(|l| l.starts_with(&start)) {
                Some(old) => *old = &line,
                None => {
                    // After the last line, which most files end with an empty one.
                    let at = lines.len() - usize::from(lines.last().is_some_and(|l| l.is_empty()));
                    lines.insert(at, &line);
                }
            }
            text = lines.join(&b'\n');
        }
        text
    }
}

/// Every game reads this the same, whatever encoding it uses for the file.
fn ascii_json(list: &[String]) -> String {
    let json = serde_json::json!(list).to_string();
    let mut text = String::new();
    for c in json.chars() {
        if c.is_ascii() {
            text.push(c);
        } else {
            for unit in c.encode_utf16(&mut [0; 2]) {
                text.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    text
}

/// Whether this Minecraft calls a resource pack `file/` and its name.
pub(crate) fn has_named_packs(minecraft: &str) -> bool {
    data_version(minecraft) >= NAMED_KEYS
}

/// The data version of the first release that this Minecraft is close to. For one
/// that isn't known, which is most likely newer, it is the highest number.
pub(crate) fn data_version(minecraft: &str) -> u32 {
    let mut parts = minecraft.split('.').map_while(|n| n.parse::<u32>().ok());
    let mut next = || parts.next();
    let (Some(1), minor, patch) = (next(), next(), next().unwrap_or(0)) else {
        return u32::MAX;
    };
    match (minor.unwrap_or(0), patch) {
        (0..=8, _) => OLDEST,
        (9, _) => 169,
        (10, _) => 510,
        (11, _) => 819,
        (12, _) => 1139,
        (13, _) => NAMED_KEYS,
        (14, _) => 1952,
        (15, _) => 2225,
        (16, _) => 2566,
        (17, _) => 2724,
        (18, _) => 2860,
        (19, 0..=3) => 3105,
        (19, _) => 3337,
        (20, 0..=4) => 3463,
        (20, _) => 3837,
        (21, 0 | 1) => 3953,
        (21, 2 | 3) => 4080,
        (21, 4) => 4189,
        (21, 5) => 4325,
        (21, 6..=8) => 4435,
        (21, 9 | 10) => 4554,
        (21, _) => NEWEST,
        _ => u32::MAX,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW: &str = "version:3955\nfov:0.5\nnewThing:1\nlastServer:a.example\nresourcePacks:[\"mine\"]\nkey_key.jump:key.keyboard.j\nkey_key.mod:key.keyboard.k:CONTROL\n";
    const OLD: &str = "version:1343\nfov:0.1\nresourcePacks:[]\nkey_key.jump:57\n";

    fn shared(from: &str, to: Option<&str>, minecraft: &str) -> (String, bool) {
        let shared = share(from, to, minecraft, Loader::Fabric).unwrap();
        (shared.text, shared.keys)
    }

    #[test]
    fn a_new_pack_gets_everything_that_is_the_players() {
        let (text, keys) = shared(NEW, None, "1.21.1");
        assert_eq!(
            text,
            "version:3953\nfov:0.5\nnewThing:1\nkey_key.jump:key.keyboard.j\n"
        );
        assert!(keys);
        let forge = share(NEW, None, "26.1", Loader::NeoForge).unwrap().text;
        assert!(forge.starts_with("version:3955\n"));
        assert!(forge.contains("key_key.mod:key.keyboard.k:CONTROL\n"));
    }

    #[test]
    fn the_game_converts_an_old_file_but_not_half_of_one() {
        let old = "version:1343\nfov:0.1\nkey_key.jump:57\n".to_owned();
        assert_eq!(shared(OLD, None, "1.21.1"), (old, true));
        let without_version = shared("fov:0.1\nkey_key.jump:57\n", None, "1.21.1");
        assert!(without_version.0.starts_with("version:100\n"));

        let (text, keys) = shared(OLD, Some(NEW), "1.21.1");
        assert!(
            text.starts_with("version:3955\nfov:0.1\n") && !keys,
            "{text}"
        );
        assert!(text.contains("key_key.jump:key.keyboard.j\n"));
        assert!(text.contains("resourcePacks:[\"mine\"]\n"));
    }

    #[test]
    fn an_older_game_gets_nothing_it_cannot_read() {
        let (text, keys) = shared(NEW, None, "1.12.2");
        assert_eq!(
            (&*text, keys),
            ("version:1139\nfov:0.5\nnewThing:1\n", false)
        );
        let (text, keys) = shared(NEW, Some(OLD), "1.12.2");
        assert_eq!(
            (&*text, keys),
            (
                "version:1343\nfov:0.5\nresourcePacks:[]\nkey_key.jump:57\n",
                false
            )
        );
        let theirs = "version:2586\nfov:0.0\nkey_key.jump:key.keyboard.space\n";
        assert_eq!(
            shared(NEW, Some(theirs), "1.16.5"),
            (
                "version:2586\nfov:0.5\nkey_key.jump:key.keyboard.j\n".into(),
                true
            )
        );
    }

    #[test]
    fn a_newer_pack_keeps_the_keys_of_its_own_mods() {
        let theirs = "version:4671\nfov:0.0\nnewest:9\nresourcePacks:[\"theirs\"]\nkey_key.theirs:key.keyboard.t\nkey_key.jump:key.keyboard.space\n";
        let (text, _) = shared(NEW, Some(theirs), "1.21.11");
        assert_eq!(
            text,
            "version:3955\nfov:0.5\nnewThing:1\nkey_key.jump:key.keyboard.j\nresourcePacks:[\"theirs\"]\nkey_key.theirs:key.keyboard.t\n"
        );
    }

    #[test]
    fn changes_only_the_resource_packs() {
        let old = b"version:1343\r\nlang:\xe9\r\nresourcePacks:[\"\xa7a.zip\"]\r\n";
        let mut packs = ResourcePacks::read(old);
        assert_eq!(packs.used, ["§a.zip"]);
        packs.used.push("b.zip".into());
        let new = packs.write(Some(old), "1.12.2");
        assert_eq!(
            new,
            b"version:1343\r\nlang:\xe9\r\nresourcePacks:[\"\\u00a7a.zip\",\"b.zip\"]\r\nincompatibleResourcePacks:[]\r\n"
        );
        assert_eq!(ResourcePacks::read(&new), packs);

        let fresh = String::from_utf8(packs.write(None, "26.4")).unwrap();
        assert!(
            fresh.starts_with("version:4671\nresourcePacks:["),
            "{fresh}"
        );
        assert!(usable(&fresh) && fresh.ends_with("]\n"));
        assert_eq!(
            ResourcePacks::read(b"resourcePacks:oops"),
            ResourcePacks::default()
        );
    }

    #[test]
    fn refuses_a_file_that_the_game_did_not_write() {
        for text in ["", "fov:1", "version:x\n", "key_key.jump:key.keyboard.j"] {
            assert!(!usable(text), "{text}");
        }
        // One of those in the other pack is replaced, because the game would too.
        assert_eq!(
            shared(NEW, Some("fov:1"), "1.21.1").0,
            shared(NEW, None, "1.21.1").0
        );
    }
}
