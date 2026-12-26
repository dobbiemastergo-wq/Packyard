//! Commands for the seed map.

use modwright_core::{
    Error, MapInfo, Places, Result, SeedView, SeedWorld, map_info, map_places, map_spawn, map_tile,
    nearest_biome, nearest_structure, typed_seed,
};
use tauri::ipc::Response;

use crate::App;

/// Working out a map is a lot of arithmetic, so it happens off the interface's thread.
async fn work<T: Send + 'static>(work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    let done = tauri::async_runtime::spawn_blocking(work).await;
    done.map_err(|e| Error::msg(format!("Couldn't work out the map: {e}")))?
}

#[tauri::command]
pub async fn seed_worlds(app: App<'_>) -> Result<Vec<SeedWorld>> {
    let store = app.store.lock().await.clone();
    work(move || store.seed_worlds()).await
}

#[tauri::command]
pub async fn seed_info(minecraft: String) -> Result<Option<MapInfo>> {
    work(move || Ok(map_info(&minecraft))).await
}

#[tauri::command]
pub fn seed_from_text(text: String) -> Option<String> {
    typed_seed(&text)
}

#[tauri::command]
pub async fn seed_tile(view: SeedView, scale: i32, x: i32, z: i32) -> Result<Response> {
    work(move || map_tile(&view, scale, x, z))
        .await
        .map(Response::new)
}

#[tauri::command]
pub async fn seed_places(
    view: SeedView,
    kinds: Vec<String>,
    x: (i32, i32),
    z: (i32, i32),
) -> Result<Places> {
    work(move || map_places(&view, &kinds, x, z)).await
}

#[tauri::command]
pub async fn seed_spawn(view: SeedView) -> Result<(i32, i32)> {
    work(move || map_spawn(&view)).await
}

#[tauri::command]
pub async fn seed_nearest_structure(
    view: SeedView,
    kind: String,
    from: (i32, i32),
) -> Result<Option<(i32, i32)>> {
    work(move || nearest_structure(&view, &kind, from)).await
}

#[tauri::command]
pub async fn seed_nearest_biome(
    view: SeedView,
    biome: u8,
    from: (i32, i32),
) -> Result<Option<(i32, i32)>> {
    work(move || nearest_biome(&view, biome, from)).await
}
