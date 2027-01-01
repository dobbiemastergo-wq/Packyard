//! What blocks look like, for the schematic preview.

use std::{collections::HashMap, path::PathBuf};

use modwright_core::{BlockModels, FontPage, Launcher, Result};
use tokio::sync::Mutex;

use crate::{App, servers::in_background};

/// Where to read the game from. The seed map and the other tools may ask at the same
/// time, and the game should be downloaded only once.
pub(crate) async fn folder(app: &App<'_>) -> Result<PathBuf> {
    static FETCHING: Mutex<()> = Mutex::const_new(());
    let launcher = Launcher::find()?;
    let own = app.folder.data().join("game");
    let _one = FETCHING.lock().await;
    let found = app.api.game_folder(launcher.folder(), &own).await;
    // Without a connection, the tools show their own drawings.
    Ok(found.unwrap_or_else(|_| launcher.folder().to_owned()))
}

#[tauri::command]
pub async fn block_models(app: App<'_>, blocks: Vec<String>) -> Result<BlockModels> {
    let folder = folder(&app).await?;
    in_background(move || modwright_core::block_models(&folder, &blocks)).await
}

/// Pictures out of the game, for the icons on the seed map.
#[tauri::command]
pub async fn game_textures(app: App<'_>, names: Vec<String>) -> Result<HashMap<String, Vec<u8>>> {
    let folder = folder(&app).await?;
    in_background(move || modwright_core::game_textures(&folder, &names)).await
}

/// The letters of the game, for the list of servers.
#[tauri::command]
pub async fn game_font(app: App<'_>) -> Result<Vec<FontPage>> {
    let folder = folder(&app).await?;
    in_background(move || modwright_core::game_font(&folder)).await
}
