//! The window around the engine: commands, events and pictures. Decisions belong in `engine`.

// Without this a release on Windows opens a console window as well.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod alternatives;
mod arcade;
mod attention;
mod commands;
mod computer;
mod database;
mod destinations;
mod details;
mod error;
mod export;
mod find;
mod game_lists;
mod import;
mod library;
mod log;
mod names;
mod operations;
mod pictures;
mod report;
mod review;
mod saves;
mod state;
mod system_files;
#[cfg(test)]
mod tests;
mod vault;

use state::{App, Folders};
use std::sync::Arc;
use std::time::Duration;
use tauri::http::{Response, header};
use tauri::{Emitter, Manager, RunEvent};

/// How often the app looks whether the vault's drive is still there.
const WATCH: Duration = Duration::from_secs(3);

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol("vault", |context, request, responder| {
            let app = context.app_handle().state::<Arc<App>>().inner().clone();
            tauri::async_runtime::spawn_blocking(move || {
                let range = request.headers().get(header::RANGE).and_then(|r| r.to_str().ok());
                responder.respond(response(pictures::answer(&app, request.uri().path(), range)));
            });
        })
        .invoke_handler(commands::handler())
        .setup(|app| {
            let paths = app.path();
            let folders = Folders {
                config: paths.app_config_dir()?,
                data: paths.app_data_dir()?,
                logs: paths.app_log_dir()?,
            };
            let window = app.handle().clone();
            let state = Arc::new(App::new(folders, move |event, payload| {
                // It fails only when the window is gone.
                let _ = window.emit(event, payload);
            }));
            app.manage(state.clone());
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(WATCH);
                    vault::watch(&state);
                }
            });
            #[cfg(target_os = "macos")]
            ask_before_quitting(app)?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("the window could not be opened")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                app.state::<Arc<App>>().shut_down();
            }
        });
}

fn response(answer: pictures::Answer) -> Response<Vec<u8>> {
    let mut response = Response::builder()
        .status(answer.status)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CACHE_CONTROL, "private, max-age=300");
    if !answer.content_type.is_empty() {
        response = response.header(header::CONTENT_TYPE, answer.content_type);
    }
    if let Some(range) = answer.range {
        response = response.header(header::CONTENT_RANGE, range);
    }
    response.body(answer.bytes).unwrap_or_default()
}

/// Quit in the Mac's menu ends the app without closing its window first, so nobody would be
/// asked about a copy that runs. This one closes the window.
#[cfg(target_os = "macos")]
fn ask_before_quitting(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    let menu = Menu::default(app.handle())?;
    let quit = MenuItem::with_id(app, "quit", "Quit Retro Vault Sync", true, Some("Cmd+Q"))?;
    if let Some(first) = menu.items()?.first().and_then(|item| item.as_submenu().cloned()) {
        if let Some(last) = first.items()?.len().checked_sub(1) {
            first.remove_at(last)?;
        }
        first.append(&quit)?;
    }
    app.set_menu(menu)?;
    app.on_menu_event(|app, event| {
        if event.id() == "quit" {
            app.webview_windows().values().for_each(|window| {
                let _ = window.close();
            });
        }
    });
    Ok(())
}
