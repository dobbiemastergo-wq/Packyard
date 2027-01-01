//! CurseForge pack files. They only hold numbers for the mods, and turning those
//! into downloads needs a key from CurseForge, which Packyard doesn't have. So
//! mods are looked up on Modrinth by name, and the rest is left to the player.

mod export;
mod find;
mod mod_list;

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{
    Api, Error, Loader, Pack, Progress, Result, archive::Archive, content::list_rest,
    loaders::forge, store::Imported,
};

pub use export::export;
pub use find::same_name;

pub const MANIFEST: &str = "manifest.json";
const MOD_LIST: &str = "modlist.html";
const MANIFEST_TYPE: &str = "minecraftModpack";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    minecraft: Minecraft,
    manifest_type: String,
    manifest_version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    files: Vec<ManifestFile>,
    #[serde(default = "overrides")]
    overrides: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Minecraft {
    version: String,
    #[serde(default)]
    mod_loaders: Vec<ModLoader>,
}

#[derive(Serialize, Deserialize)]
struct ModLoader {
    /// For example `forge-47.2.0`.
    id: String,
    #[serde(default)]
    primary: bool,
}

#[derive(Clone, Serialize, Deserialize)]
struct ManifestFile {
    #[serde(rename = "projectID")]
    project: u64,
    #[serde(rename = "fileID")]
    file: u64,
    #[serde(default = "yes")]
    required: bool,
}

fn overrides() -> String {
    "overrides".into()
}

fn yes() -> bool {
    true
}

/// Reads the pack's own description. Nothing if the file is something else that
/// is also called `manifest.json`.
pub fn read_manifest(zip: &mut Archive, root: &str) -> Result<Option<Manifest>> {
    let Some(text) = zip.read(&format!("{root}{MANIFEST}"))? else {
        return Ok(None);
    };
    let text = String::from_utf8_lossy(&text);
    let json: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
    if json["manifestType"] != MANIFEST_TYPE {
        return Ok(None);
    }
    let manifest: Manifest = serde_json::from_value(json)?;
    if manifest.manifest_version != 1 {
        return Err(Error::msg(
            "This pack was made for a newer format than Packyard understands",
        ));
    }
    Ok(Some(manifest))
}

pub async fn import(
    api: &Api,
    zip: &mut Archive,
    root: &str,
    manifest: Manifest,
    game: &Path,
    id: String,
    progress: Progress<'_>,
) -> Result<Imported> {
    let minecraft = manifest.minecraft.version;
    let (loader, loader_version) = read_loader(&manifest.minecraft.mod_loaders, &minecraft)?;
    let loader_version = match loader_version {
        Some(version) => version,
        None => api.loader_version(loader, &minecraft).await?,
    };
    let list = zip.read(&format!("{root}{MOD_LIST}"))?.unwrap_or_default();
    let wanted = mod_list::combine(
        mod_list::read(&String::from_utf8_lossy(&list)),
        &manifest.files,
    );

    let folder = manifest.overrides.trim_matches('/');
    zip.unpack_folder(&format!("{root}{folder}/"), game)?;
    let mut pack = Pack {
        stand_ins: Default::default(),
        id,
        name: manifest.name,
        version: manifest.version,
        minecraft,
        loader,
        loader_version,
        files: Vec::new(),
        origin: None,
    };
    list_rest(api, &mut pack.files, game, loader).await?;
    let found = find::add(api, &mut pack, wanted.entries, game, progress).await?;

    let mut notes = Vec::new();
    if found.by_name > 0 {
        notes.push(format!(
            "CurseForge packs don't say what their files are, so Packyard took the newest \
             versions for Minecraft {} from Modrinth. They can differ from the ones the pack was \
             made with.",
            pack.minecraft
        ));
    }
    if wanted.unnamed > 0 {
        notes.push(format!(
            "The pack file has {} more that it doesn't name, so they may be missing.",
            wanted.unnamed
        ));
    }
    Ok(Imported {
        pack,
        missing: found.missing,
        note: (!notes.is_empty()).then(|| notes.join(" ")),
    })
}

/// The version is left out when the pack asks for the recommended one.
fn read_loader(all: &[ModLoader], minecraft: &str) -> Result<(Loader, Option<String>)> {
    let main = all.iter().find(|l| l.primary).or(all.first());
    let Some(main) = main else {
        return Ok((Loader::Vanilla, None));
    };
    let (loader, version) = loader_named(&main.id, minecraft)
        .ok_or_else(|| Error::msg("This pack uses a mod loader Packyard doesn't know"))?;
    let fixed = !matches!(version, "" | "recommended" | "latest");
    Ok((loader, fixed.then(|| version.to_owned())))
}

/// A loader the way CurseForge writes it, with the version as other launchers have
/// it too. The app itself also puts the Minecraft version behind Fabric's.
pub fn loader_named<'a>(id: &'a str, minecraft: &str) -> Option<(Loader, &'a str)> {
    let (name, version) = id.split_once('-').unwrap_or((id, ""));
    let mut all = Loader::ALL.into_iter();
    let loader = all.find(|l| l.name().eq_ignore_ascii_case(name))?;
    let version = forge::build_number(minecraft, version);
    let behind = version.strip_suffix(minecraft);
    let version = behind.and_then(|v| v.strip_suffix('-')).unwrap_or(version);
    Some((loader, version))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_mod_loaders() {
        let read = |id: &str| {
            let loader = ModLoader {
                id: id.into(),
                primary: true,
            };
            read_loader(&[loader], "1.20.1")
        };
        let exact = |v: &str| Some(v.to_owned());
        assert_eq!(
            read("forge-47.2.0").unwrap(),
            (Loader::Forge, exact("47.2.0"))
        );
        assert_eq!(
            read("neoforge-1.20.1-47.1.79").unwrap(),
            (Loader::NeoForge, exact("47.1.79"))
        );
        assert_eq!(
            read("fabric-0.16.14").unwrap(),
            (Loader::Fabric, exact("0.16.14"))
        );
        assert_eq!(read("forge-recommended").unwrap(), (Loader::Forge, None));
        assert!(read("liteloader-1").is_err());
        assert_eq!(read_loader(&[], "1.20.1").unwrap(), (Loader::Vanilla, None));
    }
}
