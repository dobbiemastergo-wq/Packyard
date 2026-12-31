//! Commands for one world: play it, open it for friends, what is known about it
//! and its data packs.

use modwright_core::{
    Accounts, AddedDataPack, DataPack, E4MC, Filter, FriendsMod, Kind, Launcher, Pack, RecentWorld,
    Result, SearchPage, Wanted, WorldDetails,
};
use serde::Serialize;
use tauri::{State, ipc::Channel};

use crate::{App, Step, content, direct, friends::Friends, reporter, servers};

#[tauri::command]
pub async fn recent_worlds(app: App<'_>) -> Result<Vec<RecentWorld>> {
    let store = app.store.lock().await.clone();
    servers::in_background(move || store.recent_worlds()).await
}

/// Like `play`, but the game goes straight to the world. Returns the name of the
/// installation to pick in the official launcher, or nothing if the game started.
#[tauri::command]
pub async fn play_world(
    app: App<'_>,
    accounts: State<'_, Accounts>,
    id: String,
    world: String,
    progress: Channel<Step>,
) -> Result<Option<String>> {
    let work = async {
        let (name, to) = app.store.lock().await.world_to_play(&id, &world)?;
        servers::go(&app, &accounts, &id, &name, &to, &progress).await
    };
    app.downloads.run(&progress, work).await
}

#[derive(Serialize)]
pub struct WithFriends {
    pack: Pack,
    /// The installation to pick in the official launcher. Nothing if this
    /// Minecraft can't go straight to a world, and the pack itself was selected.
    installation: Option<String>,
    /// The game started without the official launcher.
    started: bool,
    /// The game goes straight to the world.
    straight: bool,
}

/// Plays a world with e4mc in the pack, which only lets friends in unless the
/// player says that anyone may join.
#[tauri::command]
pub async fn play_with_friends(
    app: App<'_>,
    accounts: State<'_, Accounts>,
    friends: State<'_, Friends>,
    id: String,
    world: String,
    anyone: bool,
    progress: Channel<Step>,
) -> Result<WithFriends> {
    let needed = app.store.lock().await.friends_mod(&id)?;
    match needed {
        FriendsMod::Ready => {}
        FriendsMod::Off(path) => {
            app.store.lock().await.switch(&id, &[path], true)?;
        }
        FriendsMod::Missing => {
            let wanted = Wanted::new(Kind::Mod, E4MC);
            content::add(&app, &id, wanted, false, false, progress.clone()).await?;
        }
    }
    let only = if anyone {
        None
    } else {
        Some(friends.all().await?)
    };
    let work = async {
        let (pack, to) = {
            let store = app.store.lock().await;
            // Before the game starts, so that a world is never open by mistake.
            store.let_in(&id, only.as_deref())?;
            (store.get(&id)?, store.world_to_play(&id, &world).ok())
        };
        let started = direct::account(&app, &accounts).await?.is_some();
        let straight = to.is_some();
        let installation = match to {
            Some((name, to)) => servers::go(&app, &accounts, &id, &name, &to, &progress).await?,
            None => {
                match direct::player(&app, &accounts).await? {
                    Some(player) => direct::start(&app, &id, &player, None, &progress).await?,
                    None => drop(crate::hand_over(&app, &id).await?),
                }
                None
            }
        };
        Ok(WithFriends {
            pack,
            installation,
            started,
            straight,
        })
    };
    app.downloads.run(&progress, work).await
}

#[tauri::command]
pub async fn world_details(app: App<'_>, id: String, world: String) -> Result<WorldDetails> {
    let store = app.store.lock().await.clone();
    servers::in_background(move || {
        let minecraft = store.get(&id)?.minecraft;
        // Without it there are fewer names, but the rest still works.
        let jar = Launcher::find().map(|launcher| launcher.game_file(&minecraft));
        store.world_details(&id, &world, &jar.unwrap_or_default())
    })
    .await
}

#[tauri::command]
pub async fn list_data_packs(app: App<'_>, id: String, world: String) -> Result<Vec<DataPack>> {
    let store = app.store.lock().await.clone();
    store.data_packs(&app.api, &id, &world).await
}

#[tauri::command]
pub async fn search_data_packs(
    app: App<'_>,
    text: String,
    minecraft: String,
    filter: Filter,
    offset: u32,
) -> Result<SearchPage> {
    app.api
        .search_data_packs(&text, &minecraft, &filter, offset)
        .await
}

#[tauri::command]
pub async fn add_data_pack(
    app: App<'_>,
    id: String,
    world: String,
    project: String,
    progress: Channel<Step>,
) -> Result<AddedDataPack> {
    let store = app.store.lock().await.clone();
    let report = reporter(progress.clone());
    let work = async {
        let ready = store
            .prepare_data_pack(&app.api, &id, &world, &project, &report)
            .await?;
        // Only this part changes the world, and it can't be stopped halfway.
        app.store.lock().await.finish_data_pack(ready)
    };
    app.downloads.run(&progress, work).await
}

#[tauri::command]
pub async fn remove_data_pack(
    app: App<'_>,
    id: String,
    world: String,
    file: String,
    back_up: bool,
) -> Result<()> {
    let store = app.store.lock().await;
    store.remove_data_pack(&id, &world, &file, back_up)
}
