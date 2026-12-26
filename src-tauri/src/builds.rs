//! Builds saved in files, for the tools.

use modwright_core::{Build, Result, open_build};
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

use crate::local;

/// Returns nothing when the player closes the file picker.
#[tauri::command]
pub async fn choose_build(handle: AppHandle) -> Result<Option<Build>> {
    let picker = handle
        .dialog()
        .file()
        .add_filter("Build", &["litematic", "schem", "nbt", "schematic"]);
    let Some(file) = picker.blocking_pick_file() else {
        return Ok(None);
    };
    open_build(&local(file)?).map(Some)
}
