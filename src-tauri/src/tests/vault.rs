use super::*;
use crate::log;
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

#[test]
fn a_vault_that_goes_away_is_noticed() {
    let desk = Desk::with_games();
    fs::rename(desk.path("vault"), desk.path("gone")).unwrap();
    watch(&desk.app);
    assert_eq!(desk.events("vault-changed").pop().unwrap()["state"], "folder_moved");
    assert!(desk.app.vault().is_err());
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
    assert_eq!(backups[0].later_changes, None);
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
fn the_log_keeps_the_reason_and_no_login() {
    let desk = Desk::new();
    let error = crate::error::ApiError::new("io", "smb://mia:hush@nas/x: gone\npassword = hush");
    log::failure(&desk.app, "scan_source", &error);
    let text = fs::read_to_string(desk.path("app/logs/retro-vault-sync.log")).unwrap();
    assert!(text.contains("scan_source failed: io: smb://nas/x: gone"), "{text}");
    assert!(!text.contains("hush"));
}
