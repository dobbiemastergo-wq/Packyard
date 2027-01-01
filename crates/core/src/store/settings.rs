//! Keeps settings next to the packs they belong to. They aren't in `pack.json`,
//! so sharing a pack or going back to a backup leaves them alone.

use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use base64::{Engine, prelude::BASE64_STANDARD};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use super::{Store, read_pack, write_pack};
use crate::{
    Defaults, Error, LaunchOptions, MemoryAdvice, MemoryCheck, Pack, PackSettings, Result, java,
    settings::{java_args, needed_memory},
};

/// Both for every pack, in Packyard's own folder, and in a pack's own folder.
pub(super) const SETTINGS: &str = "settings.json";
pub(super) const PICTURE: &str = "picture.jpg";
/// A small square version of the picture, for the official launcher.
pub(super) const ICON: &str = "icon.png";
/// The landscape the player chose instead of a picture.
pub(super) const COVER: &str = "cover.json";
pub(super) const MAX_PICTURE_BYTES: usize = 8 * 1024 * 1024;
const JPEG: &[u8] = b"\xff\xd8\xff";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const MAX_NAME: usize = 80;

/// One of the landscapes that Packyard draws. The interface knows them by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cover {
    pub look: String,
    /// Another number gives other hills.
    pub seed: u32,
}

/// Everything the settings page of a pack shows.
#[derive(Debug, Serialize)]
pub struct PackSettingsPage {
    pub own: PackSettings,
    pub defaults: Defaults,
    pub memory: MemoryAdvice,
    pub mods: usize,
    /// What Packyard chooses for this pack, in GB.
    pub suggested: u32,
    /// What a pack this size usually needs, in GB, whatever is in the PC.
    pub needed: u32,
    /// The oldest Java that works, or 0 if that isn't known.
    pub java_needed: u32,
}

impl Store {
    /// Not in the folder of all packs, because everything in there is a pack, and
    /// that folder can be on another drive.
    pub(super) fn defaults_file(&self) -> PathBuf {
        self.beside.join(SETTINGS)
    }

    pub fn defaults(&self) -> Result<Defaults> {
        Ok(read(&self.defaults_file())?.unwrap_or_default())
    }

    pub fn save_defaults(&self, defaults: &Defaults) -> Result<()> {
        defaults.check()?;
        write(&self.defaults_file(), &serde_json::to_vec(defaults)?)
    }

    pub fn settings(&self, id: &str) -> Result<PackSettingsPage> {
        let folder = self.folder(id)?;
        let memory = MemoryAdvice::for_this_pc();
        let mods = count_mods(&folder);
        Ok(PackSettingsPage {
            own: read(&folder.join(SETTINGS))?.unwrap_or_default(),
            defaults: self.defaults()?,
            memory,
            mods,
            suggested: memory.suggest(mods),
            needed: needed_memory(mods),
            java_needed: java::needed(&read_pack(&folder)?.minecraft),
        })
    }

    pub fn save_settings(&self, id: &str, own: &PackSettings) -> Result<()> {
        own.check()?;
        write(&self.free(id)?.join(SETTINGS), &serde_json::to_vec(own)?)
    }

    /// How much memory this pack may use, in GB.
    pub(super) fn memory(&self, id: &str) -> Result<u32> {
        let page = self.settings(id)?;
        let memory = page.defaults.with(&page.own).memory;
        Ok(memory.unwrap_or(page.suggested))
    }

    /// Compares it with what is free on this PC now.
    pub fn check_memory(&self, id: &str) -> Result<MemoryCheck> {
        Ok(MemoryCheck::now(self.memory(id)?))
    }

    /// Changes only how much memory a pack may use, in GB.
    pub fn give_memory(&self, id: &str, memory: u32) -> Result<()> {
        let mut own = self.settings(id)?.own;
        own.memory = Some(Some(memory));
        self.save_settings(id, &own)
    }

