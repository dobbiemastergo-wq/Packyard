//! What blocks look like, for the schematic preview.

use modwright_core::{BlockModels, Launcher, Result};

use crate::servers::in_background;

#[tauri::command]
pub async fn block_models(blocks: Vec<String>) -> Result<BlockModels> {
    let launcher = Launcher::find()?;
    in_background(move || modwright_core::block_models(launcher.folder(), &blocks)).await
}
