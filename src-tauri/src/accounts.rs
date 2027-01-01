//! The accounts at the top of the window. Tokens stay on this side: the window
//! only gets names and skins.

use std::sync::{Arc, Mutex, PoisonError};

use modwright_core::{AccountList, Accounts, Arms, Error, Result, WornSkin};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::Notify;
use uuid::Uuid;

/// Stops the sign-in that is going on.
#[derive(Default)]
pub struct SigningIn(Mutex<Arc<Notify>>);

impl SigningIn {
    /// Only one can go on, so this stops the one before.
    fn next(&self) -> Arc<Notify> {
        let next = Arc::<Notify>::default();
        let mut now = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut *now, next.clone()).notify_one();
        next
    }
}

#[tauri::command]
pub async fn list_accounts(accounts: State<'_, Accounts>) -> Result<AccountList> {
    accounts.list()
}

/// Opens Microsoft's page in the browser, and waits until the player is done there.
#[tauri::command]
pub async fn sign_in(
    handle: AppHandle,
    accounts: State<'_, Accounts>,
    signing_in: State<'_, SigningIn>,
) -> Result<AccountList> {
    let stopped = signing_in.next();
    let work = async {
        let attempt = accounts.begin().await?;
        handle
            .opener()
            .open_url(attempt.url(), None::<&str>)
            .map_err(|e| Error::msg(format!("Couldn't open your browser: {e}")))?;
        let answer = attempt.answer().await;
        // The browser is in front now, whatever the answer is.
        if let Some(window) = handle.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
        accounts.finish(answer?).await
    };
    tokio::select! {
        biased;
        () = stopped.notified() => Err(Error::Stopped),
        done = work => done,
    }
}

#[tauri::command]
pub async fn cancel_sign_in(signing_in: State<'_, SigningIn>) -> Result<()> {
    signing_in.next();
    Ok(())
}

/// Gets the newest name and skin of the account in use, and checks that it can
/// still be used. Being offline changes nothing.
#[tauri::command]
pub async fn refresh_account(accounts: State<'_, Accounts>) -> Result<AccountList> {
    if let Some(id) = accounts.list()?.current {
        let _ = accounts.session(id).await;
    }
    accounts.list()
}

/// Gets the skin and capes of an account as they are now.
#[tauri::command]
pub async fn look_at_account(accounts: State<'_, Accounts>, id: Uuid) -> Result<AccountList> {
    accounts.look(id).await
}

/// The skin of an account as it is now, or nothing if there is none to keep.
#[tauri::command]
pub async fn worn_skin(accounts: State<'_, Accounts>, id: Uuid) -> Result<Option<WornSkin>> {
    accounts.worn_skin(id).await
}

#[tauri::command]
pub async fn wear_skin(
    accounts: State<'_, Accounts>,
    id: Uuid,
    png: String,
    arms: Arms,
) -> Result<AccountList> {
    accounts.wear_skin(id, &png, arms).await
}

/// No cape takes off the one that is worn.
#[tauri::command]
pub async fn wear_cape(
    accounts: State<'_, Accounts>,
    id: Uuid,
    cape: Option<Uuid>,
) -> Result<AccountList> {
    accounts.wear_cape(id, cape).await
}

#[tauri::command]
pub async fn choose_account(accounts: State<'_, Accounts>, id: Uuid) -> Result<AccountList> {
    accounts.choose(id)
}

#[tauri::command]
pub async fn sign_out(accounts: State<'_, Accounts>, id: Uuid) -> Result<AccountList> {
    accounts.sign_out(id)
}
