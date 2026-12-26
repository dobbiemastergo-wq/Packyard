//! Pictures of blocks for the Tools tab.

use std::collections::HashMap;

use modwright_core::{Launcher, Result};

use crate::servers::in_background;

#[tauri::command]
pub async fn block_textures(blocks: Vec<String>) -> Result<HashMap<String, Vec<u8>>> {
    let launcher = Launcher::find()?;
    in_background(move || modwright_core::block_textures(launcher.folder(), &blocks)).await
}
