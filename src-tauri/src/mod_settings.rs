//! The settings of the mods in a pack.

use modwright_core::{ConfigChanged, ConfigPage, ConfigValue, Keys, Result};

use crate::{App, servers::in_background};

#[tauri::command]
pub async fn mod_settings(app: App<'_>, id: String) -> Result<ConfigPage> {
    // Looks at every mod of the pack, which takes a while in a large one.
    let store = app.store.lock().await.clone();
    store.mod_settings(&id)
}

#[tauri::command]
pub async fn mod_settings_text(app: App<'_>, id: String, path: String) -> Result<String> {
    app.store.lock().await.mod_settings_text(&id, &path)
}

#[tauri::command]
pub async fn change_mod_setting(
    app: App<'_>,
    id: String,
    path: String,
    name: Vec<String>,
    from: ConfigValue,
    to: ConfigValue,
) -> Result<ConfigChanged> {
    let store = app.store.lock().await;
    store.change_mod_setting(&id, &path, &name, &from, &to)
}

#[tauri::command]
pub async fn save_mod_settings_text(
    app: App<'_>,
    id: String,
    path: String,
    from: String,
    to: String,
) -> Result<ConfigChanged> {
    let store = app.store.lock().await;
    store.save_mod_settings_text(&id, &path, &from, &to)
}

#[tauri::command]
pub async fn undo_mod_settings(app: App<'_>, id: String) -> Result<ConfigChanged> {
    app.store.lock().await.undo_mod_settings(&id)
}

/// The keys that more than one mod uses. Looks into the mods, which takes a moment.
#[tauri::command]
pub async fn keys(app: App<'_>, id: String) -> Result<Keys> {
    let store = app.store.lock().await.clone();
    in_background(move || store.keys(&id)).await
}

#[tauri::command]
pub async fn change_key(
    app: App<'_>,
    id: String,
    name: String,
    from: String,
    to: String,
) -> Result<Keys> {
    let store = app.store.lock().await.clone();
    in_background(move || store.change_key(&id, &name, &from, &to)).await
}
