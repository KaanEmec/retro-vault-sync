//! The computer's own dialogs, file manager and programs.

use crate::error::{Result, refused};
use crate::state::App;
use engine::catalog::files::{FileKind, StoredFile};
use engine::new_version;
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::Window;
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: &'static str,
    os: &'static str,
}

pub fn app_info(_: &App) -> Result<AppInfo> {
    Ok(AppInfo { version: engine::VERSION, os: std::env::consts::OS })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewVersion {
    /// `None` while no version is published.
    latest: Option<String>,
    newer: bool,
}

/// Asks GitHub for the newest release. Only a button calls it; nothing is downloaded.
pub fn check_new_version(_: &App) -> Result<NewVersion> {
    let latest = new_version::latest()?;
    let newer =
        latest.as_deref().is_some_and(|latest| new_version::is_newer(latest, engine::VERSION));
    Ok(NewVersion { latest, newer })
}

/// Opens the page of the newest release in the browser.
pub fn show_new_version(_: &App) -> Result<()> {
    tauri_plugin_opener::open_url(new_version::release_page()?, None::<&str>)
        .map_err(|e| refused(e.to_string()))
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

/// Shows a managed file in the file manager.
pub fn show_file(app: &App, file_id: i64) -> Result<()> {
    reveal(&managed(app, file_id)?.1)
}

pub fn show_folder(_: &App, path: PathBuf) -> Result<()> {
    // The Mac would start a folder that is an app.
    if !path.is_dir() || path.join("Contents").exists() {
        return reveal(&path);
    }
    tauri_plugin_opener::open_path(path, None::<&str>).map_err(|e| refused(e.to_string()))
}

/// Opens a video, manual or picture with the computer's own program.
pub fn open_file(app: &App, file_id: i64) -> Result<()> {
    let (file, path) = managed(app, file_id)?;
    if !is_harmless(&file) {
        return Err(refused("Only videos, manuals and pictures can be opened from here."));
    }
    tauri_plugin_opener::open_path(path, None::<&str>).map_err(|e| refused(e.to_string()))
}

fn managed(app: &App, file_id: i64) -> Result<(StoredFile, PathBuf)> {
    app.read(|vault| {
        let file = vault.catalog.files(&[file_id])?.pop();
        let file = file.ok_or_else(|| refused("This file is no longer in the vault."))?;
        let path = vault.resolve(&file.path)?;
        Ok((file, path))
    })
}

pub fn reveal(path: &Path) -> Result<()> {
    tauri_plugin_opener::reveal_item_in_dir(path).map_err(|e| refused(e.to_string()))
}

/// Opening a program or script would run it.
fn is_harmless(file: &StoredFile) -> bool {
    const TYPES: [&str; 14] = [
        "png", "jpg", "jpeg", "webp", "gif", "bmp", "mp4", "m4v", "mkv", "webm", "avi", "mov",
        "pdf", "cbz",
    ];
    let kind = file.path.rsplit_once('.').map(|(_, kind)| kind.to_lowercase());
    file.kind == FileKind::Media && kind.is_some_and(|kind| TYPES.contains(&kind.as_str()))
}
