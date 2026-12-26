//! What playing a pack leaves behind: worlds, screenshots, logs and play time.

use std::{fs, path::Path};

use modwright_core::{
    Error, LogFile, LogText, PlayBackups, PlayMoment, PlayTime, Result, Screenshot, Store,
    WorldInfo,
};
use tauri::{
    AppHandle,
    ipc::{Channel, Response},
};
use tauri_plugin_opener::OpenerExt;

use crate::{App, Step, reporter};

#[tauri::command]
pub async fn list_worlds(app: App<'_>, id: String) -> Result<Vec<WorldInfo>> {
    app.store.lock().await.worlds(&id)
}

#[tauri::command]
pub async fn back_up_world(app: App<'_>, id: String, world: String) -> Result<()> {
    app.store.lock().await.back_up_world(&id, &world)
}

#[tauri::command]
pub async fn play_backups(app: App<'_>) -> Result<PlayBackups> {
    app.store.lock().await.play_backups()
}

#[tauri::command]
pub async fn save_play_backups(app: App<'_>, choices: PlayBackups) -> Result<()> {
    app.store.lock().await.save_play_backups(choices)
}

/// Backs up the worlds that changed, if the player wants that now. Returns what went
/// wrong, because that is no reason not to play. Only stopping it is an error.
#[tauri::command]
pub async fn back_up_played(
    app: App<'_>,
    id: String,
    moment: PlayMoment,
    progress: Channel<Step>,
) -> Result<Option<String>> {
    let store = app.store.lock().await.claim(&id)?;
    let report = reporter(progress.clone());
    let work = move |store: &Store| store.back_up_played(&id, moment, &report);
    match app.downloads.change(&progress, store, work).await {
        Ok(()) => Ok(None),
        Err(Error::Stopped) => Err(Error::Stopped),
        Err(error) => Ok(Some(error.to_string())),
    }
}

#[tauri::command]
pub async fn restore_world(app: App<'_>, id: String, world: String, backup: String) -> Result<()> {
    let store = app.store.lock().await;
    store.restore_world(&id, &world, &backup)
}

/// Returns the name of the copy's folder.
#[tauri::command]
pub async fn copy_world(app: App<'_>, id: String, world: String, to: String) -> Result<String> {
    app.store.lock().await.copy_world(&id, &world, &to)
}

#[tauri::command]
pub async fn delete_world(app: App<'_>, id: String, world: String) -> Result<()> {
    app.store.lock().await.delete_world(&id, &world)
}

#[tauri::command]
pub async fn delete_world_backup(app: App<'_>, id: String, backup: String) -> Result<()> {
    app.store.lock().await.delete_world_backup(&id, &backup)
}

/// The bytes of a world's picture, or none at all if it has no picture.
#[tauri::command]
pub async fn world_icon(app: App<'_>, id: String, world: String) -> Result<Response> {
    let icon = app.store.lock().await.world_icon(&id, &world)?;
    let bytes = icon.map(fs::read).transpose()?;
    Ok(Response::new(bytes.unwrap_or_default()))
}

#[tauri::command]
pub async fn list_screenshots(app: App<'_>, id: String) -> Result<Vec<Screenshot>> {
    app.store.lock().await.screenshots(&id)
}

/// The bytes of a screenshot.
#[tauri::command]
pub async fn read_screenshot(app: App<'_>, id: String, name: String) -> Result<Response> {
    let file = app.store.lock().await.screenshot(&id, &name)?;
    Ok(Response::new(fs::read(file)?))
}

#[tauri::command]
pub async fn delete_screenshot(app: App<'_>, id: String, name: String) -> Result<()> {
    app.store.lock().await.delete_screenshot(&id, &name)
}

#[tauri::command]
pub async fn list_logs(app: App<'_>, id: String) -> Result<Vec<LogFile>> {
    app.store.lock().await.logs(&id)
}

/// Only reads the pack, so it doesn't keep the store locked.
#[tauri::command]
pub async fn read_log(app: App<'_>, id: String, name: String) -> Result<LogText> {
    let store = app.store.lock().await.clone();
    store.read_log(&id, &name)
}

/// Puts the log online, with the private things taken out, and returns its link.
#[tauri::command]
pub async fn share_log(app: App<'_>, id: String, name: String) -> Result<String> {
    let store = app.store.lock().await.clone();
    let log = store.read_log(&id, &name)?;
    app.api.log_link(&log.text).await
}

#[tauri::command]
pub async fn play_time(app: App<'_>, id: String) -> Result<PlayTime> {
    app.store.lock().await.play_time(&id)
}

#[tauri::command]
pub async fn open_pack_folder(handle: AppHandle, app: App<'_>, id: String) -> Result<()> {
    open(&handle, &app.store.lock().await.game_folder(&id)?)
}

#[tauri::command]
pub async fn show_screenshot(
    handle: AppHandle,
    app: App<'_>,
    id: String,
    name: String,
) -> Result<()> {
    let file = app.store.lock().await.screenshot(&id, &name)?;
    handle.opener().reveal_item_in_dir(file).map_err(not_shown)
}

fn open(handle: &AppHandle, folder: &Path) -> Result<()> {
    let folder = folder.to_string_lossy();
    handle
        .opener()
        .open_path(folder, None::<&str>)
        .map_err(not_shown)
}

fn not_shown(error: tauri_plugin_opener::Error) -> Error {
    Error::msg(format!("Couldn't open the folder: {error}"))
}
