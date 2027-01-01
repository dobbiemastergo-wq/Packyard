use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::Origin;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Loader {
    Fabric,
    NeoForge,
    Forge,
    Quilt,
    /// No mod loader: the game as Mojang makes it.
    Vanilla,
}

impl Loader {
    /// Everything that loads mods, so without [`Loader::Vanilla`].
    pub const ALL: [Loader; 4] = [
        Loader::Fabric,
        Loader::NeoForge,
        Loader::Forge,
        Loader::Quilt,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Loader::Fabric => "Fabric",
            Loader::NeoForge => "NeoForge",
            Loader::Forge => "Forge",
            Loader::Quilt => "Quilt",
            Loader::Vanilla => "Vanilla",
        }
    }

    /// The key used for this loader in `modrinth.index.json`.
    pub fn mrpack_key(self) -> Option<&'static str> {
        match self {
            Loader::Fabric => Some("fabric-loader"),
            Loader::NeoForge => Some("neoforge"),
            Loader::Forge => Some("forge"),
            Loader::Quilt => Some("quilt-loader"),
            Loader::Vanilla => None,
        }
    }

    /// Modrinth loader tags whose mods run on this loader.
    pub fn accepted_tags(self) -> &'static [&'static str] {
        match self {
            Loader::Fabric => &["fabric"],
            Loader::NeoForge => &["neoforge"],
            Loader::Forge => &["forge"],
            // Quilt also loads Fabric mods.
            Loader::Quilt => &["quilt", "fabric"],
            Loader::Vanilla => &[],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DependencyKind {
    Required,
    Optional,
    Incompatible,
    Embedded,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dependency {
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    #[serde(default)]
    pub file_name: Option<String>,
    #[serde(rename = "dependency_type")]
    pub kind: DependencyKind,
}

/// A downloadable file in a pack: a mod, resource pack or shader pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackFile {
    /// Relative to the game folder, with forward slashes: `mods/sodium.jar`.
    pub path: String,
    pub title: String,
    pub version_number: Option<String>,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub icon_url: Option<String>,
    pub url: String,
    pub sha1: String,
    pub sha512: String,
    pub size: u64,
    /// True when it was added because another mod needs it.
    pub automatic: bool,
    /// True when the player doesn't want it to be updated.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pack {
    pub id: String,
    pub name: String,
    pub version: String,
    pub minecraft: String,
    pub loader: Loader,
    /// Empty for [`Loader::Vanilla`].
    pub loader_version: String,
    pub files: Vec<PackFile>,
    /// Community versions that the player chose to use for a mod that has no
    /// version for this pack: the project that stands in, by the one it replaces.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stand_ins: BTreeMap<String, String>,
    /// Where it was installed from. Nothing if the player made it, or if that
    /// wasn't remembered yet when it was installed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
}
