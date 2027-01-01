//! Starting the game from here, for who signed in and didn't choose the official
//! launcher in the settings.

use modwright_core::{Accounts, Destination, Error, Launcher, Result, Session};
use tauri::ipc::Channel;
use uuid::Uuid;

use crate::{App, Step, reporter};

/// The account that plays the game, or nothing if the official launcher does it.
pub async fn account(app: &App<'_>, accounts: &Accounts) -> Result<Option<Uuid>> {
    if app.store.lock().await.defaults()?.official_launcher {
        return Ok(None);
    }
    Ok(accounts.list()?.current)
}

/// The same, ready to play.
pub async fn player(app: &App<'_>, accounts: &Accounts) -> Result<Option<Session>> {
    match account(app, accounts).await? {
        Some(id) => Ok(Some(accounts.player(id).await?)),
        None => Ok(None),
    }
}

/// Starts the pack, straight to a server or a world if there is one.
pub async fn start(
    app: &App<'_>,
    id: &str,
    player: &Session,
    to: Option<&Destination>,
    progress: &Channel<Step>,
) -> Result<()> {
    if player.offline && matches!(to, Some(Destination::Server(_))) {
        return Err(Error::msg(
            "Couldn't sign you in to Minecraft, so you can't join a server now. Check your internet connection, or try again later.",
        ));
    }
    let _turn = app.launcher.lock().await;
    let store = app.store.lock().await.clone();
    store.check_free(id)?;
    // The pack can be played without it too.
    let _ = app.store.lock().await.share_settings();
    let (pack, game) = (store.get(id)?, store.game_folder(id)?);
    let options = store.launch_options(id)?;
    let report = reporter(progress.clone());
    Launcher::find()?
        .start(&app.api, &pack, &game, &options, player, to, &report)
        .await
}
