use std::{
    fs,
    path::{Path, PathBuf},
};

use base64::{Engine, prelude::BASE64_STANDARD};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{Error, Result, store::discard};

/// Far more than a 64×64 PNG needs, but low enough to stop a wrong file.
pub(crate) const LARGEST_PNG: usize = 256 * 1024;

/// The width of a skin's arms. Minecraft calls these "Classic" and "Slim".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Arms {
    Classic,
    Slim,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Skin {
    pub id: String,
    pub name: String,
    pub arms: Arms,
    /// The 64×64 image, as base64.
    pub png: String,
}

#[derive(Debug, Serialize)]
pub struct SkinList {
    pub skins: Vec<Skin>,
    /// Folders with a skin that can't be read.
    pub unreadable: Vec<String>,
}

/// What `skin.json` holds.
#[derive(Serialize, Deserialize)]
struct Details {
    name: String,
    arms: Arms,
}

/// The folder that holds every saved skin:
/// `<root>/<skin id>/skin.json` and `<root>/<skin id>/skin.png`.
///
/// Calls that change a skin must not overlap; the app runs them one at a time.
pub struct SkinStore {
    root: PathBuf,
}

impl SkinStore {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    pub fn list(&self) -> Result<SkinList> {
        let mut list = SkinList {
            skins: Vec::new(),
            unreadable: Vec::new(),
        };
        for entry in fs::read_dir(&self.root)? {
            let id = entry?.file_name().to_string_lossy().into_owned();
            // `skin.json` is written last, so without it the skin was never saved.
            if !self.root.join(&id).join("skin.json").is_file() {
                continue;
            }
            match self.get(&id) {
                Ok(skin) => list.skins.push(skin),
                Err(_) => list.unreadable.push(id),
            }
        }
        list.skins
            .sort_by_cached_key(|s| (s.name.to_lowercase(), s.id.clone()));
        Ok(list)
    }

    pub fn get(&self, id: &str) -> Result<Skin> {
        let folder = self.folder(id)?;
        let details: Details = serde_json::from_slice(&fs::read(folder.join("skin.json"))?)?;
        let png = fs::read(folder.join("skin.png"))?;
        check_png(&png)?;
        Ok(Skin {
            id: id.to_owned(),
            name: details.name,
            arms: details.arms,
            png: BASE64_STANDARD.encode(png),
        })
    }

    /// Saves a new skin when there is no id, and otherwise changes that skin.
    pub fn save(&self, id: Option<&str>, name: &str, arms: Arms, png: &str) -> Result<Skin> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::msg("Give the skin a name"));
        }
        let image = read_png(png)?;

        let (id, folder) = match id {
            Some(id) => (id.to_owned(), self.folder(id)?),
            None => {
                let id = Uuid::new_v4().to_string();
                let folder = self.root.join(&id);
                fs::create_dir(&folder)?;
                (id, folder)
            }
        };
        let details = Details {
            name: name.to_owned(),
            arms,
        };
        replace(&folder.join("skin.png"), &image)?;
        replace(
            &folder.join("skin.json"),
            &serde_json::to_vec_pretty(&details)?,
        )?;
        Ok(Skin {
            id,
            name: details.name,
            arms,
            png: png.to_owned(),
        })
    }

    /// Moves a skin to the Recycle Bin.
    pub fn delete(&self, id: &str) -> Result<()> {
        discard(&self.folder(id)?)
    }

    /// Copies a skin's image to a place the player chose.
    pub fn export(&self, id: &str, to: &Path) -> Result<()> {
        fs::copy(self.folder(id)?.join("skin.png"), to)?;
        Ok(())
    }

    fn folder(&self, id: &str) -> Result<PathBuf> {
        let missing = || Error::msg("That skin no longer exists");
        // Ids are always UUIDs, which also keeps paths out of here.
        Uuid::try_parse(id).map_err(|_| missing())?;
        let folder = self.root.join(id);
        folder.is_dir().then_some(folder).ok_or_else(missing)
    }
}

