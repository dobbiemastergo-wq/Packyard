//! Finding, adding, switching and choosing the files in a pack.

use modwright_core::{
    AddOutcome, Applied, DependencyMap, Error, Filter, Found, Kind, Loader, NewsItem, Pack,
    ProjectPage, Result, SearchPage, ShaderMod, StandIns, Store, Switched, Update, VersionChoice,
    Wanted,
};
use tauri::{AppHandle, Url, ipc::Channel};
use tauri_plugin_opener::OpenerExt;

use crate::{App, Step, reporter};

#[tauri::command]
pub async fn search_content(
    app: App<'_>,
    kind: Kind,
    text: String,
    minecraft: String,
    loader: Loader,
    filter: Filter,
    offset: u32,
) -> Result<SearchPage> {
    app.api
        .search_with(kind, &text, (&minecraft, loader), &filter, offset)
        .await
}

#[tauri::command]
pub async fn add_content(
    app: App<'_>,
    id: String,
    kind: Kind,
    project: String,
    version: Option<String>,
    with_shader_mod: bool,
    progress: Channel<Step>,
) -> Result<AddOutcome> {
    let wanted = Wanted {
        version,
        ..Wanted::new(kind, &project)
    };
    add(&app, &id, wanted, with_shader_mod, false, progress).await
}

/// Adds something, on trial or not. Only the last part of it changes the pack.
pub async fn add(
    app: &App<'_>,
    id: &str,
    wanted: Wanted,
    with_shader_mod: bool,
    on_trial: bool,
    progress: Channel<Step>,
) -> Result<AddOutcome> {
    let store = app.store.lock().await.clone();
    let report = reporter(progress.clone());
    let work = async {
        let mut adding = None;
        loop {
            let ready = store
                .prepare_add(
                    &app.api,
                    id,
                    wanted.clone(),
                    with_shader_mod,
                    adding,
                    &report,
                )
                .await?;
            // Only this part changes the pack, and it can't be stopped halfway.
            let store = app.store.lock().await;
            let added = if on_trial {
                store.finish_try(&ready)?
            } else {
                store.finish_add(&ready)?
            };
            if let Some(added) = added {
                return Ok(added);
            }
            drop(store);
            adding = Some(ready);
        }
    };
    app.downloads.run(&progress, work).await
}

/// Only reads the pack, so it doesn't keep the store locked while it waits.
#[tauri::command]
pub async fn find_stand_ins(
    app: App<'_>,
    id: String,
    kind: Kind,
    project: String,
    error: String,
) -> Result<Option<StandIns>> {
    let store = app.store.lock().await.clone();
    let wanted = Wanted::new(kind, &project);
    store.find_stand_ins(&app.api, &id, wanted, &error).await
}

#[tauri::command]
pub async fn use_stand_in(app: App<'_>, id: String, missing: String, port: String) -> Result<()> {
    app.store.lock().await.use_stand_in(&id, &missing, &port)
}

/// Only reads the pack, so it doesn't keep the store locked while it waits.
#[tauri::command]
pub async fn shader_mod(app: App<'_>, id: String) -> Result<ShaderMod> {
    let store = app.store.lock().await.clone();
    store.shader_mod(&app.api, &id).await
}

#[tauri::command]
pub async fn switch_files(
    app: App<'_>,
    id: String,
    paths: Vec<String>,
    on: bool,
) -> Result<Switched> {
    app.store.lock().await.switch(&id, &paths, on)
}

#[tauri::command]
pub async fn project_page(app: App<'_>, project: String) -> Result<ProjectPage> {
    app.api.project_page(&project).await
}

/// What a project needs in this pack, and what those need in turn.
#[tauri::command]
pub async fn dependency_map(
    app: App<'_>,
    id: String,
    project: String,
    kind: Kind,
) -> Result<DependencyMap> {
    let pack = app.store.lock().await.get(&id)?;
    app.api.dependency_map(&pack, &project, kind).await
}

/// The project behind a link to Modrinth's website.
#[tauri::command]
pub async fn find_page(app: App<'_>, name: String) -> Result<Option<Found>> {
    app.api.find_page(&name).await
}

#[tauri::command]
pub async fn version_choices(
    app: App<'_>,
    project: String,
    kind: Kind,
    minecraft: String,
    loader: Loader,
) -> Result<Vec<VersionChoice>> {
    app.api
        .version_choices(&project, kind, &minecraft, loader)
        .await
}

#[tauri::command]
pub async fn check_version(
    app: App<'_>,
    id: String,
    path: String,
    version: String,
    progress: Channel<Step>,
) -> Result<Update> {
    let store = app.store.lock().await.clone();
    let report = reporter(progress.clone());
    let work = store.check_version(&app.api, &id, &path, &version, &report);
    app.downloads.run(&progress, work).await
}

#[tauri::command]
pub async fn apply_version(
    app: App<'_>,
    id: String,
    path: String,
    progress: Channel<Step>,
) -> Result<Applied> {
    let store = app.store.lock().await.claim(&id)?;
    let work = move |store: &Store| store.apply_version(&id, &path);
    app.downloads.change(&progress, store, work).await
}

#[tauri::command]
pub async fn pin_file(app: App<'_>, id: String, path: String, pinned: bool) -> Result<Pack> {
    app.store.lock().await.pin(&id, &path, pinned)
}

#[tauri::command]
pub async fn news(app: App<'_>) -> Result<Vec<NewsItem>> {
    app.api.news().await
}

/// Opens a link from a description in the browser. Those are written by anyone, so
/// nothing but a website is opened.
#[tauri::command]
pub async fn open_link(handle: AppHandle, url: String) -> Result<()> {
    let link = Url::parse(&url).ok();
    let link = link.filter(|u| matches!(u.scheme(), "https" | "http"));
    let link = link.ok_or_else(|| Error::msg("That link doesn't go to a website"))?;
    handle
        .opener()
        .open_url(link, None::<&str>)
        .map_err(|e| Error::msg(format!("Couldn't open your browser: {e}")))
}
