//! Updating a whole modpack, and matching a pack with a friend's.

use modwright_core::{
    Loader, NewPack, NewerVersions, PackVersion, Result, Store, WholeApplied, WholeChoices,
    WholeReport,
};
use serde::Deserialize;
use tauri::{AppHandle, ipc::Channel};
use tauri_plugin_dialog::DialogExt;

use crate::{App, Step, local, reporter};

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum From {
    Modrinth { version: String },
    Code { code: String },
    File,
}

#[tauri::command]
pub async fn newer_versions(app: App<'_>, id: String) -> Result<Option<NewerVersions>> {
    let store = app.store.lock().await.clone();
    store.newer_versions(&app.api, &id).await
}

/// The modpack's own version for the Minecraft the player picked.
#[tauri::command]
pub async fn pack_edition(
    app: App<'_>,
    id: String,
    minecraft: String,
    loader: Loader,
) -> Result<Option<PackVersion>> {
    let store = app.store.lock().await.clone();
    let target = (minecraft.as_str(), loader);
    store.own_edition(&app.api, &id, target).await
}

/// Changes nothing in the pack.
/// Returns nothing when the player closes the file picker.
#[tauri::command]
pub async fn check_whole(
    handle: AppHandle,
    app: App<'_>,
    id: String,
    from: From,
    progress: Channel<Step>,
) -> Result<Option<WholeReport>> {
    let new = match from {
        From::Modrinth { version } => NewPack::Modrinth(version),
        From::Code { code } => NewPack::Code(code),
        From::File => {
            let picker = handle
                .dialog()
                .file()
                .add_filter("Modpack", &["mrpack", "packyard"]);
            match picker.blocking_pick_file() {
                Some(file) => NewPack::File(local(file)?),
                None => return Ok(None),
            }
        }
    };
    let store = app.store.lock().await.clone();
    let report = reporter(progress.clone());
    let work = store.check_whole(&app.api, &id, new, &report);
    app.downloads.run(&progress, work).await.map(Some)
}

#[tauri::command]
pub async fn compare_pack(
    app: App<'_>,
    id: String,
    code: String,
    progress: Channel<Step>,
) -> Result<WholeReport> {
    let store = app.store.lock().await.clone();
    let report = reporter(progress.clone());
    let work = store.compare(&app.api, &id, &code, &report);
    app.downloads.run(&progress, work).await
}

#[tauri::command]
pub async fn apply_whole(
    app: App<'_>,
    id: String,
    choices: WholeChoices,
    progress: Channel<Step>,
) -> Result<WholeApplied> {
    let store = app.store.lock().await.claim(&id)?;
    let work = move |store: &Store| store.apply_whole(&id, choices);
    app.downloads.change(&progress, store, work).await
}
