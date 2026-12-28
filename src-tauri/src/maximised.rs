//! The window-state plugin forgets that a window was maximised when it is closed
//! while minimised. This puts that right after the plugin has saved.

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use serde_json::Value;
use tauri::{AppHandle, Manager, Window, WindowEvent};
use tauri_plugin_window_state::AppHandleExt;

/// What the window was like the last time it was seen.
#[derive(Default)]
pub struct Maximised {
    maximised: AtomicBool,
    minimised: AtomicBool,
}

/// Goes with every event of the window.
pub fn follow(window: &Window, event: &WindowEvent) {
    let WindowEvent::Resized(size) = event else {
        return;
    };
    let seen = window.state::<Maximised>();
    // Windows makes a minimised window this small, and no longer calls it maximised.
    let minimised = size.width == 0 || size.height == 0;
    seen.minimised.store(minimised, SeqCst);
    if !minimised {
        seen.maximised
            .store(window.is_maximized().unwrap_or(false), SeqCst);
    }
}

/// For when the app has ended, which is after the plugin saved.
pub fn keep(app: &AppHandle) {
    let seen = app.state::<Maximised>();
    if !(seen.minimised.load(SeqCst) && seen.maximised.load(SeqCst)) {
        return;
    }
    let Ok(folder) = app.path().app_config_dir() else {
        return;
    };
    let file = folder.join(app.filename());
    // Without it, the window only opens at its usual size.
    if let Some(saved) = std::fs::read(&file).ok().and_then(|text| maximise(&text)) {
        let _ = std::fs::write(file, saved);
    }
}

/// The saved windows, with the main one maximised.
fn maximise(saved: &[u8]) -> Option<Vec<u8>> {
    let mut windows: Value = serde_json::from_slice(saved).ok()?;
    *windows.get_mut("main")?.get_mut("maximized")? = true.into();
    serde_json::to_vec_pretty(&windows).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_the_main_window_and_nothing_else() {
        let saved = br#"{"main":{"maximized":false,"width":800}}"#;
        let after: Value = serde_json::from_slice(&maximise(saved).unwrap()).unwrap();
        assert_eq!(after["main"]["maximized"], true);
        assert_eq!(after["main"]["width"], 800);
        assert_eq!(maximise(b"{}"), None);
        assert_eq!(maximise(b"broken"), None);
    }
}
