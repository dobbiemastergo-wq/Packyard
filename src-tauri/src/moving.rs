use std::collections::BTreeMap;

use modwright_core::{Applied, Loader, MoveReport, Pack, Port, Result, Store};
use tauri::ipc::Channel;

use crate::{App, Step, reporter};

/// Changes nothing in the pack.
/// Moving fails if the pack was changed in the meantime.
#[tauri::command]
pub async fn check_move(
    app: App<'_>,
    id: String,
    minecraft: String,
    loader: Loader,
    loader_version: Option<String>,
    stand_ins: BTreeMap<String, String>,
    progress: Channel<Step>,
) -> Result<MoveReport> {
    let store = app.store.lock().await.clone();
    let report = reporter(progress.clone());
    let chosen = loader_version.as_deref();
    let target = (minecraft.as_str(), loader);
    let work = store.check_move(&app.api, &id, target, chosen, stand_ins, &report);
    app.downloads.run(&progress, work).await
}

/// Community versions of a mod that has none where the pack is moving to.
#[tauri::command]
pub async fn find_move_ports(
    app: App<'_>,
    id: String,
    minecraft: String,
    loader: Loader,
    missing: String,
) -> Result<Vec<Port>> {
    let store = app.store.lock().await.clone();
    let target = (minecraft.as_str(), loader);
    store.find_ports(&app.api, &id, target, &missing).await
}

#[tauri::command]
pub async fn move_pack(
    app: App<'_>,
    id: String,
    minecraft: String,
    loader: Loader,
    progress: Channel<Step>,
) -> Result<Applied> {
    let store = app.store.lock().await.claim(&id)?;
    let work = move |store: &Store| store.move_pack(&id, &minecraft, loader);
    app.downloads.change(&progress, store, work).await
}

#[tauri::command]
pub async fn move_copy(
    app: App<'_>,
    id: String,
    minecraft: String,
    loader: Loader,
    name: String,
    worlds: bool,
    progress: Channel<Step>,
) -> Result<Pack> {
    let store = app.store.lock().await.claim(&id)?;
    let target = (minecraft.as_str(), loader);
    let report = reporter(progress.clone());
    let work = store.move_copy(&id, target, &name, worlds, &report);
    app.downloads.run(&progress, work).await
}
