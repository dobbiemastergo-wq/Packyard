//! Commands for the seed map.

use modwright_core::{
    Error, MapDimension, MapInfo, Place, Places, Result, SeedSearch, SeedView, SeedWorld, Want,
    Waypoint, WorldTile, find_seed, map_info, map_places, map_spawn, map_tile, nearest_biome,
    nearest_structure, route_places, save_picture, typed_seed,
};
use tauri::{AppHandle, ipc::Response};
use tauri_plugin_dialog::DialogExt;

use crate::{App, local};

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

/// Looks for a short while, so that the interface can stop between two calls.
#[tauri::command]
pub async fn seed_find(minecraft: String, wants: Vec<Want>, within: u32) -> Result<SeedSearch> {
    let now = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
    let start = now.as_nanos() as u64;
    let time = std::time::Duration::from_millis(500);
    work(move || find_seed(&minecraft, false, &wants, within, start, time)).await
}

/// Returns the name of the new world's folder.
#[tauri::command]
pub async fn create_world(
    app: App<'_>,
    pack: String,
    name: String,
    seed: String,
    large: bool,
    creative: bool,
) -> Result<String> {
    let store = app.store.lock().await;
    store.create_world(&pack, &name, &seed, large, creative)
}

/// Returns how many places weren't in the minimap yet.
#[tauri::command]
pub async fn send_waypoints(
    app: App<'_>,
    pack: String,
    world: String,
    dimension: MapDimension,
    places: Vec<Waypoint>,
) -> Result<usize> {
    let store = app.store.lock().await;
    store.send_waypoints(&pack, &world, dimension, &places)
}

/// With a world of the player's, what it already has shows as it really is.
#[tauri::command]
pub async fn seed_tile(
    app: App<'_>,
    view: SeedView,
    world: Option<(String, String)>,
    scale: i32,
    x: i32,
    z: i32,
) -> Result<Response> {
    let store = app.store.lock().await.clone();
    work(move || {
        let mut tile = map_tile(&view, scale, x, z)?;
        if let Some((pack, world)) = world {
            store.explored_tile(&pack, &world, &view, scale, x, z, &mut tile)?;
        }
        Ok(tile)
    })
    .await
    .map(Response::new)
}

#[tauri::command]
pub async fn seed_explored(
    app: App<'_>,
    pack: String,
    world: String,
    dimension: MapDimension,
) -> Result<Vec<(i32, i32)>> {
    let store = app.store.lock().await.clone();
    work(move || store.explored_chunks(&pack, &world, dimension)).await
}

/// A square of a world seen from above, for the world map.
#[tauri::command]
pub async fn world_tile(
    app: App<'_>,
    pack: String,
    world: String,
    dimension: MapDimension,
    step: i32,
    x: i32,
    z: i32,
) -> Result<WorldTile> {
    let store = app.store.lock().await.clone();
    work(move || store.world_tile(&pack, &world, dimension, step, x, z)).await
}

/// Returns the file's name, or nothing when the player closes the file picker.
#[tauri::command]
pub async fn save_world_picture(
    handle: AppHandle,
    name: String,
    picture: String,
) -> Result<Option<String>> {
    let legal: String = name
        .chars()
        .map(|c| if r#"<>:"/\|?*"#.contains(c) { '-' } else { c })
        .collect();
    let picker = handle
        .dialog()
        .file()
        .add_filter("Picture", &["png"])
        .set_file_name(format!("{legal}.png"));
    let Some(file) = picker.blocking_save_file() else {
        return Ok(None);
    };
    let file = local(file)?;
    save_picture(&file, &picture)?;
    Ok(file.file_name().map(|n| n.to_string_lossy().into_owned()))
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
    with_prize: bool,
) -> Result<Option<(i32, i32)>> {
    work(move || nearest_structure(&view, &kind, from, with_prize)).await
}

#[tauri::command]
pub async fn seed_route_places(
    view: SeedView,
    kind: String,
    from: (i32, i32),
    want: u32,
    with_prize: bool,
) -> Result<Vec<Place>> {
    work(move || route_places(&view, &kind, from, want, with_prize)).await
}

#[tauri::command]
pub async fn seed_nearest_biome(
    view: SeedView,
    biome: u8,
    from: (i32, i32),
) -> Result<Option<(i32, i32)>> {
    work(move || nearest_biome(&view, biome, from)).await
}
