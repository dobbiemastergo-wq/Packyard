use std::time::{Duration, SystemTime};

use modwright_core::{Collected, Error, Extra, Imported, Missing, Result};
use serde::Deserialize;
use tauri::{AppHandle, Manager, ipc::Channel};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use crate::{App, Step, game_settings, local, reporter};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Modrinth,
    CurseForge,
    Zip,
    /// A small file to send to a friend.
    Packyard,
}

/// Returns nothing when the player closes the file picker.
#[tauri::command]
pub async fn import_pack(
    handle: AppHandle,
    app: App<'_>,
    progress: Channel<Step>,
) -> Result<Option<Imported>> {
    let picker = handle
        .dialog()
        .file()
        .add_filter("Modpack", &["mrpack", "packyard", "zip"]);
    let Some(file) = picker.blocking_pick_file() else {
        return Ok(None);
    };
    let file = local(file)?;
    let report = reporter(progress.clone());
    // Tells the window that there is something to show.
    report(0, 0);
    let store = app.store.lock().await.clone();
    let work = store.import_any(&app.api, &file, &report);
    let imported = app.downloads.run(&progress, work).await?;
    game_settings::start(&*app.store.lock().await, &imported.pack);
    Ok(Some(imported))
}

/// A name that a file can have.
pub fn legal(name: &str) -> String {
    let allowed = |c| if r#"<>:"/\|?*"#.contains(c) { '-' } else { c };
    name.chars().map(allowed).collect()
}

/// Saves what a helper needs to know. Returns the file's name, or nothing when the
/// player closes the file picker.
#[tauri::command]
pub async fn save_help_file(handle: AppHandle, app: App<'_>, id: String) -> Result<Option<String>> {
    let name = app.store.lock().await.get(&id)?.name;
    let picker = handle
        .dialog()
        .file()
        .add_filter("Zip file", &["zip"])
        .set_file_name(format!("{} help.zip", legal(&name)));
    let Some(file) = picker.blocking_save_file() else {
        return Ok(None);
    };
    let file = local(file)?;
    let version = handle.package_info().version.to_string();
    let store = app.store.lock().await.clone();
    store.help_file(&id, &version, &file)?;
    Ok(file.file_name().map(|n| n.to_string_lossy().into_owned()))
}

/// What the player can choose to put in a pack file.
#[tauri::command]
pub async fn export_extras(app: App<'_>, id: String) -> Result<Vec<Extra>> {
    app.store.lock().await.extras(&id)
}

/// Returns the names of files that couldn't be put in, or nothing when the player
/// closes the file picker.
#[tauri::command]
pub async fn export_pack(
    handle: AppHandle,
    app: App<'_>,
    id: String,
    format: Format,
    extras: Option<Vec<String>>,
) -> Result<Option<Vec<String>>> {
    let name = app.store.lock().await.get(&id)?.name;
    let (kind, ending) = match format {
        Format::Modrinth => ("Modrinth pack", "mrpack"),
        Format::CurseForge => ("CurseForge pack", "zip"),
        Format::Zip => ("Zip file", "zip"),
        Format::Packyard => ("Packyard pack", "packyard"),
    };
    let picker = handle
        .dialog()
        .file()
        .add_filter(kind, &[ending])
        .set_file_name(format!("{}.{ending}", legal(&name)));
    let Some(file) = picker.blocking_save_file() else {
        return Ok(None);
    };
    let file = local(file)?;
    // Nothing may change the pack while its files are read.
    let store = app.store.lock().await.claim(&id)?;
    Ok(Some(match format {
        Format::Modrinth => {
            store.export_with(&app.api, &id, extras.as_deref(), &file)?;
            Vec::new()
        }
        Format::CurseForge => {
            store
                .export_curseforge_with(&app.api, &id, extras.as_deref(), &file)
                .await?
        }
        Format::Zip => store.export_zip(&id, extras.as_deref(), &file)?,
        Format::Packyard => store.share_file(&app.api, &id, &file).await?,
    }))
}

#[tauri::command]
pub async fn missing_files(app: App<'_>, id: String) -> Result<Vec<Missing>> {
    app.store.lock().await.missing(&id)
}

#[tauri::command]
pub async fn skip_missing(app: App<'_>, id: String, page: String) -> Result<Vec<Missing>> {
    app.store.lock().await.skip_missing(&id, &page)
}

/// Only opens pages that the pack is waiting for.
#[tauri::command]
pub async fn open_missing(handle: AppHandle, app: App<'_>, id: String, page: String) -> Result<()> {
    let missing = app.store.lock().await.missing(&id)?;
    if !missing.iter().any(|m| m.page == page) {
        return Err(Error::msg("The pack already has that file"));
    }
    handle
        .opener()
        .open_url(page, None::<&str>)
        .map_err(|e| Error::msg(format!("Couldn't open your browser: {e}")))
}

/// Looks in the Downloads folder. `since` is in milliseconds since 1970.
#[tauri::command]
pub async fn collect_downloads(
    handle: AppHandle,
    app: App<'_>,
    id: String,
    since: u64,
    opened: String,
) -> Result<Collected> {
    let downloads = handle
        .path()
        .download_dir()
        .map_err(|e| Error::msg(format!("Couldn't find your Downloads folder: {e}")))?;
    let since = SystemTime::UNIX_EPOCH + Duration::from_millis(since);
    let store = app.store.lock().await;
    store
        .collect_downloads(&app.api, &id, &downloads, since, &opened)
        .await
}

/// Returns nothing when the player closes the file picker.
#[tauri::command]
pub async fn choose_download(
    handle: AppHandle,
    app: App<'_>,
    id: String,
    page: String,
) -> Result<Option<Collected>> {
    let picker = handle
        .dialog()
        .file()
        .add_filter("Mod or pack", &["jar", "zip"]);
    let Some(file) = picker.blocking_pick_file() else {
        return Ok(None);
    };
    let store = app.store.lock().await;
    let added = store
        .add_download(&app.api, &id, &page, &local(file)?)
        .await?;
    Ok(Some(added))
}
