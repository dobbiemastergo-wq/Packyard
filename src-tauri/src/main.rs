// Don't open a console window next to the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts;
mod app_update;
mod block_models;
mod builds;
mod by_hand;
mod content;
mod contents;
mod crashed;
mod culprit;
mod desktop;
mod direct;
mod downloads;
mod errors;
mod faster;
mod favourites;
mod friends;
mod game_settings;
mod history;
mod library;
mod maximised;
mod memory;
mod mod_settings;
mod modpacks;
mod moving;
mod opened;
mod ores;
mod pack_files;
mod packs_folder;
mod recipes;
mod repairing;
mod seed_map;
mod server_pack;
mod servers;
mod settings;
mod share;
mod skins;
mod speed;
mod storage;
mod trying;
mod updates;
mod whole;
mod world_changes;
mod worlds;

use downloads::Downloads;
use friends::Friends;
use modwright_core::{
    ACCOUNTS, Accounts, Api, Desktop, Endpoints, Error, Launcher, Loader, Pack, PackList,
    PacksFolder, Result, Store, open_launcher,
};
use serde::Serialize;
use skins::Skins;
use tauri::{Manager, State, ipc::Channel};
use tauri_plugin_dialog::FilePath;
use tauri_plugin_window_state::StateFlags;
use tokio::sync::Mutex;

struct Packyard {
    api: Api,
    /// Locked for the whole of any quick change, so two changes can't overlap.
    /// Nothing that takes long may keep it locked, because then the whole app waits.
    /// Such work uses a copy of the store: as it is to make a new pack or only read
    /// one, or a claimed one to change a pack.
    store: Mutex<Store>,
    folder: PacksFolder,
    /// Locked while the official launcher's files change.
    launcher: Mutex<()>,
    downloads: Downloads,
}

type App<'a> = State<'a, Packyard>;

#[derive(Clone, Serialize)]
struct Step {
    done: usize,
    total: usize,
}

fn reporter(channel: Channel<Step>) -> impl Fn(usize, usize) + Send + Sync {
    // If the window is gone there is nobody left to tell.
    move |done, total| drop(channel.send(Step { done, total }))
}

#[tauri::command]
async fn list_packs(app: App<'_>) -> Result<PackList> {
    app.store.lock().await.list()
}

#[tauri::command]
async fn minecraft_versions(app: App<'_>, snapshots: bool) -> Result<Vec<String>> {
    if snapshots {
        return app.api.minecraft_snapshots_too().await;
    }
    app.api.minecraft_versions().await
}

#[tauri::command]
async fn available_loaders(app: App<'_>, minecraft: String) -> Result<Vec<Loader>> {
    Ok(app.api.available_loaders(&minecraft).await)
}

#[tauri::command]
async fn april_fools_versions(app: App<'_>) -> Result<Vec<String>> {
    app.api.april_fools_versions().await
}

#[tauri::command]
async fn loader_versions(app: App<'_>, minecraft: String, loader: Loader) -> Result<Vec<String>> {
    app.api.loader_versions(loader, &minecraft).await
}

#[tauri::command]
async fn create_pack(
    app: App<'_>,
    name: String,
    minecraft: String,
    loader: Loader,
    loader_version: Option<String>,
) -> Result<Pack> {
    let store = app.store.lock().await.clone();
    let chosen = loader_version.as_deref();
    let pack = store
        .create(&app.api, &name, &minecraft, loader, chosen)
        .await?;
    game_settings::start(&*app.store.lock().await, &pack);
    Ok(pack)
}

#[tauri::command]
async fn delete_pack(app: App<'_>, id: String) -> Result<()> {
    app.store.lock().await.delete(&id)?;
    let _turn = app.launcher.lock().await;
    // The pack is gone either way. A leftover entry in the official launcher or a
    // shortcut is harmless, and the player can delete it there.
    let _ = Launcher::find().and_then(|launcher| launcher.remove(&id));
    let _ = Desktop::find().and_then(|desktop| desktop.remove_pack(&id));
    Ok(())
}

/// How the game is started.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Played {
    /// By Packyard itself.
    Started,
    /// Started without signing in, so not for servers.
    StartedOffline,
    /// The official launcher opens with the pack selected.
    Launcher,
    /// It was open already, and then it may have another pack selected.
    LauncherWasOpen,
}

