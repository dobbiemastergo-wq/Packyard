//! A pack's mod list as text to paste in a chat, so that sharing needs no server.
//!
//! A code is `MW1-` and then, in base64: the name, the Minecraft version, the
//! loader and its version, the number of files in each of [`GROUPS`], a Modrinth
//! version id of 6 bytes for each file, and a checksum. Ids are random, so
//! compressing them wouldn't make a code shorter.
//!
//! Codes come from strangers, so nothing in them is trusted.

use base64::{
    Engine,
    alphabet::STANDARD,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
};
use sha2::{Digest, Sha512};

use crate::{Error, Loader, Result};

const PREFIX: &str = "MW1-";
/// Not the web variant of base64: chat apps turn its underscores into italics.
const BASE64: GeneralPurpose = GeneralPurpose::new(
    &STANDARD,
    GeneralPurposeConfig::new()
        .with_encode_padding(false)
        .with_decode_padding_mode(DecodePaddingMode::RequireNone),
);
/// The place of a loader in this list is what a code holds. Only add to the end.
const LOADERS: [Loader; 5] = [
    Loader::Fabric,
    Loader::NeoForge,
    Loader::Forge,
    Loader::Quilt,
    Loader::Vanilla,
];
/// Folders, and whether the files in this group were added because a mod needs
/// them. Changing this needs a new [`PREFIX`].
const GROUPS: [(&str, bool); 5] = [
    ("mods", false),
    ("mods", true),
    ("resourcepacks", false),
    ("shaderpacks", false),
    ("datapacks", false),
];
const ID_LENGTH: usize = 8;
const ID_BYTES: usize = 6;
const CHECKSUM_BYTES: usize = 4;
const MAX_NAME_BYTES: usize = 200;
const MAX_FILES: usize = 2000;
const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contents {
    pub name: String,
    pub minecraft: String,
    pub loader: Loader,
    pub loader_version: String,
    pub files: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub folder: &'static str,
    pub automatic: bool,
    /// A Modrinth version id.
    pub version_id: String,
}

impl Entry {
    /// Nothing if a code can't hold this file.
    pub fn new(folder: &str, automatic: bool, version_id: &str) -> Option<Self> {
        pack_id(version_id)?;
        let fits = |g: &&(&str, bool)| g.0 == folder && g.1 == automatic;
        let group = GROUPS.iter().find(fits);
        // Only mods can be marked as needed by another mod.
        let group = group.or_else(|| GROUPS.iter().find(|g| g.0 == folder))?;
        Some(Self {
            folder: group.0,
            automatic: group.1,
            version_id: version_id.to_owned(),
        })
    }
}

pub fn write(contents: &Contents) -> Result<String> {
    let refuse = || Error::msg("This pack can't be shared with a code. Export it instead.");
    if contents.files.len() > MAX_FILES
        || !is_minecraft_version(&contents.minecraft)
        || !is_loader_version(contents.loader, &contents.loader_version)
    {
        return Err(refuse());
    }
    let loader = LOADERS.iter().position(|l| *l == contents.loader);
    let mut body = Vec::new();
    write_text(&mut body, &short_name(&contents.name));
    write_text(&mut body, &contents.minecraft);
    body.push(loader.ok_or_else(refuse)? as u8);
    write_text(&mut body, &contents.loader_version);

    let mut ids = Vec::new();
    for (folder, automatic) in GROUPS {
        let before = ids.len();
        for file in &contents.files {
            if (file.folder, file.automatic) == (folder, automatic) {
                ids.push(pack_id(&file.version_id).ok_or_else(refuse)?);
            }
        }
        body.extend(((ids.len() - before) as u16).to_be_bytes());
    }
    body.extend(ids.concat());
    body.extend(checksum(&body));
    Ok(format!("{PREFIX}{}", BASE64.encode(body)))
}

/// Reads a code, which may have other text before it or be broken over lines.
pub fn read(text: &str) -> Result<Contents> {
    let Some(start) = text.find(PREFIX) else {
        return Err(Error::msg(if has_other_prefix(text) {
            "This code was made by a newer Packyard. Update Packyard and try again."
        } else {
            "This isn't a Packyard code. Codes start with MW1-"
        }));
    };
    let rest = &text[start + PREFIX.len()..];
    let whole: String = rest.split_whitespace().collect();
    let first = rest.split_whitespace().next().unwrap_or_default();
    [first, &whole]
        .into_iter()
        .find_map(read_body)
        .ok_or_else(|| {
            Error::msg("This code is incomplete or has a mistake in it. Copy the whole code again.")
        })
}

fn has_other_prefix(text: &str) -> bool {
    text.match_indices("MW").any(|(at, _)| {
        let rest = &text[at + 2..];
        let number = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        number.len() < rest.len() && number.starts_with('-')
    })
}

