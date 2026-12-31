//! The player's friends, by their Minecraft names, and letting only them in when
//! a world is open to the internet with e4mc.
//!
//! e4mc makes the game use its own whitelist in a world that is open to LAN. That
//! is a file in the game folder, and a setting of e4mc says whether it counts.

use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;
use zip::ZipArchive;

use crate::{Error, Result};

/// The project on Modrinth.
pub const E4MC: &str = "qANg5Jrr";
const WHITELIST: &str = "whitelist.json";
const SETTINGS: &str = "config/e4mc/e4mc.toml";
const USE_WHITELIST: &str = "useWhiteList";
/// Without this one, e4mc ignores the other.
const RESTORE_COMMANDS: &str = "restoreDedicatedCommands";
const MAX_CLASS_BYTES: u64 = 1024 * 1024;

/// A player of Minecraft: Java Edition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Friend {
    /// This stays the same when they change their name.
    pub uuid: Uuid,
    pub name: String,
}

/// One list for the whole app, in a file on this PC.
pub struct FriendList(PathBuf);

impl FriendList {
    pub fn at(file: PathBuf) -> Self {
        Self(file)
    }

    pub fn all(&self) -> Result<Vec<Friend>> {
        match fs::read(&self.0) {
            Ok(text) => serde_json::from_slice(&text)
                .map_err(|_| Error::msg("Your list of friends couldn't be read")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e.into()),
        }
    }

    /// Someone who is on the list already only gets their newest name.
    pub fn add(&self, friend: Friend) -> Result<Vec<Friend>> {
        let mut all = self.all()?;
        all.retain(|f| f.uuid != friend.uuid);
        all.push(friend);
        all.sort_by_key(|f| f.name.to_lowercase());
        self.save(all)
    }

    pub fn remove(&self, uuid: Uuid) -> Result<Vec<Friend>> {
        let mut all = self.all()?;
        all.retain(|f| f.uuid != uuid);
        self.save(all)
    }

    fn save(&self, all: Vec<Friend>) -> Result<Vec<Friend>> {
        replace(&self.0, &serde_json::to_vec_pretty(&all)?)?;
        Ok(all)
    }
}

/// Whether this e4mc can keep others out. Those before 5.4.0 can't.
pub fn can_lock(e4mc: &Path) -> bool {
    let read = || {
        let mut zip = ZipArchive::new(File::open(e4mc).ok()?).ok()?;
        let entry = zip.by_name("link/e4mc/Config.class").ok()?;
        let mut class = Vec::new();
        entry.take(MAX_CLASS_BYTES).read_to_end(&mut class).ok()?;
        let name = USE_WHITELIST.as_bytes();
        Some(class.windows(name.len()).any(|part| part == name))
    };
    read().unwrap_or(false)
}

/// Lets only these friends in the worlds of a game folder, or anyone.
pub fn let_in(game: &Path, only: Option<&[Friend]>) -> Result<()> {
    if let Some(friends) = only {
        write_whitelist(game, friends)?;
    }
    let file = game.join(SETTINGS);
    let old = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let mut text = set(&old, USE_WHITELIST, only.is_some());
    if only.is_some() {
        text = set(&text, RESTORE_COMMANDS, true);
    }
    fs::create_dir_all(file.with_file_name(""))?;
    replace(&file, text.as_bytes())
}

/// Changes who is let in, in a game folder where only friends are.
pub fn update(game: &Path, friends: &[Friend]) -> Result<()> {
    let text = fs::read_to_string(game.join(SETTINGS)).unwrap_or_default();
    let settings: toml::Table = text.parse().unwrap_or_default();
    let locked = settings.get(USE_WHITELIST).and_then(toml::Value::as_bool);
    if locked == Some(true) {
        write_whitelist(game, friends)?;
    }
    Ok(())
}

/// The way the game itself writes it.
fn write_whitelist(game: &Path, friends: &[Friend]) -> Result<()> {
    let all: Vec<_> = friends
        .iter()
        .map(|f| json!({ "uuid": f.uuid, "name": f.name }))
        .collect();
    replace(&game.join(WHITELIST), &serde_json::to_vec_pretty(&all)?)
}

/// Sets something at the top of e4mc's settings, and keeps the rest as it is.
fn set(text: &str, name: &str, value: bool) -> String {
    let is_it = |line: &&str| line.split('=').next().is_some_and(|n| n.trim() == name);
    let new = format!("{name} = {value}");
    let mut lines = vec![new.as_str()];
    lines.extend(text.lines().filter(|line| !is_it(line)));
    lines.join("\n") + "\n"
}

/// Writes to a second file first, so a crash can't leave half a file.
pub(crate) fn replace(file: &Path, text: &[u8]) -> Result<()> {
    let mut temp = file.as_os_str().to_owned();
    temp.push(".packyard-tmp");
    fs::write(&temp, text)?;
    Ok(fs::rename(temp, file)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn friend(number: u128, name: &str) -> Friend {
        Friend {
            uuid: Uuid::from_u128(number),
            name: name.into(),
        }
    }

    #[test]
    fn keeps_a_list_of_friends() {
        let folder = tempfile::tempdir().unwrap();
        let list = FriendList::at(folder.path().join("friends.json"));
        assert_eq!(list.all().unwrap(), []);
        list.add(friend(1, "Zed")).unwrap();
        list.add(friend(2, "amy")).unwrap();
        let all = list.add(friend(1, "Bob")).unwrap();
        assert_eq!(all, [friend(2, "amy"), friend(1, "Bob")]);
        assert_eq!(list.remove(Uuid::from_u128(2)).unwrap(), [friend(1, "Bob")]);
        assert_eq!(list.all().unwrap(), [friend(1, "Bob")]);
        // A list that can't be read is never replaced by an empty one.
        fs::write(folder.path().join("friends.json"), "{").unwrap();
        assert!(list.add(friend(3, "Eve")).is_err());
    }

    #[test]
    fn lets_only_friends_in() {
        let folder = tempfile::tempdir().unwrap();
        let game = folder.path();
        let read = |name: &str| fs::read_to_string(game.join(name)).unwrap();
        // Nothing to change where nobody was locked out.
        update(game, &[friend(1, "Bob")]).unwrap();
        assert!(!game.join(WHITELIST).exists());

        fs::create_dir_all(game.join("config/e4mc")).unwrap();
        let old = "# Whether to use whitelists\nuseWhiteList = false\nrelayPort = 7\n";
        fs::write(game.join(SETTINGS), old).unwrap();
        let_in(game, Some(&[friend(1, "Bob")])).unwrap();
        assert_eq!(
            read(SETTINGS),
            "restoreDedicatedCommands = true\nuseWhiteList = true\n# Whether to use whitelists\nrelayPort = 7\n"
        );
        let list: serde_json::Value = serde_json::from_str(&read(WHITELIST)).unwrap();
        let bob = "00000000-0000-0000-0000-000000000001";
        assert_eq!(list, json!([{ "uuid": bob, "name": "Bob" }]));

        update(game, &[]).unwrap();
        assert_eq!(read(WHITELIST), "[]");
        let_in(game, None).unwrap();
        assert!(read(SETTINGS).starts_with("useWhiteList = false\n"));
        update(game, &[friend(1, "Bob")]).unwrap();
        assert_eq!(read(WHITELIST), "[]");
    }
}
