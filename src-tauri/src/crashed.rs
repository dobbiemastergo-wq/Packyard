//! Commands for explaining why the last game crashed.

use modwright_core::{Crash, Related, Result};

use crate::App;

/// Nothing if it didn't crash, or if the player doesn't want to know.
#[tauri::command]
pub async fn last_crash(app: App<'_>, id: String) -> Result<Option<Crash>> {
    app.store.lock().await.last_crash(&id)
}

#[tauri::command]
pub async fn dismiss_crash(app: App<'_>, id: String, at: u64) -> Result<()> {
    app.store.lock().await.dismiss_crash(&id, at)
}

/// Only reads the pack, so it doesn't keep the store locked while it waits.
#[tauri::command]
pub async fn missing_mod(
    app: App<'_>,
    id: String,
    by: String,
    missing: String,
) -> Result<Option<Related>> {
    let store = app.store.lock().await.clone();
    store.missing_mod(&app.api, &id, &by, &missing).await
}

#[tauri::command]
pub async fn reset_mod_settings(app: App<'_>, id: String, file: String) -> Result<()> {
    let store = app.store.lock().await.claim(&id)?;
    store.reset_mod_settings(&id, &file)
}

#[tauri::command]
pub async fn give_memory(app: App<'_>, id: String, memory: u32) -> Result<()> {
    app.store.lock().await.give_memory(&id, memory)
}

#[tauri::command]
pub async fn explains_crashes(app: App<'_>) -> Result<bool> {
    app.store.lock().await.explains_crashes()
}

#[tauri::command]
pub async fn explain_crashes(app: App<'_>, explain: bool) -> Result<()> {
    app.store.lock().await.explain_crashes(explain)
}
