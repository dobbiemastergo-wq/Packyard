use modwright_core::{Applied, LastRun, Pack, Result, Snapshot, Store, UpdateReport, Working};
use tauri::ipc::Channel;

use crate::{App, Step, reporter, servers::in_background};

/// Changes nothing in the pack.
/// Applying the updates fails if the pack was changed in the meantime.
#[tauri::command]
pub async fn check_updates(
    app: App<'_>,
    id: String,
    progress: Channel<Step>,
) -> Result<UpdateReport> {
    let store = app.store.lock().await.clone();
    let report = reporter(progress.clone());
    let work = store.check_updates(&app.api, &id, &report);
    app.downloads.run(&progress, work).await
}

#[tauri::command]
pub async fn apply_updates(
    app: App<'_>,
    id: String,
    keys: Vec<String>,
    progress: Channel<Step>,
) -> Result<Applied> {
    let store = app.store.lock().await.claim(&id)?;
    let work = move |store: &Store| store.apply_updates(&id, &keys);
    app.downloads.change(&progress, store, work).await
}

#[tauri::command]
pub async fn apply_held_back(
    app: App<'_>,
    id: String,
    group: usize,
    progress: Channel<Step>,
) -> Result<Applied> {
    let store = app.store.lock().await.claim(&id)?;
    let work = move |store: &Store| store.apply_held_back(&id, group);
    app.downloads.change(&progress, store, work).await
}

/// Nothing if the pack wasn't updated, or something else changed since.
#[tauri::command]
pub async fn last_run(app: App<'_>, id: String) -> Result<Option<LastRun>> {
    app.store.lock().await.last_run(&id)
}

/// Nothing if no game went fine yet, or the pack is still the same as then.
#[tauri::command]
pub async fn last_working(app: App<'_>, id: String) -> Result<Option<Working>> {
    let store = app.store.lock().await.clone();
    // Keeping a copy of the last game can mean copying all mods.
    in_background(move || {
        // Whatever goes wrong with that, the copy from before is still there.
        let _ = store.note_working(&id);
        store.last_working(&id)
    })
    .await
}

#[tauri::command]
pub async fn restore_working(app: App<'_>, id: String, progress: Channel<Step>) -> Result<Pack> {
    let store = app.store.lock().await.claim(&id)?;
    let work = move |store: &Store| store.restore_working(&id);
    app.downloads.change(&progress, store, work).await
}

#[tauri::command]
pub async fn list_backups(app: App<'_>, id: String) -> Result<Vec<Snapshot>> {
    app.store.lock().await.backups(&id)
}

/// An empty name takes it away.
#[tauri::command]
pub async fn name_backup(app: App<'_>, id: String, backup: String, name: String) -> Result<()> {
    app.store.lock().await.name_backup(&id, &backup, &name)
}

#[tauri::command]
pub async fn back_up(app: App<'_>, id: String, progress: Channel<Step>) -> Result<Snapshot> {
    let store = app.store.lock().await.claim(&id)?;
    let work = move |store: &Store| store.back_up(&id);
    app.downloads.change(&progress, store, work).await
}

#[tauri::command]
pub async fn restore_backup(
    app: App<'_>,
    id: String,
    backup: String,
    worlds: bool,
    progress: Channel<Step>,
) -> Result<Pack> {
    let store = app.store.lock().await.claim(&id)?;
    let work = move |store: &Store| store.restore(&id, &backup, worlds);
    app.downloads.change(&progress, store, work).await
}
