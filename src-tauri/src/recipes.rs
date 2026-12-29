//! How items are crafted, for the Recipes tool.

use std::{path::Path, sync::Arc};

use modwright_core::{
    Error, ItemIcons, Launcher, Loader, RecipeBook, RecipeItem, RecipesOf, Result, newest_game,
};
use serde::Serialize;
use tauri::State;
use tokio::sync::Mutex;

use crate::{App, block_models::folder, servers::in_background};

/// The book that was read last, and what it was read from.
#[derive(Default)]
pub struct Books(Mutex<Option<(String, Arc<RecipeBook>)>>);

#[derive(Serialize)]
pub struct Listed {
    minecraft: String,
    items: Vec<RecipeItem>,
}

/// The mods there are, so that a book is read again when they change.
fn listing(mods: &Path) -> String {
    let mut files: Vec<String> = std::fs::read_dir(mods)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|file| {
            let data = file.metadata().ok()?;
            Some(format!(
                "{:?} {} {:?}",
                file.file_name(),
                data.len(),
                data.modified().ok()
            ))
        })
        .collect();
    files.sort();
    files.join("\n")
}

/// The recipes of a pack, or of the game by itself.
async fn book(app: &App<'_>, books: &Books, pack: Option<String>) -> Result<Arc<RecipeBook>> {
    // Held while reading, so that the same book isn't read twice at once.
    let mut last = books.0.lock().await;
    let (minecraft, loader, mods) = match pack {
        Some(id) => {
            let store = app.store.lock().await.clone();
            let pack = store.get(&id)?;
            let mods = store.game_folder(&id)?.join("mods");
            (Some(pack.minecraft), pack.loader, Some(mods))
        }
        None => (None, Loader::Vanilla, None),
    };
    let key = format!(
        "{minecraft:?} {loader:?} {mods:?}\n{}",
        mods.as_deref().map(listing).unwrap_or_default()
    );
    if let Some((read, book)) = last.as_ref()
        && *read == key
    {
        return Ok(book.clone());
    }
    let (minecraft, game) = match minecraft {
        Some(version) => {
            let launcher = Launcher::find()?;
            let own = app.folder.data().join("game");
            let game = app.api.game_jar(launcher.folder(), &own, &version).await?;
            (version, game)
        }
        None => newest_game(&folder(app).await?)
            .ok_or_else(|| Error::msg("Couldn't get Minecraft. Check your connection."))?,
    };
    let read =
        in_background(move || RecipeBook::read(&game, &minecraft, loader, mods.as_deref())).await?;
    let read = Arc::new(read);
    *last = Some((key, read.clone()));
    Ok(read)
}

#[tauri::command]
pub async fn recipe_book(
    app: App<'_>,
    books: State<'_, Books>,
    pack: Option<String>,
) -> Result<Listed> {
    let book = book(&app, &books, pack).await?;
    Ok(Listed {
        minecraft: book.minecraft.clone(),
        items: book.items.clone(),
    })
}

#[tauri::command]
pub async fn recipes_of(
    app: App<'_>,
    books: State<'_, Books>,
    pack: Option<String>,
    item: String,
) -> Result<RecipesOf> {
    Ok(book(&app, &books, pack).await?.recipes_of(&item))
}

#[tauri::command]
pub async fn recipe_icons(
    app: App<'_>,
    books: State<'_, Books>,
    pack: Option<String>,
    ids: Vec<String>,
) -> Result<ItemIcons> {
    let book = book(&app, &books, pack).await?;
    in_background(move || Ok(book.icons(&ids))).await
}
