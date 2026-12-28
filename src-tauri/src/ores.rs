//! Where the ores are, for the best height to mine at.

use modwright_core::{Launcher, OrePlace, Result};

use crate::servers::in_background;

#[tauri::command]
pub async fn ore_versions() -> Result<Vec<String>> {
    let folder = Launcher::find().ok().map(|l| l.folder().to_owned());
    in_background(move || Ok(modwright_core::ore_versions(folder.as_deref()))).await
}

#[tauri::command]
pub async fn ore_data(minecraft: String) -> Result<Vec<OrePlace>> {
    let folder = Launcher::find().ok().map(|l| l.folder().to_owned());
    in_background(move || modwright_core::ore_places(folder.as_deref(), &minecraft)).await
}
