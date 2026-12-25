//! Trying mods out, and what to know before a file is removed.

use modwright_core::{AddOutcome, Kind, Pack, Removal, Result, Store, Trial, Wanted};
use tauri::ipc::Channel;

use crate::{App, Step, content::add};

#[tauri::command]
pub async fn try_mod(
    app: App<'_>,
    id: String,
    project: String,
    progress: Channel<Step>,
) -> Result<AddOutcome> {
    let wanted = Wanted::new(Kind::Mod, &project);
    add(&app, &id, wanted, false, true, progress).await
}

/// The mods on trial in all packs.
#[tauri::command]
pub async fn list_trials(app: App<'_>) -> Result<Vec<Trial>> {
    app.store.lock().await.trials()
}

#[tauri::command]
pub async fn keep_mod(app: App<'_>, id: String, project: String) -> Result<()> {
    app.store.lock().await.keep_mod(&id, &project)
}

#[tauri::command]
pub async fn check_removal(
    app: App<'_>,
    id: String,
    paths: Vec<String>,
    along: bool,
) -> Result<Removal> {
    // Reads all mods of the pack, which takes a while in a large one.
    let store = app.store.lock().await.clone();
    store.check_removal(&id, &paths, along)
}

#[tauri::command]
pub async fn unneeded_mods(app: App<'_>, id: String) -> Result<Vec<String>> {
    let store = app.store.lock().await.clone();
    store.unneeded_mods(&id)
}

/// Makes a backup of these worlds first.
#[tauri::command]
pub async fn remove_files(
    app: App<'_>,
    id: String,
    paths: Vec<String>,
    worlds: Vec<String>,
    progress: Channel<Step>,
) -> Result<Pack> {
    let store = app.store.lock().await.claim(&id)?;
    let work = move |store: &Store| store.remove_files(&id, &paths, &worlds);
    app.downloads.change(&progress, store, work).await
}
