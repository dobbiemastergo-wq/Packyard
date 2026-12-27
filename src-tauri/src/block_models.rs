//! What blocks look like, for the schematic preview.

use std::collections::HashMap;

use modwright_core::{BlockModels, Launcher, Result};

use crate::servers::in_background;

#[tauri::command]
pub async fn block_models(blocks: Vec<String>) -> Result<BlockModels> {
    let launcher = Launcher::find()?;
    in_background(move || modwright_core::block_models(launcher.folder(), &blocks)).await
}

/// Pictures out of the game, for the icons on the seed map.
#[tauri::command]
pub async fn game_textures(names: Vec<String>) -> Result<HashMap<String, Vec<u8>>> {
    let launcher = Launcher::find()?;
    in_background(move || modwright_core::game_textures(launcher.folder(), &names)).await
}