/// Writes to a second file first, so a crash can't leave half a file.
fn replace(path: &Path, content: &[u8]) -> Result<()> {
    let temp = path.with_extension("tmp");
    fs::write(&temp, content)?;
    Ok(fs::rename(temp, path)?)
}

/// The image of a skin that was sent as base64.
pub(crate) fn read_png(png: &str) -> Result<Vec<u8>> {
    let image = BASE64_STANDARD
        .decode(png)
        .map_err(|_| Error::msg("The skin image is damaged"))?;
    check_png(&image)?;
    Ok(image)
}

/// Checks that this is a 64×64 PNG, by its signature and header.
fn check_png(bytes: &[u8]) -> Result<()> {
    let size = |at: usize| {
        let field = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_be_bytes(field))
    };
    let png = bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.get(12..16) == Some(b"IHDR");
    if !png || bytes.len() > LARGEST_PNG {
        return Err(Error::msg("That isn't a Minecraft skin image"));
    }
    if (size(16), size(20)) != (Some(64), Some(64)) {
        return Err(Error::msg("A skin has to be 64 by 64 pixels"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    fn png(width: u32, height: u32) -> String {
        let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        bytes.extend(width.to_be_bytes());
        bytes.extend(height.to_be_bytes());
        BASE64_STANDARD.encode(bytes)
    }

    fn store() -> (TempDir, SkinStore) {
        let dir = TempDir::new().unwrap();
        let store = SkinStore::open(dir.path().join("skins")).unwrap();
        (dir, store)
    }

    #[test]
    fn saves_changes_and_deletes_a_skin() {
        let (_dir, store) = store();
        let first = store
            .save(None, " Knight ", Arms::Classic, &png(64, 64))
            .unwrap();
        assert_eq!(first.name, "Knight");
        store
            .save(None, "archer", Arms::Slim, &png(64, 64))
            .unwrap();

        let changed = store
            .save(Some(&first.id), "Zombie", Arms::Slim, &png(64, 64))
            .unwrap();
        assert_eq!(changed.id, first.id);
        let list = store.list().unwrap();
        assert_eq!(list.skins.len(), 2);
        assert_eq!(list.skins[0].name, "archer");
        assert_eq!(list.skins[1], changed);

        store.delete(&first.id).unwrap();
        assert_eq!(store.list().unwrap().skins.len(), 1);
        assert!(store.get(&first.id).is_err());
    }

    #[test]
    fn refuses_what_is_not_a_skin() {
        let (_dir, store) = store();
        for bad in [png(128, 128), png(64, 32), "AAAA".into(), "?".into()] {
            assert!(store.save(None, "Bad", Arms::Classic, &bad).is_err());
        }
        assert!(store.save(None, "  ", Arms::Classic, &png(64, 64)).is_err());
        assert!(store.list().unwrap().skins.is_empty());
    }

    #[test]
    fn ids_cannot_leave_the_folder() {
        let (dir, store) = store();
        fs::create_dir(dir.path().join("other")).unwrap();
        assert!(store.delete("../other").is_err());
        assert!(dir.path().join("other").exists());
    }

    #[test]
    fn a_damaged_skin_is_reported_and_an_unfinished_one_is_not() {
        let (_dir, store) = store();
        let skin = store
            .save(None, "Knight", Arms::Classic, &png(64, 64))
            .unwrap();
        fs::write(store.root.join(&skin.id).join("skin.png"), "oops").unwrap();
        fs::create_dir(store.root.join(Uuid::new_v4().to_string())).unwrap();
        let list = store.list().unwrap();
        assert_eq!(list.unreadable, [skin.id]);
        assert!(list.skins.is_empty());
    }

    #[test]
    fn exports_the_image() {
        let (dir, store) = store();
        let skin = store
            .save(None, "Knight", Arms::Classic, &png(64, 64))
            .unwrap();
        let to = dir.path().join("knight.png");
        store.export(&skin.id, &to).unwrap();
        assert_eq!(BASE64_STANDARD.encode(fs::read(to).unwrap()), skin.png);
    }
}
