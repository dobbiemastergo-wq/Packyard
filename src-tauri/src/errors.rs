//! What went wrong in Packyard itself, kept for the help file.

use std::{panic, path::Path};

/// Where to write them. Also keeps what makes the app itself stop.
pub fn start(data: &Path) {
    modwright_core::start_own_log(data);
    let usual = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        modwright_core::note_own(&info.to_string());
        usual(info);
    }));
}

/// An error that the window showed, or that broke one of its screens.
#[tauri::command(async)]
pub fn note_error(text: String) {
    modwright_core::note_own(&text);
}
