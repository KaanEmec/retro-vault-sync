//! Continuing after a stop, and games that the catalog doesn't take.

use super::import_copy::{go_on, last_operation, on_disk};
use super::*;
use crate::Error;
use crate::catalog::FILE_NAME;
use crate::catalog::operations::OperationState;
use crate::testing::vault;
use fixtures::{rom, tree, write};
use rusqlite::Connection;
use std::fs;
use tempfile::tempdir;

/// Imports three games and stops after the first ones.
fn stopped(dir: &Path, vault: &Vault) {
    tree(dir, &[("gb/b.gb", &rom::gb(1)), ("gb/c.gb", &rom::gb(2)), ("gb/d.gb", &rom::gb(3))]);
    for at in 1.. {
        let result = start(vault, &read(dir), &Choices::default(), &StopAt::new(at, false));
        assert!(matches!(result, Err(Error::Cancelled)));
        if titles(vault).len() == 2 {
            return;
        }
        if let Some(operation) = vault.catalog.operations().unwrap().first() {
            discard(vault, operation.id).unwrap();
        }
    }
}

#[test]
fn a_game_that_was_added_before_continuing_comes_in_too() {
    let dir = tempdir().unwrap();
    let (_vault_dir, vault) = vault();
    stopped(dir.path(), &vault);
    // It sorts before the games that are done.
    write(dir.path(), "gb/Added.gb", &rom::gb(4));
    write(dir.path(), "gb/z.gb", &rom::gb(5));
    let report = go_on(&vault);
    assert_eq!(titles(&vault), ["Added", "b", "c", "d", "z"]);
    assert_eq!(report.games_added + report.games_existing, 5);
    assert_eq!(last_operation(&vault).1, OperationState::Done);
}

#[test]
fn another_card_at_the_same_path_does_not_continue_an_import() {
    let dir = tempdir().unwrap();
    let (_vault_dir, vault) = vault();
    stopped(dir.path(), &vault);
    let db = Connection::open(vault.root().join(FILE_NAME)).unwrap();
    let other = "UPDATE operations SET plan = json_set(plan, '$.drive.volume', 'other card')";
    db.execute(other, []).unwrap();
    let (id, _) = last_operation(&vault);
    let result = run(&vault, &read(dir.path()), &Choices::default(), &Reference::none(), id, &());
    assert!(matches!(result, Err(Error::Refused(_))), "{result:?}");
    assert_eq!(titles(&vault).len(), 2);
    assert_eq!(last_operation(&vault), (id, OperationState::Interrupted));
}

#[test]
fn a_sheet_or_playlist_that_names_an_absent_file_twice_still_comes_in() {
    let dir = tempdir().unwrap();
    let track = |number: u32| {
        format!("FILE \"gone.bin\" BINARY\n  TRACK 0{number} AUDIO\n    INDEX 01 00:00:00\n")
    };
    tree(
        dir.path(),
        &[
            ("gb/Orbit.gb", &rom::gb(1)),
            ("psx/Tide.cue", [track(1), track(2)].concat().as_bytes()),
            ("psx/Voyage.m3u", b"Voyage.chd\nVoyage.chd\n"),
        ],
    );
    let (_vault_dir, vault) = vault();
    let report = import(&vault, &read(dir.path()));
    assert_eq!((report.games_added, report.failed.len()), (3, 0));
    for game in releases(&vault).iter().filter(|game| game.system == "psx") {
        let missing: Vec<_> = game.parts.iter().filter(|part| part.file.is_none()).collect();
        assert_eq!(missing.len(), 1, "{}", game.title());
    }
}

#[test]
fn a_game_that_the_catalog_refuses_does_not_stop_the_others() {
    let dir = tempdir().unwrap();
    tree(
        dir.path(),
        &[
            ("gb/Hopper.gb", &rom::gb(1)),
            ("gb/Orbit.gb", &rom::gb(2)),
            ("gb/Tide.gb", &rom::gb(3)),
            ("gb/covers/Orbit.png", &fixtures::cover()),
        ],
    );
    let (_vault_dir, vault) = vault();
    let db = Connection::open(vault.root().join(FILE_NAME)).unwrap();
    db.execute_batch(
        "CREATE TRIGGER bad BEFORE INSERT ON media BEGIN SELECT RAISE(ABORT, 'invented'); END",
    )
    .unwrap();
    let report = import(&vault, &read(dir.path()));
    assert_eq!(report.games_added, 2);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].name, "Orbit");
    assert!(report.failed[0].detail.contains("invented"));
    assert_eq!(report.files_written, 2);
    assert_eq!(titles(&vault), ["Hopper", "Tide"]);
    assert_eq!(on_disk(&vault), ["roms/gb/Hopper.gb", "roms/gb/Tide.gb"]);
    assert_eq!(vault.catalog.file_count().unwrap(), 2);
    assert_eq!(last_operation(&vault).1, OperationState::Partial);
    assert_eq!(fs::read_dir(vault.root().join("cache")).unwrap().count(), 0);

    db.execute_batch("DROP TRIGGER bad").unwrap();
    let report = import(&vault, &read(dir.path()));
    assert_eq!((report.games_added, report.games_existing), (1, 2));
    assert_eq!(titles(&vault), ["Hopper", "Orbit", "Tide"]);
}

#[test]
fn the_companions_that_macos_keeps_on_a_card_are_no_leftovers() {
    let (dir, (_vault_dir, vault)) = (tempdir().unwrap(), vault());
    write(dir.path(), "gb/Orbit.gb", &rom::gb(1));
    let source = read(dir.path());
    // Stops while the copy lies in the temporary folder.
    let id = begin(&vault, &source, &Choices::default()).unwrap();
    let part = format!("cache/import-{id}/1.part");
    write(vault.root(), &part, &rom::gb(1));
    write(vault.root(), &part.replace("1.part", "._1.part"), b"from macOS");
    vault.catalog.interrupt_operations().unwrap();
    assert_eq!(discard_preview(&vault, id).unwrap().files, 1);
    discard(&vault, id).unwrap();
    assert!(!vault.root().join(part).parent().unwrap().exists());
}
