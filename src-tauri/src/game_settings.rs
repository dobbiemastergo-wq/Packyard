use modwright_core::{
    Launcher, NewPackSettings, Pack, PackSharing, Result, SettingsCopy, SharingChoices,
    SharingReport, Store,
};

use crate::App;

/// Gives a new pack the player's own settings. The pack also works without them,
/// so a problem here is no reason to say that it couldn't be made.
pub fn start(store: &Store, pack: &Pack) {
    let launcher = Launcher::find().ok();
    let _ = store.start_new_pack(&pack.id, launcher.as_ref().map(Launcher::folder));
}

#[tauri::command]
pub async fn new_pack_settings(app: App<'_>) -> Result<NewPackSettings> {
    app.store.lock().await.new_pack_settings()
}

#[tauri::command]
pub async fn save_new_pack_settings(app: App<'_>, settings: NewPackSettings) -> Result<()> {
    app.store.lock().await.save_new_pack_settings(&settings)
}

#[tauri::command]
pub async fn copy_game_settings(
    app: App<'_>,
    id: String,
    to: Vec<String>,
    servers: bool,
) -> Result<Vec<SettingsCopy>> {
    app.store.lock().await.copy_game_settings(&id, &to, servers)
}

#[tauri::command]
pub async fn can_undo_game_settings(app: App<'_>, id: String) -> Result<bool> {
    app.store.lock().await.can_undo_game_settings(&id)
}

#[tauri::command]
pub async fn undo_game_settings(app: App<'_>, id: String) -> Result<()> {
    app.store.lock().await.undo_game_settings(&id)
}

#[tauri::command]
pub async fn sharing_choices(app: App<'_>) -> Result<SharingChoices> {
    app.store.lock().await.sharing_choices()
}

#[tauri::command]
pub async fn choose_sharing(
    app: App<'_>,
    choices: SharingChoices,
    from: Option<String>,
) -> Result<SharingReport> {
    let store = app.store.lock().await;
    store.choose_sharing(choices, from.as_deref())
}

#[tauri::command]
pub async fn share_settings(app: App<'_>) -> Result<SharingReport> {
    app.store.lock().await.share_settings()
}

#[tauri::command]
pub async fn pack_sharing(app: App<'_>, id: String) -> Result<PackSharing> {
    app.store.lock().await.pack_sharing(&id)
}

#[tauri::command]
pub async fn put_back_own_settings(app: App<'_>, id: String) -> Result<()> {
    app.store.lock().await.put_back_own_settings(&id)
}

#[tauri::command]
pub async fn sharing_offer(app: App<'_>) -> Result<Vec<String>> {
    app.store.lock().await.sharing_offer()
}

#[tauri::command]
pub async fn decline_sharing(app: App<'_>) -> Result<()> {
    app.store.lock().await.decline_sharing()
}
