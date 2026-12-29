// Without this a release on Windows opens a console window as well.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            app::app_info,
            app::pick_folder,
            app::pick_file,
            app::pick_save_file,
            app::open_last_vault,
        ])
        .run(tauri::generate_context!())
        .expect("the window could not be opened");
}
