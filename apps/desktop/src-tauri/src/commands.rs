// SPDX-License-Identifier: GPL-3.0-or-later
//! Commands the views call on the shell itself.

use tauri::AppHandle;

use crate::{panel, window, words};

/// The system language. WKWebView's `navigator.language` may not follow it.
#[tauri::command]
pub fn locale() -> Option<String> {
    words::locale()
}

/// Opens the full window, optionally on one conversation, and puts the panel away.
#[tauri::command]
pub fn open_window(app: AppHandle, conversation_id: Option<String>) -> Result<(), String> {
    panel::hide(&app);
    window::open(&app, conversation_id).map_err(|e| e.to_string())
}

/// Hides the panel, as Esc does.
#[tauri::command]
pub fn hide_panel(app: AppHandle) {
    panel::hide(&app);
}

/// Gives the panel the height of its content.
#[tauri::command]
pub fn fit_panel(app: AppHandle, height: f64) {
    panel::fit(&app, height);
}

/// The panel view painted after opening.
#[tauri::command]
pub fn panel_painted(app: AppHandle) {
    panel::painted(&app);
}

/// Development: errors in a view reach the terminal, since the webviews have no console there.
#[tauri::command]
pub fn report(message: String) {
    tracing::warn!(target: "acoro::view", "{message}");
}
