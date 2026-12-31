//! Commands for the servers a player has been on.

use modwright_core::{
    Accounts, Address, Destination, Launcher, Loader, Pack, RecentServer, Result, Server,
    ServerContent, ServerPage, ServerStatus, open_launcher,
};

use tauri::{State, ipc::Channel};

use crate::{App, Step, direct, game_settings, reporter};

#[tauri::command]
pub async fn list_servers(app: App<'_>, id: String) -> Result<Vec<Server>> {
    let store = app.store.lock().await.clone();
    in_background(move || store.servers(&id)).await
}

#[tauri::command]
pub async fn recent_servers(app: App<'_>) -> Result<Vec<RecentServer>> {
    let store = app.store.lock().await.clone();
    in_background(move || store.recent_servers()).await
}

#[tauri::command]
pub async fn public_servers(app: App<'_>, text: String, offset: u32) -> Result<ServerPage> {
    app.api.public_servers(&text, offset).await
}

/// Makes a pack with what a public server is played with, and the server in it.
#[tauri::command]
pub async fn add_public_server(
    app: App<'_>,
    name: String,
    address: String,
    content: ServerContent,
    progress: Channel<Step>,
) -> Result<Pack> {
    let store = app.store.lock().await.clone();
    let report = reporter(progress.clone());
    let work = async {
        match &content {
            ServerContent::Modpack { version, .. } => {
                store
                    .install_modpack_version(&app.api, version, &report)
                    .await
            }
            ServerContent::Vanilla { minecraft } => {
                store
                    .create(&app.api, &name, minecraft, Loader::Vanilla, None)
                    .await
            }
        }
    };
    let pack = app.downloads.run(&progress, work).await?;
    let store = app.store.lock().await;
    game_settings::start(&store, &pack);
    // A modpack can come with the server in its list already.
    let listed = store.servers(&pack.id)?;
    let address: Address = address.parse()?;
    if !listed.iter().any(|s| s.address == address.to_string()) {
        store.save_server(&pack.id, None, &name, &address.to_string())?;
    }
    Ok(pack)
}

/// Who is on a server. Nothing if it doesn't answer.
#[tauri::command]
pub async fn server_status(address: String) -> Result<Option<ServerStatus>> {
    let address: Address = address.parse()?;
    Ok(modwright_core::server_status(&address).await)
}

/// Adds a server, or changes the one with the address `old`.
#[tauri::command]
pub async fn save_server(
    app: App<'_>,
    id: String,
    old: Option<String>,
    name: String,
    address: String,
) -> Result<()> {
    let store = app.store.lock().await;
    store.save_server(&id, old.as_deref(), &name, &address)
}

#[tauri::command]
pub async fn remove_server(app: App<'_>, id: String, address: String) -> Result<()> {
    app.store.lock().await.remove_server(&id, &address)
}

/// Reading a lot of files takes a moment, and nothing else should wait for it.
pub async fn in_background<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| modwright_core::Error::msg(format!("Couldn't read the pack: {e}")))?
}

/// Like `play`, but the game goes straight to the server. Returns the name of
/// the installation to pick in the official launcher, or nothing if the game started.
#[tauri::command]
pub async fn join_server(
    app: App<'_>,
    accounts: State<'_, Accounts>,
    id: String,
    name: String,
    address: String,
    progress: Channel<Step>,
) -> Result<Option<String>> {
    let work = async {
        let to = Destination::Server(address.parse()?);
        go(&app, &accounts, &id, &name, &to, &progress).await
    };
    app.downloads.run(&progress, work).await
}

/// Starts the game straight to a server or a world. If the official launcher has to
/// do it, that opens with an installation for it, and this returns its name.
pub async fn go(
    app: &App<'_>,
    accounts: &Accounts,
    id: &str,
    name: &str,
    to: &Destination,
    progress: &Channel<Step>,
) -> Result<Option<String>> {
    if let Some(player) = direct::player(app, accounts).await? {
        direct::start(app, id, &player, Some(to), progress).await?;
        return Ok(None);
    }
    let _turn = app.launcher.lock().await;
    let store = app.store.lock().await.clone();
    store.check_free(id)?;
    // The pack can be played without it too.
    let _ = app.store.lock().await.share_settings();
    let picked = Launcher::find()?
        .add_joining(
            &app.api,
            &store.get(id)?,
            &store.game_folder(id)?,
            &store.launch_options(id)?,
            name,
            to,
        )
        .await?;
    open_launcher()?;
    Ok(Some(picked))
}
