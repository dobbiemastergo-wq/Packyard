//! Packs as an ordinary zip. Its top is the game folder itself, with every mod in
//! it, so it can be unzipped and used without Packyard. What else Packyard knows
//! about the pack is in a folder of its own, and comes back on import.
//!
//! These files come from strangers too. That is why the options for Java and its
//! program aren't in them: with those, a pack could run anything it likes. Names
//! and addresses of mods aren't taken from them either, but looked up again.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::{
    Origin, Source, Store, download_all,
    importing::Imported,
    origin::Record,
    settings::{
        COVER, Cover, ICON, PICTURE, SETTINGS, choose, image_kind, read, read_bytes, write,
    },
};
use crate::{
    Api, Error, Loader, MemoryAdvice, Pack, PackSettings, Progress, Result, Window,
    archive::Archive,
    content::list_rest,
    extras::ABOUT_FOLDER,
    mrpack::{Preview, write_zip},
    paths::safe_relative,
};

/// The text that says what the pack is.
pub(crate) const ABOUT: &str = "packyard/pack.json";
/// Goes up when an older Packyard would get a newer file wrong. Each file has the
/// lowest one that is right for it, so that older ones can read it if possible.
const FORMAT: u32 = 2;
const WITH_ALL_FILES: u32 = 1;

#[derive(Serialize, Deserialize)]
struct About {
    format: u32,
    name: String,
    version: String,
    minecraft: String,
    loader: Loader,
    loader_version: String,
    /// Paths of the files that were added because another mod needs them.
    #[serde(default)]
    automatic: HashSet<String>,
    /// Paths of the files that the player doesn't want to be updated.
    #[serde(default)]
    pinned: HashSet<String>,
    /// These two are like in [`PackSettings`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    memory: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    window: Option<Window>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cover: Option<Cover>,
    /// The modpack that this pack follows, and the files that one had.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    follows: Option<(Source, Record)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shared: Option<Shared>,
}

/// In a file that is made to be small: what is on Modrinth isn't in it, but gets
/// downloaded.
#[derive(Serialize, Deserialize)]
pub(super) struct Shared {
    pub code: String,
    /// Their names and size together, to show before anything is downloaded.
    pub files: Vec<String>,
    pub size: u64,
}

pub(super) fn about_shared(pack: &Pack, shared: Shared) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec_pretty(&About {
        format: FORMAT,
        name: pack.name.clone(),
        version: pack.version.clone(),
        minecraft: pack.minecraft.clone(),
        loader: pack.loader,
        loader_version: pack.loader_version.clone(),
        automatic: HashSet::new(),
        pinned: HashSet::new(),
        memory: None,
        window: None,
        cover: None,
        follows: None,
        shared: Some(shared),
    })?)
}

/// The pack's own picture or landscape, the way it goes in a pack file.
pub(super) fn looks(folder: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    let mut found = Vec::new();
    for name in [PICTURE, ICON, COVER] {
        let bytes = read_bytes(&folder.join(name))?;
        found.extend(bytes.map(|bytes| (format!("{ABOUT_FOLDER}/{name}"), bytes)));
    }
    Ok(found)
}

/// Gives a new pack the looks from its file. Says whether there were any.
pub(super) fn unpack_looks(zip: &mut Archive, root: &str, folder: &Path) -> Result<bool> {
    let mut looks = false;
    for name in [PICTURE, ICON, COVER] {
        let bytes = zip.read(&format!("{root}{ABOUT_FOLDER}/{name}"))?;
        let fits = |bytes: &Vec<u8>| match name {
            COVER => serde_json::from_slice::<Cover>(bytes).is_ok(),
            _ => image_kind(bytes) == Some(name),
        };
        if let Some(bytes) = bytes.filter(fits) {
            write(&folder.join(name), &bytes)?;
            looks = true;
        }
    }
    if looks {
        choose(folder)?;
    }
    Ok(looks)
}

/// What is in a file of Packyard's own, without unpacking it.
pub(crate) fn preview(zip: &mut Archive, root: &str) -> Result<Preview> {
    let about = read_about(zip, root)?;
    let inside = zip.names().iter().filter_map(|name| {
        let file = name.strip_prefix(root)?.strip_prefix("mods/")?;
        (!file.contains('/')).then(|| file.strip_suffix(".jar"))?
    });
    let mut mods: Vec<String> = inside.map(str::to_owned).collect();
    let shared = about.shared;
    let size = shared.as_ref().map_or(0, |s| s.size);
    mods.extend(shared.into_iter().flat_map(|s| s.files));
    mods.sort_by_key(|name| name.to_lowercase());
    Ok(Preview {
        name: about.name,
        version: about.version,
        minecraft: about.minecraft,
        loader: about.loader,
        mods,
        size,
    })
}

