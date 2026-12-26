//! The player's favourites, collections on Modrinth, and packs made from either.

use modwright_core::{Collection, Item, Loader, Result, Started};
use tauri::ipc::Channel;

use crate::{App, Step, game_settings, reporter};

#[tauri::command]
pub async fn favourites(app: App<'_>) -> Result<Vec<Item>> {
    app.store.lock().await.favourites()
}

#[tauri::command]
pub async fn set_favourite(app: App<'_>, item: Item, on: bool) -> Result<Vec<Item>> {
    app.store.lock().await.set_favourite(item, on)
}

#[tauri::command]
pub async fn find_collection(app: App<'_>, link: String) -> Result<Collection> {
    app.api.collection(&link).await
}

/// Ids of the projects that work with this Minecraft version and mod loader.
#[tauri::command]
pub async fn which_fit(
    app: App<'_>,
    items: Vec<Item>,
    minecraft: String,
    loader: Loader,
) -> Result<Vec<String>> {
    app.api.which_fit(&items, &minecraft, loader).await
}

#[tauri::command]
pub async fn create_pack_with(
    app: App<'_>,
    name: String,
    minecraft: String,
    loader: Loader,
    loader_version: Option<String>,
    items: Vec<Item>,
    progress: Channel<Step>,
) -> Result<Started> {
    let store = app.store.lock().await.clone();
    let report = reporter(progress.clone());
    let work = store.create_with(
        &app.api,
        &name,
        (&minecraft, loader, loader_version.as_deref()),
        &items,
        &report,
    );
    let started = app.downloads.run(&progress, work).await?;
    let store = app.store.lock().await;
    game_settings::start(&store, &started.pack);
    // The pack works without it, and the player can still switch them on.
    let _ = store.use_resource_packs(&started.pack.id);
    Ok(started)
}
