//! Changing one world: its settings, its size, one area of it, or only what the
//! player carries. And worlds as a zip, from someone else or to send.

use std::path::PathBuf;

use modwright_core::{Area, AreaChoices, Carried, Land, Result, Sorted, Store, WorldChanges};
use tauri::{AppHandle, ipc::Channel};
use tauri_plugin_dialog::DialogExt;

use crate::{App, Step, local, pack_files::legal, reporter, servers::in_background};

#[tauri::command]
pub async fn change_world_settings(
    app: App<'_>,
    id: String,
    world: String,
    changes: WorldChanges,
) -> Result<()> {
    let store = app.store.lock().await.claim(&id)?;
    in_background(move || store.change_world_settings(&id, &world, &changes)).await
}

#[tauri::command]
pub async fn carried_in_backup(
    app: App<'_>,
    id: String,
    world: String,
    backup: String,
) -> Result<Vec<Carried>> {
    let store = app.store.lock().await.clone();
    in_background(move || store.carried_in_backup(&id, &world, &backup)).await
}

#[tauri::command]
pub async fn restore_inventory(
    app: App<'_>,
    id: String,
    world: String,
    backup: String,
) -> Result<()> {
    let store = app.store.lock().await.claim(&id)?;
    in_background(move || store.restore_inventory(&id, &world, &backup)).await
}

#[tauri::command]
pub async fn area_choices(
    app: App<'_>,
    id: String,
    world: String,
    backup: String,
) -> Result<AreaChoices> {
    let store = app.store.lock().await.clone();
    in_background(move || store.area_choices(&id, &world, &backup)).await
}

/// Returns whether all of the area was in the backup.
#[tauri::command]
pub async fn restore_area(
    app: App<'_>,
    id: String,
    world: String,
    backup: String,
    area: Area,
) -> Result<bool> {
    let store = app.store.lock().await.claim(&id)?;
    in_background(move || store.restore_area(&id, &world, &backup, &area)).await
}

/// Returns false when the player closes the file picker. `name` is what the player
/// calls the world.
#[tauri::command]
pub async fn save_world_zip(
    handle: AppHandle,
    app: App<'_>,
    id: String,
    world: String,
    name: String,
    progress: Channel<Step>,
) -> Result<bool> {
    let picker = handle.dialog().file().add_filter("Zip file", &["zip"]);
    let picker = picker.set_file_name(format!("{}.zip", legal(&name)));
    let Some(file) = picker.blocking_save_file() else {
        return Ok(false);
    };
    let file = local(file)?;
    let store = app.store.lock().await.claim(&id)?;
    let report = reporter(progress.clone());
    let work = move |store: &Store| store.zip_world(&id, &world, &file, &report);
    app.downloads.change(&progress, store, work).await?;
    Ok(true)
}

/// Works out how much smaller a world can be.
#[tauri::command]
pub async fn world_land(
    app: App<'_>,
    id: String,
    world: String,
    progress: Channel<Step>,
) -> Result<Land> {
    let store = app.store.lock().await.claim(&id)?;
    let report = reporter(progress.clone());
    let work = move |store: &Store| store.land(&id, &world, &report);
    app.downloads.change(&progress, store, work).await
}

#[tauri::command]
pub async fn make_world_smaller(
    app: App<'_>,
    id: String,
    world: String,
    seconds: u32,
    progress: Channel<Step>,
) -> Result<()> {
    let store = app.store.lock().await.claim(&id)?;
    let report = reporter(progress.clone());
    let work = move |store: &Store| store.make_smaller(&id, &world, seconds, &report);
    app.downloads.change(&progress, store, work).await
}

/// Finds the worlds among files that were dropped on the window.
#[tauri::command]
pub async fn sort_maps(app: App<'_>, id: String, paths: Vec<PathBuf>) -> Result<Sorted> {
    let store = app.store.lock().await.clone();
    in_background(move || store.sort_maps(&id, &paths)).await
}

/// Returns nothing when the player closes the file picker.
#[tauri::command]
pub async fn choose_maps(handle: AppHandle, app: App<'_>, id: String) -> Result<Option<Sorted>> {
    // Windows can't show files and folders to choose from in one window, so for an
    // unpacked map it is the file inside.
    let picker = handle.dialog().file();
    let picker = picker.add_filter(
        "A zip, or the level.dat in an unpacked map",
        &["zip", "dat"],
    );
    let Some(files) = picker.blocking_pick_files() else {
        return Ok(None);
    };
    let files: Result<Vec<PathBuf>> = files.into_iter().map(local).collect();
    sort_maps(app, id, files?).await.map(Some)
}

/// Returns the names of the worlds that are in the pack now.
#[tauri::command]
pub async fn add_map(
    app: App<'_>,
    id: String,
    path: PathBuf,
    progress: Channel<Step>,
) -> Result<Vec<String>> {
    let store = app.store.lock().await.claim(&id)?;
    let work = move |store: &Store| store.add_map(&id, &path);
    app.downloads.change(&progress, store, work).await
}
