//! What Packyard adds to Windows itself: shortcuts to packs and worlds, and opening
//! pack files and links from Modrinth. The uninstaller takes it all away again,
//! and signs out.

use modwright_core::{Desktop, Error, Result, Shortcut};
#[cfg(windows)]
use modwright_core::{FileType, LinkType};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

use crate::App;

/// Without the app and its window. Nobody is there to read what goes wrong.
pub fn clean_up() {
    let _ = Desktop::find().and_then(|desktop| desktop.remove_all());
    if let Some(home) = std::env::home_dir() {
        modwright_core::forget_accounts(&home);
    }
    #[cfg(windows)]
    for kind in [FileType::modrinth(), FileType::packyard()] {
        let _ = kind.clean_up();
    }
    #[cfg(windows)]
    let _ = LinkType::default().clean_up();
}

/// Not while developing, because that program is gone after the next build.
pub fn offer_to_open() {
    #[cfg(all(windows, not(debug_assertions)))]
    if let Ok(program) = std::env::current_exe() {
        // Packs can always be imported and found in the app itself.
        let _ = FileType::modrinth().offer(&program);
        let _ = FileType::packyard().offer(&program);
        let _ = LinkType::default().offer(&program);
    }
}

/// These are about the pack, or about one world in it.
#[tauri::command(async)]
pub fn has_shortcut(id: String, world: Option<String>) -> bool {
    Desktop::find().is_ok_and(|desktop| desktop.has(shortcut(&id, &world)))
}

#[tauri::command]
pub async fn add_shortcut(app: App<'_>, id: String, world: Option<String>) -> Result<()> {
    let store = app.store.lock().await;
    let name = match &world {
        Some(world) => store.world_to_play(&id, world)?.0,
        None => store.get(&id)?.name,
    };
    let program = std::env::current_exe()?;
    Desktop::find()?.add(&program, shortcut(&id, &world), &name)
}

#[tauri::command(async)]
pub fn remove_shortcut(id: String, world: Option<String>) -> Result<()> {
    Desktop::find()?.remove(shortcut(&id, &world))
}

fn shortcut<'a>(pack_id: &'a str, world: &'a Option<String>) -> Shortcut<'a> {
    Shortcut {
        pack_id,
        world: world.as_deref(),
    }
}

/// Whether double-clicking a pack file opens it in Packyard.
#[tauri::command(async)]
pub fn opens_pack_files() -> bool {
    #[cfg(windows)]
    return FileType::modrinth().is_ours();
    #[cfg(not(windows))]
    false
}

/// False if the player has to choose it in the Windows settings, which then open.
#[tauri::command(async)]
pub fn open_pack_files(handle: AppHandle) -> Result<bool> {
    #[cfg(windows)]
    let done = FileType::modrinth().take()?;
    #[cfg(not(windows))]
    let done = false;
    if !done {
        open_default_apps(&handle)?;
    }
    Ok(done)
}

/// Whether the install buttons on Modrinth's website open Packyard.
#[tauri::command(async)]
pub fn opens_links() -> bool {
    #[cfg(windows)]
    return LinkType::default().is_ours();
    #[cfg(not(windows))]
    false
}

/// False if the player has to choose it in the Windows settings, which then open.
#[tauri::command(async)]
pub fn open_links(handle: AppHandle) -> Result<bool> {
    #[cfg(windows)]
    let done = LinkType::default().take(&std::env::current_exe()?)?;
    #[cfg(not(windows))]
    let done = false;
    if !done {
        open_default_apps(&handle)?;
    }
    Ok(done)
}

fn open_default_apps(handle: &AppHandle) -> Result<()> {
    handle
        .opener()
        .open_url("ms-settings:defaultapps", None::<&str>)
        .map_err(|e| Error::msg(format!("Couldn't open the Windows settings: {e}")))
}