    /// How to start this pack, from its own settings and those for every pack.
    pub fn launch_options(&self, id: &str) -> Result<LaunchOptions> {
        let folder = self.folder(id)?;
        let defaults: Option<Defaults> = read(&self.defaults_file())?;
        let own: Option<PackSettings> = read(&folder.join(SETTINGS))?;
        let chosen = defaults.is_some() || own.is_some();
        let own = own.unwrap_or_default();
        let all = defaults.unwrap_or_default().with(&own);
        let memory = all
            .memory
            .unwrap_or_else(|| MemoryAdvice::for_this_pc().suggest(count_mods(&folder)));
        Ok(LaunchOptions {
            chosen,
            java_args: java_args(memory, &all.java_args),
            java: own.java,
            window: all.window,
            icon: read_bytes(&folder.join(ICON))?,
            fast_card: !all.windows_chooses_card,
        })
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<Pack> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::msg("Give the pack a name"));
        }
        if name.chars().count() > MAX_NAME {
            return Err(Error::msg("That name is too long"));
        }
        let folder = self.free(id)?;
        let mut pack = read_pack(&folder)?;
        pack.name = name.to_owned();
        write_pack(&folder, &pack)?;
        Ok(pack)
    }

    /// The pack's picture as base64, if it has one.
    pub fn picture(&self, id: &str) -> Result<Option<String>> {
        let picture = read_bytes(&self.folder(id)?.join(PICTURE))?;
        Ok(picture.map(|bytes| BASE64_STANDARD.encode(bytes)))
    }

    /// Both are base64: the picture a JPEG, and the icon a PNG.
    pub fn set_picture(&self, id: &str, picture: &str, icon: &str) -> Result<()> {
        let folder = self.free(id)?;
        let picture = image(picture, JPEG)?;
        let icon = image(icon, PNG)?;
        write(&folder.join(ICON), &icon)?;
        write(&folder.join(PICTURE), &picture)?;
        remove(&folder.join(COVER))?;
        choose(&folder)
    }

    /// The landscape the player chose, if they did.
    pub fn cover(&self, id: &str) -> Result<Option<Cover>> {
        read(&self.folder(id)?.join(COVER))
    }

    /// Replaces the picture, if there is one. The icon is a PNG, as base64.
    pub fn set_cover(&self, id: &str, cover: &Cover, icon: &str) -> Result<()> {
        let folder = self.free(id)?;
        let icon = image(icon, PNG)?;
        write(&folder.join(ICON), &icon)?;
        write(&folder.join(COVER), &serde_json::to_vec(cover)?)?;
        remove(&folder.join(PICTURE))?;
        choose(&folder)
    }

    /// Also forgets a chosen landscape, so the pack gets its automatic one.
    pub fn remove_picture(&self, id: &str) -> Result<()> {
        let folder = self.free(id)?;
        for name in [PICTURE, COVER, ICON] {
            remove(&folder.join(name))?;
        }
        choose(&folder)
    }
}

/// The Java that the pack chose for itself, if it can't run the Minecraft that the
/// pack is changing to. Gives its version, such as 17.
pub(super) fn java_left_behind(folder: &Path, from: &str, to: &str) -> Result<Option<u32>> {
    let own: Option<PackSettings> = read(&folder.join(SETTINGS))?;
    let Some(program) = own.and_then(|own| own.java) else {
        return Ok(None);
    };
    let (have, need) = (java::Java::at(&program).major, java::needed(to));
    // Minecraft from before 1.17 only runs on Java 8. Later ones take a newer one.
    let fits = have == 0 || need == 0 || have == need || (need > 8 && have > need);
    Ok((from != to && !fits).then_some(have))
}

/// Lets the pack play with the Java that Minecraft comes with again.
pub(super) fn forget_java(folder: &Path) -> Result<()> {
    let file = folder.join(SETTINGS);
    let Some(mut own) = read::<PackSettings>(&file)? else {
        return Ok(());
    };
    own.java = None;
    write(&file, &serde_json::to_vec(&own)?)
}

/// Records that the player set something, so that it reaches the launcher.
pub(super) fn choose(folder: &Path) -> Result<()> {
    let file = folder.join(SETTINGS);
    if file.is_file() {
        return Ok(());
    }
    write(&file, b"{}")
}

/// Counts the files themselves, because packs can bring mods that aren't listed.
fn count_mods(folder: &Path) -> usize {
    let mods = fs::read_dir(folder.join("files").join("mods"));
    mods.into_iter()
        .flatten()
        .flatten()
        .filter(|file| file.path().extension().is_some_and(|e| e == "jar"))
        .count()
}

/// Which of a pack's pictures this can be, by how it starts.
pub(super) fn image_kind(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        _ if bytes.len() > MAX_PICTURE_BYTES => None,
        _ if bytes.starts_with(JPEG) => Some(PICTURE),
        _ if bytes.starts_with(PNG) => Some(ICON),
        _ => None,
    }
}

fn image(base64: &str, start: &[u8]) -> Result<Vec<u8>> {
    let bytes = BASE64_STANDARD.decode(base64).unwrap_or_default();
    if !bytes.starts_with(start) {
        return Err(Error::msg("That picture can't be used. Try another one."));
    }
    if bytes.len() > MAX_PICTURE_BYTES {
        return Err(Error::msg("That picture is too large"));
    }
    Ok(bytes)
}

pub(super) fn remove(file: &Path) -> Result<()> {
    match fs::remove_file(file) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

pub(super) fn read_bytes(file: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(file) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

pub(super) fn read<T: DeserializeOwned>(file: &Path) -> Result<Option<T>> {
    let bytes = read_bytes(file)?;
    Ok(bytes.map(|b| serde_json::from_slice(&b)).transpose()?)
}

/// Writes to a second file first, so a crash can't leave half a file.
pub(super) fn write(file: &Path, bytes: &[u8]) -> Result<()> {
    let temp = file.with_extension("tmp");
    fs::write(&temp, bytes)?;
    Ok(fs::rename(temp, file)?)
}
