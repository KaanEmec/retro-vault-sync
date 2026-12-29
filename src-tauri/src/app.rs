//! Commands of the app itself. `src/lib/api.ts` lists every command the window calls, and
//! `src/lib/types.ts` the shape of the answers.

use serde::Serialize;
use std::path::PathBuf;
use tauri::Window;
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: &'static str,
    os: &'static str,
}

#[tauri::command]
pub fn app_info() -> AppInfo {
    AppInfo { version: engine::VERSION, os: std::env::consts::OS }
}

// The pickers are async because a blocking dialog must not hold the main thread.

#[tauri::command]
pub async fn pick_folder(window: Window, title: String) -> Option<PathBuf> {
    path(dialog(&window, title).blocking_pick_folder())
}

#[tauri::command]
pub async fn pick_file(window: Window, title: String, extensions: Vec<String>) -> Option<PathBuf> {
    let mut dialog = dialog(&window, title);
    if !extensions.is_empty() {
        let extensions: Vec<&str> = extensions.iter().map(String::as_str).collect();
        dialog = dialog.add_filter(extensions.join(", "), &extensions);
    }
    path(dialog.blocking_pick_file())
}

#[tauri::command]
pub async fn pick_save_file(window: Window, title: String, name: String) -> Option<PathBuf> {
    path(dialog(&window, title).set_file_name(name).blocking_save_file())
}

fn dialog(window: &Window, title: String) -> FileDialogBuilder<tauri::Wry> {
    window.dialog().file().set_title(title).set_parent(window)
}

fn path(picked: Option<FilePath>) -> Option<PathBuf> {
    picked?.into_path().ok()
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum VaultState {
    None,
}

/// No vault is remembered yet, so the window always starts with the first opening.
#[tauri::command]
pub fn open_last_vault() -> VaultState {
    VaultState::None
}
