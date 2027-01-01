use std::collections::BTreeMap;

use modwright_core::{
    Accounts, Applied, Error, Launcher, Loader, MoveReport, Pack, Port, Result, Store, TestReport,
};
use tauri::{State, ipc::Channel};

use crate::{App, Step, reporter};

/// Changes nothing in the pack.
/// Moving fails if the pack was changed in the meantime.
#[tauri::command]
pub async fn check_move(
    app: App<'_>,
    id: String,
    minecraft: String,
    loader: Loader,
    loader_version: Option<String>,
    stand_ins: BTreeMap<String, String>,
    progress: Channel<Step>,
) -> Result<MoveReport> {
    let store = app.store.lock().await.clone();
    let report = reporter(progress.clone());
    let chosen = loader_version.as_deref();
    let target = (minecraft.as_str(), loader);
    let work = store.check_move(&app.api, &id, target, chosen, stand_ins, &report);
    app.downloads.run(&progress, work).await
}

/// Community versions of a mod that has none where the pack is moving to.
#[tauri::command]
pub async fn find_move_ports(
    app: App<'_>,
    id: String,
    minecraft: String,
    loader: Loader,
    missing: String,
) -> Result<Vec<Port>> {
    let store = app.store.lock().await.clone();
    let target = (minecraft.as_str(), loader);
    store.find_ports(&app.api, &id, target, &missing).await
}

/// Whether the game can be started to try a change: someone signed in here, or
/// to the official launcher.
#[tauri::command]
pub async fn can_test_start(accounts: State<'_, Accounts>) -> Result<bool> {
    Ok(cfg!(windows) && (accounts.list()?.current.is_some() || Launcher::find()?.has_account()))
}

/// Starts the game on a copy of the pack as the last check would make it.
/// Changes nothing in the pack.
#[tauri::command]
pub async fn test_move(
    app: App<'_>,
    accounts: State<'_, Accounts>,
    id: String,
    minecraft: String,
    loader: Loader,
    say: Channel<String>,
    progress: Channel<Step>,
) -> Result<TestReport> {
    if !can_test_start(accounts).await? {
        return Err(Error::msg(
            "Sign in to Minecraft first, in Packyard or in the Minecraft Launcher.",
        ));
    }
    let store = app.store.lock().await.clone();
    let launcher = Launcher::find()?;
    let report = reporter(progress.clone());
    // If the window is gone there is nobody left to tell.
    let say = move |text| drop(say.send(text));
    let target = (minecraft.as_str(), loader);
    let work = store.test_move(
        &app.api,
        &id,
        target,
        &launcher,
        &app.launcher,
        &say,
        &report,
    );
    app.downloads.run(&progress, work).await
}

#[tauri::command]
pub async fn move_pack(
    app: App<'_>,
    id: String,
    minecraft: String,
    loader: Loader,
    fixes: bool,
    progress: Channel<Step>,
) -> Result<Applied> {
    let store = app.store.lock().await.claim(&id)?;
    let work = move |store: &Store| store.move_pack(&id, &minecraft, loader, fixes);
    app.downloads.change(&progress, store, work).await
}

#[tauri::command]
#[expect(clippy::too_many_arguments)]
pub async fn move_copy(
    app: App<'_>,
    id: String,
    minecraft: String,
    loader: Loader,
    name: String,
    worlds: bool,
    fixes: bool,
    progress: Channel<Step>,
) -> Result<Pack> {
    let store = app.store.lock().await.claim(&id)?;
    let target = (minecraft.as_str(), loader);
    let report = reporter(progress.clone());
    let work = store.move_copy(&id, target, &name, worlds, fixes, &report);
    app.downloads.run(&progress, work).await
}