/// Starts the pack, or adds it to the official Minecraft Launcher and opens that.
#[tauri::command]
async fn play(
    app: App<'_>,
    accounts: State<'_, Accounts>,
    id: String,
    progress: Channel<Step>,
) -> Result<Played> {
    let work = async {
        if let Some(player) = direct::player(&app, &accounts).await? {
            direct::start(&app, &id, &player, None, &progress).await?;
            return Ok(if player.offline {
                Played::StartedOffline
            } else {
                Played::Started
            });
        }
        Ok(if hand_over(&app, &id).await? {
            Played::LauncherWasOpen
        } else {
            Played::Launcher
        })
    };
    app.downloads.run(&progress, work).await
}

pub(crate) async fn hand_over(app: &App<'_>, id: &str) -> Result<bool> {
    let _turn = app.launcher.lock().await;
    let store = app.store.lock().await.clone();
    store.check_free(id)?;
    // The pack can be played without it too.
    let _ = app.store.lock().await.share_settings();
    let launcher = Launcher::find()?;
    let (pack, game) = (store.get(id)?, store.game_folder(id)?);
    let options = store.launch_options(id)?;
    let ready = modwright_core::launcher_is_open() && launcher.knows(&pack, &game, &options);
    if !ready {
        launcher.add(&app.api, &pack, &game, &options).await?;
    }
    open_launcher()?;
    Ok(ready)
}

/// Whether the official launcher is in the way of playing, and may be closed. It
/// isn't when only this pack is played, and it knows the pack as it is now.
#[tauri::command]
async fn can_close_launcher(
    app: App<'_>,
    accounts: State<'_, Accounts>,
    id: Option<String>,
) -> Result<bool> {
    if direct::account(&app, &accounts).await?.is_some() || !modwright_core::can_close_launcher() {
        return Ok(false);
    }
    let Some(id) = id else { return Ok(true) };
    let store = app.store.lock().await.clone();
    let knows = || -> Result<bool> {
        let options = store.launch_options(&id)?;
        Ok(Launcher::find()?.knows(&store.get(&id)?, &store.game_folder(&id)?, &options))
    };
    // Playing itself says what is wrong.
    Ok(!knows().unwrap_or(false))
}

#[tauri::command]
async fn close_launcher() -> Result<()> {
    modwright_core::close_launcher().await
}

/// Ids of the packs whose game is running.
#[tauri::command(async)]
fn playing(app: tauri::AppHandle) -> Vec<String> {
    let games = modwright_core::playing();
    memory::games(&app, !games.is_empty());
    games
}

/// Says whether the game closed.
#[tauri::command]
async fn stop(id: String) -> Result<bool> {
    modwright_core::stop(&id).await
}

#[tauri::command]
async fn force_stop(id: String) -> Result<()> {
    modwright_core::force_stop(&id).await
}

pub(crate) fn local(file: FilePath) -> Result<std::path::PathBuf> {
    file.into_path()
        .map_err(|_| Error::msg("Choose a file on this PC"))
}