fn read_about(zip: &mut Archive, root: &str) -> Result<About> {
    let text = zip.read(&format!("{root}{ABOUT}"))?.unwrap_or_default();
    if serde_json::from_slice::<Format>(&text)?.format > FORMAT {
        return Err(Error::msg(
            "This pack was made by a newer Packyard. Update Packyard and try again.",
        ));
    }
    Ok(serde_json::from_slice(&text)?)
}

/// Only to see if the rest can be read.
#[derive(Deserialize)]
struct Format {
    format: u32,
}

impl Store {
    /// Makes an ordinary zip. Returns the names of files that aren't in it because
    /// the pack doesn't have them.
    pub fn export_zip(
        &self,
        id: &str,
        extras: Option<&[String]>,
        to: &Path,
    ) -> Result<Vec<String>> {
        let (pack, game, extras) = self.parts(id, extras)?;
        let folder = self.folder(id)?;
        let own: PackSettings = read(&folder.join(SETTINGS))?.unwrap_or_default();
        let paths = |wanted: fn(&crate::PackFile) -> bool| {
            let files = pack.files.iter().filter(|f| wanted(f));
            files.map(|f| f.path.clone()).collect()
        };
        let follows = pack.origin.as_ref();
        let about = About {
            format: WITH_ALL_FILES,
            name: pack.name.clone(),
            version: pack.version.clone(),
            minecraft: pack.minecraft.clone(),
            loader: pack.loader,
            loader_version: pack.loader_version.clone(),
            shared: None,
            automatic: paths(|f| f.automatic),
            pinned: paths(|f| f.pinned),
            memory: own.memory.flatten(),
            window: own.window.flatten(),
            cover: read(&folder.join(COVER))?,
            follows: follows.and_then(|o| Some((o.source.clone(), o.files(&folder)?))),
        };
        let mut texts = vec![(ABOUT.to_owned(), serde_json::to_vec_pretty(&about)?)];
        texts.extend(looks(&folder)?);

        let mut left_out = Vec::new();
        for file in &pack.files {
            if !game.join(safe_relative(&file.path)?).is_file() {
                left_out.push(file.title.clone());
            }
        }
        let missing = self.missing(id)?.into_iter();
        left_out.extend(missing.map(|m| m.name.unwrap_or(m.page)));
        write_zip(&texts, "", &game, &extras, |_| true, to)?;
        Ok(left_out)
    }
}

/// Fills the empty pack folder. `root` is where the pack is in the zip.
pub(super) async fn unpack(
    api: &Api,
    zip: &mut Archive,
    root: &str,
    folder: &Path,
    id: String,
    progress: Progress<'_>,
) -> Result<Imported> {
    let about = read_about(zip, root)?;
    let game: PathBuf = folder.join("files");
    let (mut files, mut note) = (Vec::new(), None);
    if let Some(shared) = &about.shared {
        let found = api.read_code(&shared.code).await?;
        if found.missing > 0 {
            note = Some(format!(
                "What is no longer on Modrinth was left out ({}), so the pack may not work.",
                found.missing
            ));
        }
        files = found.files;
        download_all(api, &files, &game, progress).await?;
    }
    let beside = format!("{ABOUT_FOLDER}/");
    let there: HashSet<String> = files.iter().map(|f| f.path.to_lowercase()).collect();
    zip.unpack(&game, |path| {
        let inner = path.strip_prefix(root)?;
        let fits = !inner.is_empty()
            && !inner.starts_with(&beside)
            && !there.contains(&inner.to_lowercase());
        fits.then(|| inner.to_owned())
    })?;

    list_rest(api, &mut files, &game, about.loader).await?;
    for file in &mut files {
        file.automatic |= about.automatic.contains(&file.path);
        file.pinned |= about.pinned.contains(&file.path);
    }
    let origin = match about.follows {
        Some((source, mut record)) => {
            record.retain(|path, _| safe_relative(path).is_ok());
            Some(Origin::save_files(folder, source, &record)?)
        }
        None => None,
    };

    let mut own = PackSettings {
        // More than this PC has would keep the game from starting.
        memory: about
            .memory
            .filter(|gb| *gb <= MemoryAdvice::for_this_pc().most)
            .map(Some),
        window: about.window.map(Some),
        ..PackSettings::default()
    };
    if own.check().is_err() {
        own = PackSettings::default();
    }
    if own != PackSettings::default() {
        write(&folder.join(SETTINGS), &serde_json::to_vec(&own)?)?;
    }
    let looks = unpack_looks(zip, root, folder)?;
    // Before Packyard could make small files, the landscape was only in the text.
    if let Some(cover) = about.cover
        && !looks
    {
        write(&folder.join(COVER), &serde_json::to_vec(&cover)?)?;
        choose(folder)?;
    }

    Ok(Imported {
        pack: Pack {
            stand_ins: Default::default(),
            id,
            name: about.name,
            version: about.version,
            minecraft: about.minecraft,
            loader: about.loader,
            loader_version: about.loader_version,
            files,
            origin,
        },
        missing: Vec::new(),
        note,
    })
}
