//! Commands for measuring how fast a pack runs.

use modwright_core::{Result, SpeedRun};

use crate::App;

/// Takes a minute, so it doesn't keep the store locked.
#[tauri::command]
pub async fn measure_speed(app: App<'_>, id: String) -> Result<SpeedRun> {
    let store = app.store.lock().await.clone();
    store.measure_speed(&id).await
}

#[tauri::command]
pub async fn stop_measuring(app: App<'_>, id: String) -> Result<()> {
    app.store.lock().await.stop_measuring(&id)
}

#[tauri::command]
pub async fn speed_runs(app: App<'_>, id: String) -> Result<Vec<SpeedRun>> {
    app.store.lock().await.speed_runs(&id)
}
