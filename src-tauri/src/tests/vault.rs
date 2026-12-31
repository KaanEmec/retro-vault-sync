use super::*;
use crate::error::ApiError;
use crate::export::plan_export;
use crate::log;
use crate::report::{report, save_report};
use crate::vault::{
    VaultState, create_vault, export_json, locate_moved_vault, open_last_vault, open_vault,
    rebuild_search, recent_vaults, restore_backup, vault_storage, watch,
};
use std::fs;

#[test]
fn the_last_vault_opens_at_the_next_start() {
    let desk = Desk::new();
    assert_eq!(open_last_vault(&desk.app).unwrap(), VaultState::None);
    assert!(recent_vaults(&desk.app).unwrap().is_empty());
    create_vault(&desk.app, desk.path("first")).unwrap();
    assert!(desk.path("first/library.sqlite").is_file(), "the chosen folder is the vault");
    create_vault(&desk.app, desk.path("second")).unwrap();
    desk.app.close_vault();
    let VaultState::Open { vault } = open_last_vault(&desk.app).unwrap() else { panic!() };
    assert_eq!(vault.name, "second");
    let names: Vec<_> = recent_vaults(&desk.app).unwrap().into_iter().map(|v| v.name).collect();
    assert_eq!(names, ["second", "first"]);
}

#[test]
fn a_vault_that_cannot_be_remembered_leaves_the_open_one() {
    let desk = Desk::with_games();
    fs::remove_dir_all(desk.path("app/config")).unwrap();
    fs::write(desk.path("app/config"), "a file is in the way").unwrap();
    assert_eq!(create_vault(&desk.app, desk.path("other")).unwrap_err().kind, "io");
    assert_eq!(desk.app.vault().unwrap().root(), desk.path("vault"));
}

#[test]
fn a_folder_without_a_vault_leaves_the_open_one_alone() {
    let desk = Desk::with_games();
    let error = open_vault(&desk.app, desk.path("source")).unwrap_err();
    assert_eq!(error.kind, "vault_missing");
    assert!(desk.app.vault().is_ok());
}

#[test]
fn a_moved_vault_is_located_and_another_one_is_refused() {
    let desk = Desk::new();
    create_vault(&desk.app, desk.path("other")).unwrap();
    create_vault(&desk.app, desk.path("vault")).unwrap();
    desk.app.close_vault();
    fs::rename(desk.path("vault"), desk.path("moved")).unwrap();
    let state = open_last_vault(&desk.app).unwrap();
    assert!(matches!(state, VaultState::FolderMoved { .. }), "{state:?}");
    assert_eq!(locate_moved_vault(&desk.app, desk.path("other")).unwrap_err().kind, "refused");
    let state = locate_moved_vault(&desk.app, desk.path("moved")).unwrap();
    assert!(matches!(state, VaultState::Open { .. }), "{state:?}");
}

/// [`Desk::with_games`] with the vault on a drive that can be pulled while it is open.
fn with_games_on_a_drive() -> Desk {
    let desk = Desk::new();
    library(&desk.path("source"));
    fixtures::drive(&desk.path("vault"));
    desk.import("source", Some("vault"));
    desk
}

#[test]
fn a_vault_that_goes_away_is_noticed() {
    let desk = with_games_on_a_drive();
    fs::rename(desk.path("vault"), desk.path("gone")).unwrap();
    watch(&desk.app);
    assert_eq!(desk.events("vault-changed").pop().unwrap()["state"], "folder_moved");
    assert!(desk.app.vault().is_err());
}

/// The start screen shows one recovery screen for it, and the vault waits for its drive.
#[cfg(not(windows))]
#[test]
fn a_vault_on_a_drive_that_is_not_connected_is_one_problem_and_no_error() {
    let desk = Desk::with_games();
    let path = std::path::PathBuf::from("/Volumes/NOT CONNECTED 4711/Games/Vault");
    let state = open_vault(&desk.app, path.clone()).unwrap();
    let volume = "NOT CONNECTED 4711".to_string();
    assert_eq!(state, VaultState::DriveOffline { name: "Vault".into(), path, volume });
    assert!(desk.app.vault().is_err());
    let before = desk.events("vault-changed");
    watch(&desk.app);
    assert_eq!(desk.events("vault-changed"), before, "nothing changes while it is away");
}

#[test]
fn the_daily_backup_is_taken_and_can_be_restored() {
    let desk = Desk::with_games();
    watch(&desk.app);
    let backup = vault_storage(&desk.app).unwrap().backups.remove(0);
    assert_eq!(backup.games, 3);
    let games = crate::library::game_ids(&desk.app, every_game()).unwrap();
    crate::library::set_favorite(&desk.app, games, true).unwrap();
    let state = restore_backup(&desk.app, desk.path("vault"), backup.id).unwrap();
    assert!(matches!(state, VaultState::Open { .. }), "{state:?}");
    assert_eq!(crate::library::library_summary(&desk.app).unwrap().favorites, 1);
    // The catalog from before is offered too, and undoes the restore.
    let undo = vault_storage(&desk.app).unwrap().backups.remove(0);
    assert!(undo.before_restore);
    restore_backup(&desk.app, desk.path("vault"), undo.id).unwrap();
    assert_eq!(crate::library::library_summary(&desk.app).unwrap().favorites, 3);
    assert!(restore_backup(&desk.app, desk.path("vault"), "none".into()).is_err());
}