fn main() {
    // The uninstaller asks for this, see installer.nsh.
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--clean-up")
    {
        return desktop::clean_up();
    }
    tauri::Builder::default()
        // Has to come first. A second copy would delete the unfinished work of
        // this one, so opening it again shows this window instead.
        .plugin(tauri_plugin_single_instance::init(
            |app, arguments, folder| {
                opened::ask(app, arguments.into_iter().skip(1), folder.as_ref());
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            },
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        // Opens the window where it was, as large as it was.
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(accounts::SigningIn::default())
        .manage(app_update::AppUpdate::default())
        .manage(server_pack::LastServer::default())
        .manage(opened::Opened::at_start())
        .manage(memory::Memory::default())
        .manage(recipes::Books::default())
        .manage(maximised::Maximised::default())
        .on_window_event(memory::follow)
        .on_window_event(maximised::follow)
        .setup(|app| {
            // Not in AppData: Windows can redirect what Microsoft Store apps, such
            // as the official launcher, write there. This can move the folder, so it
            // comes before anything that uses it.
            let data = modwright_core::data_folder(&app.path().home_dir()?);
            errors::start(&data);
            app.manage(Skins::open(data.join("skins"))?);
            app.manage(Friends::open(data.join("friends.json"))?);
            app.manage(Accounts::at(data.join(ACCOUNTS))?);
            let folder = PacksFolder::new(&data);
            let store = folder.open()?;
            storage::tidy(&store);
            app.manage(Packyard {
                api: Api::new(Endpoints::default())?,
                store: Mutex::new(store),
                folder,
                launcher: Mutex::default(),
                downloads: Downloads::default(),
            });
            desktop::offer_to_open();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_packs,
            minecraft_versions,
            available_loaders,
            april_fools_versions,
            loader_versions,
            create_pack,
            delete_pack,
            play,
            can_close_launcher,
            close_launcher,
            playing,
            stop,
            force_stop,
            downloads::stop_download,
            desktop::has_shortcut,
            desktop::add_shortcut,
            desktop::remove_shortcut,
            desktop::opens_pack_files,
            desktop::open_pack_files,
            desktop::opens_links,
            desktop::open_links,
            opened::take_opened,
            opened::follow_install_link,
            opened::preview_opened,
            opened::import_opened,
            content::search_content,
            content::add_content,
            content::find_stand_ins,
            content::use_stand_in,
            content::shader_mod,
            content::switch_files,
            content::project_page,
            content::dependency_map,
            content::find_page,
            content::version_choices,
            content::check_version,
            content::apply_version,
            content::pin_file,
            content::open_link,
            contents::contents,
            contents::added_by_you,
            contents::order_resource_packs,
            contents::save_mod_group,
            contents::remove_schematic,
            contents::schematic_targets,
            contents::copy_schematic,
            by_hand::find_by_hand,
            by_hand::add_files,
            by_hand::choose_files,
            library::library,
            library::set_group,
            library::pin_pack,
            library::copy_pack,
            library::waiting_updates,
            packs_folder::packs_folder,
            packs_folder::choose_packs_folder,
            packs_folder::usual_packs_folder,
            packs_folder::move_packs,
            pack_files::import_pack,
            pack_files::export_extras,
            pack_files::export_pack,
            pack_files::save_help_file,
            pack_files::missing_files,
            pack_files::skip_missing,
            pack_files::open_missing,
            pack_files::collect_downloads,
            pack_files::choose_download,
            repairing::repair_pack,
            repairing::replace_file,
            server_pack::make_server,
            server_pack::show_server,
            updates::check_updates,
            updates::apply_updates,
            updates::apply_held_back,
            updates::last_run,
            updates::list_backups,
            updates::back_up,
            updates::name_backup,
            updates::restore_backup,
            updates::last_working,
            updates::restore_working,
            moving::check_move,
            moving::find_move_ports,
            moving::can_test_start,
            moving::test_move,
            moving::move_pack,
            moving::move_copy,
            content::news,
            accounts::list_accounts,
            accounts::sign_in,
            accounts::cancel_sign_in,
            accounts::refresh_account,
            accounts::choose_account,
            accounts::look_at_account,
            accounts::worn_skin,
            accounts::wear_skin,
            accounts::wear_cape,
            accounts::sign_out,
            skins::list_skins,
            skins::save_skin,
            skins::delete_skin,
            skins::player_skin,
            skins::export_skin,
            skins::show_exported_skin,
            skins::open_skin_site,
            history::list_worlds,
            history::back_up_world,
            history::play_backups,
            history::save_play_backups,
            history::back_up_played,
            history::missed_backups,
            history::caught_up,
            history::launcher_worlds,
            history::bring_world,
            history::pack_of_worlds,
            history::restore_world,
            history::copy_world,
            history::delete_world,
            history::delete_world_backup,
            history::world_icon,
            history::list_screenshots,
            history::read_screenshot,
            history::delete_screenshot,
            history::show_screenshot,
            history::list_logs,
            history::read_log,
            history::share_log,
            history::play_time,
            library::play_times,
            history::open_pack_folder,
            mod_settings::mod_settings,
            mod_settings::mod_settings_text,
            mod_settings::change_mod_setting,
            mod_settings::save_mod_settings_text,
            mod_settings::undo_mod_settings,
            mod_settings::keys,
            mod_settings::change_key,
            modpacks::search_modpacks,
            modpacks::install_modpack,
            modpacks::other_packs,
            modpacks::modpack_versions,
            modpacks::modpack_contents,
            modpacks::maker,
            modpacks::bring_over,
            servers::list_servers,
            servers::recent_servers,
            servers::join_server,
            servers::server_status,
            servers::save_server,
            servers::public_servers,
            servers::add_public_server,
            servers::remove_server,
            settings::app_settings,
            settings::save_app_settings,
            settings::check_memory,
            settings::pack_settings,
            settings::save_pack_settings,
            settings::rename_pack,
            settings::pack_picture,
            settings::own_picture,
            settings::set_pack_picture,
            settings::pack_cover,
            settings::set_pack_cover,
            settings::remove_pack_picture,
            settings::list_javas,
            settings::choose_java,
            game_settings::new_pack_settings,
            game_settings::save_new_pack_settings,
            game_settings::copy_game_settings,
            game_settings::can_undo_game_settings,
            game_settings::undo_game_settings,
            game_settings::sharing_choices,
            game_settings::sharing_offer,
            game_settings::decline_sharing,
            game_settings::choose_sharing,
            game_settings::share_settings,
            game_settings::pack_sharing,
            game_settings::put_back_own_settings,
            share::share_pack,
            share::read_code,
            share::install_shared,
            storage::storage,
            storage::pack_storage,
            storage::delete_backups,
            storage::unused_versions,
            storage::delete_versions,
            storage::all_screenshots,
            builds::choose_build,
            builds::save_build,
            block_models::block_models,
            block_models::game_textures,
            recipes::recipe_book,
            recipes::recipes_of,
            recipes::recipe_icons,
            ores::ore_versions,
            ores::ore_data,
            seed_map::seed_worlds,
            seed_map::seed_info,
            seed_map::seed_from_text,
            seed_map::seed_tile,
            seed_map::send_waypoints,
            seed_map::seed_find,
            seed_map::create_world,
            seed_map::seed_explored,
            seed_map::world_tile,
            seed_map::save_world_picture,
            seed_map::seed_places,
            seed_map::seed_spawn,
            seed_map::seed_nearest_structure,
            seed_map::seed_route_places,
            seed_map::seed_nearest_biome,
            crashed::last_crash,
            crashed::dismiss_crash,
            crashed::missing_mod,
            crashed::give_memory,
            crashed::reset_mod_settings,
            crashed::explains_crashes,
            crashed::explain_crashes,
            culprit::current_search,
            culprit::start_search,
            culprit::answer_search,
            culprit::undo_answer,
            culprit::resume_search,
            culprit::end_search,
            favourites::favourites,
            favourites::set_favourite,
            favourites::find_collection,
            favourites::collection_news,
            favourites::collection_seen,
            favourites::stop_following,
            favourites::which_fit,
            favourites::create_pack_with,
            faster::faster_mods,
            faster::add_faster_mods,
            speed::measure_speed,
            speed::stop_measuring,
            speed::speed_runs,
            trying::try_mod,
            trying::list_trials,
            trying::keep_mod,
            trying::check_removal,
            trying::unneeded_mods,
            trying::remove_files,
            worlds::recent_worlds,
            worlds::play_world,
            worlds::play_with_friends,
            worlds::world_details,
            worlds::list_data_packs,
            worlds::search_data_packs,
            worlds::add_data_pack,
            worlds::remove_data_pack,
            world_changes::change_world_settings,
            world_changes::carried_in_backup,
            world_changes::restore_inventory,
            world_changes::area_choices,
            world_changes::restore_area,
            world_changes::save_world_zip,
            world_changes::world_land,
            world_changes::make_world_smaller,
            world_changes::sort_maps,
            world_changes::choose_maps,
            world_changes::add_map,
            friends::list_friends,
            friends::add_friend,
            friends::remove_friend,
            whole::newer_versions,
            whole::pack_edition,
            whole::check_whole,
            whole::compare_pack,
            whole::apply_whole,
            app_update::find_app_update,
            app_update::install_app_update,
            errors::note_error,
        ])
        .build(tauri::generate_context!())
        .expect("Packyard couldn't start")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                maximised::keep(app);
            }
        });
}
