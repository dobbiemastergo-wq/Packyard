use std::collections::BTreeMap;

use modwright_core::{Pack, PackInfo, Result, Waiting};
use tauri::ipc::Channel;

use crate::{App, Step, reporter};

#[tauri::command]
pub async fn library(app: App<'_>) -> Result<BTreeMap<String, PackInfo>> {
    app.store.lock().await.library()
}

#[tauri::command]
pub async fn set_group(app: App<'_>, id: String, group: Option<String>) -> Result<()> {
    app.store.lock().await.set_group(&id, group.as_deref())
}

#[tauri::command]
pub async fn pin_pack(app: App<'_>, id: String, pinned: bool) -> Result<()> {
    app.store.lock().await.pin_pack(&id, pinned)
}

#[tauri::command]
pub async fn copy_pack(
    app: App<'_>,
    id: String,
    name: String,
    worlds: bool,
    progress: Channel<Step>,
) -> Result<Pack> {
    // Held, so that the pack can't change halfway.
    let store = app.store.lock().await.claim(&id)?;
    let report = reporter(progress.clone());
    let work = store.copy_pack(&id, &name, worlds, &report);
    app.downloads.run(&progress, work).await
}

/// How long each pack was played, in seconds. Reading many logs takes a while, so
/// other work can come in between.
#[tauri::command]
pub async fn play_times(app: App<'_>) -> Result<BTreeMap<String, u64>> {
    let packs = app.store.lock().await.list()?.packs;
    let mut all = BTreeMap::new();
    for pack in packs {
        // One that was just deleted, or can't be read, doesn't count.
        if let Ok(time) = app.store.lock().await.play_time(&pack.id) {
            all.insert(pack.id, time.seconds);
        }
    }
    Ok(all)
}

/// Only reads the pack, so it doesn't keep the store locked while it waits.
#[tauri::command]
pub async fn waiting_updates(app: App<'_>, id: String) -> Result<Waiting> {
    let store = app.store.lock().await.clone();
    store.waiting_updates(&app.api, &id).await
}