#[test]
fn a_damaged_catalog_names_its_backups() {
    let desk = Desk::with_games();
    watch(&desk.app);
    desk.app.shut_down();
    fs::write(desk.path("vault/library.sqlite"), "nothing useful").unwrap();
    let state = open_vault(&desk.app, desk.path("vault")).unwrap();
    let VaultState::CatalogDamaged { backups, .. } = state else { panic!("{state:?}") };
    assert_eq!(backups.len(), 1);
    assert_eq!(backups[0].later, None);
}

#[test]
fn the_search_is_rebuilt_and_the_library_written_as_json() {
    let desk = Desk::with_games();
    rebuild_search(&desk.app).unwrap();
    export_json(&desk.app, desk.path("library.json")).unwrap();
    let text = fs::read(desk.path("library.json")).unwrap();
    assert!(serde_json::from_slice::<Value>(&text).is_ok());
}

#[test]
fn the_log_keeps_the_reason_and_no_login_or_home_folder() {
    let desk = Desk::new();
    let error = ApiError::new("io", "smb://mia:hush@nas/x: gone\npassword = hush");
    log::failure(&desk.app, "scan_source", &error);
    let home = std::env::home_dir().unwrap();
    let error = ApiError::new("io", format!("{}: gone", home.join("Games").display()));
    log::failure(&desk.app, "plan_export", &error);
    let text = fs::read_to_string(desk.path("app/logs/retro-vault-sync.log")).unwrap();
    assert!(text.contains("scan_source failed: io: smb://nas/x: gone"), "{text}");
    assert!(!text.contains("hush") && !text.contains(&*home.to_string_lossy()), "{text}");
}

/// Every way a settings file of a launcher comes by: read, broken, and on the card.
#[test]
fn a_password_in_settings_reaches_no_log_no_message_and_no_file_of_the_app() {
    const PASSWORD: &str = "invented-word-7291";
    let desk = Desk::new();
    let app = &desk.app;
    let list = format!(
        "<string name=\"ScraperPassword\" value=\"{PASSWORD}\" />\n\
         <bool name=\"ShowHiddenGames\" value=\"true\" />\n"
    );
    let broken = format!("<string name=\"ScraperPassword\" value=\"{PASSWORD}\" <<& />\n");
    let retroarch = format!("cheevos_password = \"{PASSWORD}\"\nplaylist_directory = \"\n");
    let settings = |text: &str, folder: &str| {
        library(&desk.path(folder));
        let place = desk.path(folder);
        fixtures::write(&place, "ES-DE/settings/es_settings.xml", text.as_bytes());
        fixtures::write(&place, "ES-DE/custom_systems/es_systems.xml", broken.as_bytes());
        fixtures::write(&place, "retroarch.cfg", retroarch.as_bytes());
        fixtures::write(&place, "config/Snes9x/Orbit.cfg", retroarch.as_bytes());
    };
    settings(&list, "source");
    settings(&broken, "broken source");
    fixtures::write(&desk.path("retroarch"), "retroarch.cfg", retroarch.as_bytes());
    fixtures::write(&desk.path("retroarch"), "playlists/Orbit.lpl", broken.as_bytes());

    let mut told = String::new();
    desk.import("source", Some("vault"));
    for source in ["source", "broken source", "retroarch"] {
        // Commands write their failures to the log.
        match scan_source(app, request(&desk.path(source))) {
            Ok(plan) => told += &serde_json::to_string(&plan).unwrap(),
            Err(error) => {
                log::failure(app, "scan_source", &error);
                told += &error.message;
            }
        }
    }
    // The cards hold the same settings as the libraries.
    let retroarch = ("retroarch-linux", "retroarch");
    for (target, card) in [("es-de-linux", "broken source"), ("batocera", "source"), retroarch] {
        match plan_export(app, copying::everything(&desk, target, card)) {
            Ok(plan) => told += &serde_json::to_string(&plan).unwrap(),
            Err(error) => {
                log::failure(app, "plan_export", &error);
                told += &error.message;
            }
        }
    }
    for operation in operations(app).unwrap() {
        told += &serde_json::to_string(&report(app, operation.id).unwrap()).unwrap();
        save_report(app, operation.id, desk.path("app/report.txt"), false).unwrap();
        told += &fs::read_to_string(desk.path("app/report.txt")).unwrap();
    }
    export_json(app, desk.path("app/library.json")).unwrap();
    let log = fs::read_to_string(desk.path("app/logs/retro-vault-sync.log")).unwrap();
    assert!(log.contains("scan_source failed") && log.contains("plan_export failed"), "{log}");
    assert!(told.contains("Orbit") && !told.contains(PASSWORD), "{told}");
    for folder in ["app", "vault"] {
        assert_no_file_has(PASSWORD, &desk.path(folder));
    }
}

fn assert_no_file_has(word: &str, folder: &Path) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            assert_no_file_has(word, &path);
        } else if !fixtures::is_locked(&path) {
            let bytes = fs::read(&path).unwrap();
            assert!(!bytes.windows(word.len()).any(|part| part == word.as_bytes()), "{path:?}");
        }
    }
}

#[test]
fn a_vault_that_was_swapped_between_two_looks_is_opened_anew() {
    let desk = with_games_on_a_drive();
    drop(engine::vault::Vault::create(&desk.path("other")).unwrap());
    fs::rename(desk.path("vault"), desk.path("away")).unwrap();
    fs::rename(desk.path("other"), desk.path("vault")).unwrap();
    assert!(desk.app.vault().is_err(), "nobody works with the wrong vault");
    watch(&desk.app);
    watch(&desk.app);
    assert_eq!(desk.events("vault-changed").pop().unwrap()["state"], "open");
    assert_eq!(crate::library::library_summary(&desk.app).unwrap().games, 0);
}