fn read_body(text: &str) -> Option<Contents> {
    let legal = |c: char| c.is_ascii_alphanumeric() || c == '+' || c == '/';
    let end = text.find(|c| !legal(c)).unwrap_or(text.len());
    let bytes = BASE64.decode(&text[..end]).ok()?;
    let (body, sum) = bytes.split_at_checked(bytes.len().checked_sub(CHECKSUM_BYTES)?)?;
    if sum != checksum(body) {
        return None;
    }

    let mut left = body;
    let name = read_text(&mut left)?;
    let minecraft = read_text(&mut left)?;
    let loader = *LOADERS.get(usize::from(take(&mut left, 1)?[0]))?;
    let loader_version = read_text(&mut left)?;
    if name != short_name(&name)
        || !is_minecraft_version(&minecraft)
        || !is_loader_version(loader, &loader_version)
    {
        return None;
    }
    let mut counts = [0; GROUPS.len()];
    for count in &mut counts {
        *count = usize::from(u16::from_be_bytes(take(&mut left, 2)?.try_into().ok()?));
    }
    if counts.iter().sum::<usize>() > MAX_FILES {
        return None;
    }
    let mut files = Vec::new();
    for ((folder, automatic), count) in GROUPS.into_iter().zip(counts) {
        for _ in 0..count {
            files.push(Entry {
                folder,
                automatic,
                version_id: unpack_id(take(&mut left, ID_BYTES)?)?,
            });
        }
    }
    left.is_empty().then_some(Contents {
        name,
        minecraft,
        loader,
        loader_version,
        files,
    })
}

fn checksum(body: &[u8]) -> [u8; CHECKSUM_BYTES] {
    let hash = Sha512::digest(body);
    std::array::from_fn(|i| hash[i])
}

/// The callers keep every text below 256 bytes.
fn write_text(body: &mut Vec<u8>, text: &str) {
    body.push(text.len() as u8);
    body.extend(text.as_bytes());
}

fn read_text(left: &mut &[u8]) -> Option<String> {
    let length = take(left, 1)?[0];
    String::from_utf8(take(left, length.into())?.to_vec()).ok()
}

fn take<'a>(left: &mut &'a [u8], count: usize) -> Option<&'a [u8]> {
    let (taken, rest) = left.split_at_checked(count)?;
    *left = rest;
    Some(taken)
}

/// A name that fits in a code and on one line.
fn short_name(name: &str) -> String {
    let mut short = String::new();
    for c in name.trim().chars().filter(|c| !c.is_control()) {
        if short.len() + c.len_utf8() > MAX_NAME_BYTES {
            break;
        }
        short.push(c);
    }
    let short = short.trim();
    if short.is_empty() {
        "Shared pack"
    } else {
        short
    }
    .to_owned()
}

/// Versions end up in web addresses and file names, so they can't be just anything.
fn is_version(text: &str) -> bool {
    let legal = |c: char| c.is_ascii_alphanumeric() || ".-+_".contains(c);
    text.len() <= 64
        && text.starts_with(|c: char| c.is_ascii_alphanumeric())
        && text.chars().all(legal)
        && !text.contains("..")
}

/// The April Fools version "3D Shareware v1.34" has spaces.
fn is_minecraft_version(text: &str) -> bool {
    is_version(&text.replace(' ', "_"))
}

fn is_loader_version(loader: Loader, text: &str) -> bool {
    match loader {
        Loader::Vanilla => text.is_empty(),
        _ => is_version(text),
    }
}

/// Modrinth ids are numbers written with 62 different digits. As a plain number
/// they are a quarter shorter.
fn pack_id(id: &str) -> Option<[u8; ID_BYTES]> {
    if id.len() != ID_LENGTH {
        return None;
    }
    let mut number = 0;
    for byte in id.bytes() {
        number = number * 62 + DIGITS.iter().position(|d| *d == byte)? as u64;
    }
    number.to_be_bytes()[8 - ID_BYTES..].try_into().ok()
}

