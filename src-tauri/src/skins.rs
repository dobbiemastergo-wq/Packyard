use std::path::PathBuf;

use modwright_core::{Arms, Error, Players, Result, Skin, SkinList, SkinStore, WornCape, WornSkin};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use tokio::sync::Mutex;

use crate::local;

/// Where players can upload a skin without a launcher.
const SKIN_SITE: &str = "https://www.minecraft.net/en-us/login";

pub struct Skins {
    store: Mutex<SkinStore>,
    players: Players,
    /// The last file a skin was saved to, for "Show file".
    exported: Mutex<Option<PathBuf>>,
}

impl Skins {
    pub fn open(root: PathBuf) -> Result<Self> {
        Ok(Self {
            store: Mutex::new(SkinStore::open(root)?),
            players: Players::new()?,
            exported: Mutex::new(None),
        })
    }
}

#[tauri::command]
pub async fn list_skins(skins: State<'_, Skins>) -> Result<SkinList> {
    skins.store.lock().await.list()
}

#[tauri::command]
pub async fn save_skin(
    skins: State<'_, Skins>,
    id: Option<String>,
    name: String,
    arms: Arms,
    png: String,
) -> Result<Skin> {
    let store = skins.store.lock().await;
    store.save(id.as_deref(), &name, arms, &png)
}

#[tauri::command]
pub async fn delete_skin(skins: State<'_, Skins>, id: String) -> Result<()> {
    skins.store.lock().await.delete(&id)
}

#[tauri::command]
pub async fn player_skin(skins: State<'_, Skins>, name: String) -> Result<WornSkin> {
    skins.players.skin(&name).await
}

#[tauri::command]
pub async fn player_cape(skins: State<'_, Skins>, name: String) -> Result<WornCape> {
    skins.players.cape(&name).await
}

/// Returns the file's name, or nothing when the player closes the file picker.
#[tauri::command]
pub async fn export_skin(
    handle: AppHandle,
    skins: State<'_, Skins>,
    id: String,
) -> Result<Option<String>> {
    let name = skins.store.lock().await.get(&id)?.name;
    let legal: String = name
        .chars()
        .map(|c| if r#"<>:"/\|?*"#.contains(c) { '-' } else { c })
        .collect();
    let picker = handle
        .dialog()
        .file()
        .add_filter("Minecraft skin", &["png"])
        .set_file_name(format!("{legal}.png"));
    let Some(file) = picker.blocking_save_file() else {
        return Ok(None);
    };
    let file = local(file)?;
    skins.store.lock().await.export(&id, &file)?;
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned());
    *skins.exported.lock().await = Some(file);
    Ok(name)
}

#[tauri::command]
pub async fn show_exported_skin(handle: AppHandle, skins: State<'_, Skins>) -> Result<()> {
    let file = skins.exported.lock().await.clone();
    let file = file.ok_or_else(|| Error::msg("Save the skin file first"))?;
    handle
        .opener()
        .reveal_item_in_dir(file)
        .map_err(|e| Error::msg(format!("Couldn't show the file: {e}")))
}

#[tauri::command]
pub async fn open_skin_site(handle: AppHandle) -> Result<()> {
    handle
        .opener()
        .open_url(SKIN_SITE, None::<&str>)
        .map_err(|e| Error::msg(format!("Couldn't open your browser: {e}")))
}
