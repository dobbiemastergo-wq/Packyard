//! Builds saved in files, for the tools.

use modwright_core::{Build, Plan, Result, open_build};
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

use crate::{local, pack_files::legal};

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

/// Returns false when the player closes the file picker.
#[tauri::command]
pub async fn save_build(
    handle: AppHandle,
    name: String,
    size: [usize; 3],
    palette: Vec<String>,
    blocks: Vec<u16>,
) -> Result<bool> {
    let picker = handle
        .dialog()
        .file()
        .add_filter("Litematica", &["litematic"])
        .add_filter("WorldEdit", &["schem"])
        .set_file_name(format!("{}.litematic", legal(&name)));
    let Some(file) = picker.blocking_save_file() else {
        return Ok(false);
    };
    let plan = Plan {
        name,
        size,
        palette,
        blocks,
    };
    plan.save(&local(file)?)?;
    Ok(true)
}