fn unpack_id(bytes: &[u8]) -> Option<String> {
    let mut number = bytes.iter().fold(0, |n, b| n << 8 | u64::from(*b));
    let mut id = [0; ID_LENGTH];
    for digit in id.iter_mut().rev() {
        *digit = DIGITS[(number % 62) as usize];
        number /= 62;
    }
    // Six bytes can also hold numbers that are too large for an id.
    (number == 0).then(|| id.iter().map(|b| char::from(*b)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contents() -> Contents {
        let entry = |folder, automatic, id| Entry::new(folder, automatic, id).unwrap();
        Contents {
            name: "Zoë's pack 🎮".into(),
            minecraft: "1.21.1".into(),
            loader: Loader::NeoForge,
            loader_version: "21.1.77-beta+3".into(),
            files: vec![
                entry("mods", false, "zzzzzzzz"),
                entry("mods", true, "00000000"),
                entry("resourcepacks", false, "0aB9xYz1"),
                entry("datapacks", false, "P7dR8mSH"),
            ],
        }
    }

    /// A code with a correct checksum around any body.
    fn seal(body: &[u8]) -> String {
        format!(
            "{PREFIX}{}",
            BASE64.encode([body, &checksum(body)].concat())
        )
    }

    #[test]
    fn survives_a_round_trip() {
        for loader in Loader::ALL {
            let contents = Contents {
                loader,
                ..contents()
            };
            assert_eq!(read(&write(&contents).unwrap()).unwrap(), contents);
        }
        let vanilla = Contents {
            loader: Loader::Vanilla,
            loader_version: String::new(),
            ..contents()
        };
        assert_eq!(read(&write(&vanilla).unwrap()).unwrap(), vanilla);
    }

    /// Codes are kept in chats, so later versions must still read this one.
    #[test]
    fn still_reads_the_first_codes() {
        let code = "MW1-EFpvw6sncyBwYWNrIPCfjq4GMS4yMS4xAQ4yMS4xLjc3LWJldGErMwABAAEAAQAAAAHGlERvAP8AAAAAAAAB3nmE+KdQd3sgNWmTzkG8";
        assert_eq!(write(&contents()).unwrap(), code);
        assert_eq!(read(code).unwrap(), contents());
    }

    #[test]
    fn fifty_mods_fit_in_a_chat_message() {
        let mut contents = contents();
        contents.files = vec![contents.files[0].clone(); 50];
        assert!(write(&contents).unwrap().len() < 500);
    }

    #[test]
    fn reads_codes_the_way_people_paste_them() {
        let code = write(&contents()).unwrap();
        let (a, b) = code.split_at(30);
        for pasted in [
            format!("  {code}\n"),
            format!("my pack: {code} have fun"),
            format!("`{code}`"),
            format!("{a}\r\n  {b}"),
        ] {
            assert_eq!(read(&pasted).unwrap(), contents(), "{pasted}");
        }
    }

    #[test]
    fn notices_every_typo_and_missing_end() {
        let code = write(&contents()).unwrap();
        for at in PREFIX.len()..code.len() {
            assert!(read(&code[..at]).is_err(), "cut at {at}");
            let other = if &code[at..=at] == "A" { "B" } else { "A" };
            let typo = format!("{}{other}{}", &code[..at], &code[at + 1..]);
            assert!(read(&typo).is_err(), "typo at {at}");
        }
    }

    #[test]
    fn tells_other_text_from_newer_codes() {
        let error = |text| read(text).unwrap_err().to_string();
        assert!(error("MW2-abc").contains("newer Packyard"));
        for text in ["", "hello", "MW-abc", "BMW 1-series"] {
            assert!(error(text).contains("isn't a Packyard code"), "{text}");
        }
    }

    #[test]
    fn refuses_harmful_codes() {
        let body = |name: &str, minecraft: &str, loader: u8, version: &str, rest: &[u8]| {
            let mut body = Vec::new();
            write_text(&mut body, name);
            write_text(&mut body, minecraft);
            body.push(loader);
            write_text(&mut body, version);
            body.extend(rest);
            seal(&body)
        };
        let none = [0; 10];
        assert!(read(&body("a", "1.21.1", 0, "0.16.14", &none)).is_ok());
        for bad in [
            body("a", "../../x", 0, "0.16.14", &none),
            body("a", "1.21.1", 0, "1/../../x", &none),
            body("a", "1.21.1", 0, "1..2", &none),
            body("a", "", 0, "0.16.14", &none),
            body("a\nb", "1.21.1", 0, "0.16.14", &none),
            body("", "1.21.1", 0, "0.16.14", &none),
            body("a", "1.21.1", 9, "0.16.14", &none),
            body("a", "1.21.1", 0, "", &none),
            body("a", "1.21.1", 4, "0.16.14", &none),
            // Says it has 65,535 files, has bytes left over, has an impossible id.
            body("a", "1.21.1", 0, "1", &[255; 10]),
            body("a", "1.21.1", 0, "1", &[0; 11]),
            body(
                "a",
                "1.21.1",
                0,
                "1",
                &[[0, 1].as_slice(), &[0; 8], &[255; 6]].concat(),
            ),
            seal(&[]),
            seal(&[200, 1]),
        ] {
            assert!(read(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn makes_any_name_fit() {
        let long = "é".repeat(300);
        for (name, expected) in [
            (" \u{7} ", "Shared pack"),
            ("two\nlines", "twolines"),
            (long.as_str(), &long[..MAX_NAME_BYTES]),
        ] {
            let contents = Contents {
                name: name.into(),
                ..contents()
            };
            assert_eq!(read(&write(&contents).unwrap()).unwrap().name, expected);
        }
    }

    #[test]
    fn leaves_out_what_a_code_cannot_hold() {
        assert!(Entry::new("config", false, "P7dR8mSH").is_none());
        assert!(Entry::new("mods", false, "too-long-id").is_none());
        assert!(Entry::new("mods", false, "P7dR8mS!").is_none());
        assert!(
            !Entry::new("shaderpacks", true, "P7dR8mSH")
                .unwrap()
                .automatic
        );
    }
}
