//! Exports into several folders that stop half-way, or lose one of the folders.

use crate::separate_folders::{apart, files, folder, vault};
use crate::stopped::End;
use crate::support::*;
use engine::Error;
use engine::catalog::operations::OperationState;
use engine::export::journal::{discard, unfinished};
use engine::export::place::Part;
use engine::export::write::resume;
use engine::vault::Vault;
use fixtures::Snapshot;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicU32;
use std::thread;
use tempfile::{TempDir, tempdir};

/// Stops an export with three folders at one step, and hands out the vault of the next start.
fn stopped(at: u32, crash: bool) -> (TempDir, Vault, i64, TempDir, [PathBuf; 3], bool) {
    let (dir, vault) = vault();
    let top = tempdir().unwrap();
    let there = ["card", "pictures", "lists"].map(|name| folder(top.path(), name));
    fixtures::write(&there[1], "gba/covers/Mine.png", b"theirs");
    let folders = [(Part::Pictures, &*there[1]), (Part::Lists, &*there[2])];
    let request = apart(request(&vault, "es-de-linux", &there[0]), &folders);
    let plan = plan_export(&vault, &request);
    let end = End { at, step: AtomicU32::new(0), crash };
    let write = std::panic::AssertUnwindSafe(|| write(&vault, plan, &end));
    let finished = matches!(std::panic::catch_unwind(write), Ok(Ok(_)));
    let id = vault.catalog.operations().unwrap()[0].id;
    let place = vault.root().to_path_buf();
    drop(vault);
    (dir, Vault::open(&place).unwrap(), id, top, there, finished)
}

fn is_whole([card, pictures, lists]: &[PathBuf; 3]) {
    assert!(card.join("ROMs/psx/Harbour.chd").is_file());
    assert!(pictures.join("psx/screenshots/Harbour.png").is_file());
    let list = fs::read_to_string(lists.join("gba/gamelist.xml")).unwrap();
    assert!(list.contains("<name>Orbit: One</name>"));
    assert_eq!(fs::read(pictures.join("gba/covers/Mine.png")).unwrap(), b"theirs");
}

fn copies(there: &[PathBuf; 3]) -> usize {
    let all = there.iter().flat_map(|folder| files(folder).into_keys());
    all.filter(|path| path.ends_with(".part")).count()
}

#[test]
fn a_stop_at_any_step_can_be_continued_or_discarded_in_all_folders() {
    let is_finished = |at: u32, crash| {
        let (_dir, vault, id, _top, there, finished) = stopped(at, crash);
        if finished {
            return true;
        }
        if at.is_multiple_of(2) {
            resume(&vault, id, &()).unwrap();
            is_whole(&there);
        } else {
            assert_eq!(unfinished(&vault, id).unwrap().copies.len(), copies(&there));
            discard(&vault, id).unwrap();
        }
        assert_eq!(copies(&there), 0, "step {at}");
        assert_eq!(fs::read(there[1].join("gba/covers/Mine.png")).unwrap(), b"theirs");
        false
    };
    // Each one has a vault of its own, and together they take less time.
    thread::scope(|scope| {
        for crash in [true, false] {
            let ends = (0..100).step_by(9).map(|at| scope.spawn(move || is_finished(at, crash)));
            let ends: Vec<_> = ends.collect();
            let ends: Vec<bool> = ends.into_iter().map(|end| end.join().unwrap()).collect();
            assert_eq!((ends.first(), ends.last()), (Some(&false), Some(&true)), "all steps");
        }
    });
}

#[test]
fn a_folder_that_is_away_stops_the_export_before_the_others_change() {
    for away in 0..3 {
        let (_dir, vault, id, top, there, _) = stopped(12, true);
        let hidden = top.path().join("in a drawer");
        fs::rename(&there[away], &hidden).unwrap();
        let before = Snapshot::take(top.path());
        let error = resume(&vault, id, &()).unwrap_err();
        assert!(matches!(&error, Error::DestinationOffline(gone) if *gone == there[away]));
        assert!(before.diff(&Snapshot::take(top.path())).is_empty());
        assert_eq!(unfinished(&vault, id).unwrap().away, [there[away].clone()]);

        fs::rename(&hidden, &there[away]).unwrap();
        resume(&vault, id, &()).unwrap();
        is_whole(&there);
    }
}

#[test]
fn an_export_can_be_given_up_while_one_of_its_folders_is_away() {
    // The first files are games, so the copy is on the card.
    let (_dir, vault, id, top, there, _) = stopped(3, true);
    assert_eq!(copies(&there), 1);
    let hidden = top.path().join("in a drawer");
    fs::rename(&there[1], &hidden).unwrap();
    let left = unfinished(&vault, id).unwrap();
    assert_eq!((left.copies.len(), &left.away[..]), (1, &there[1..2]));
    let theirs = Snapshot::take(&hidden);
    discard(&vault, id).unwrap();
    assert_eq!(files(&there[0]).keys().filter(|path| path.ends_with(".part")).count(), 0);
    assert!(theirs.diff(&Snapshot::take(&hidden)).is_empty());
    assert_eq!(vault.catalog.operation(id).unwrap().0.state, OperationState::Discarded);
}

#[test]
fn a_folder_that_goes_away_after_the_preview_stops_the_export() {
    let (_dir, vault) = vault();
    let top = tempdir().unwrap();
    let [card, lists] = ["card", "lists"].map(|name| folder(top.path(), name));
    let request = apart(request(&vault, "es-de-linux", &card), &[(Part::Lists, &lists)]);
    let plan = plan_export(&vault, &request);
    fs::remove_dir(&lists).unwrap();
    assert!(matches!(write(&vault, plan, &()), Err(Error::DestinationOffline(_))));
    assert_eq!(fs::read_dir(&card).unwrap().count(), 0);
    assert!(!lists.exists());
}

/// What it stores has nothing of the other folders, so one that an older version stored is read.
#[test]
fn an_interrupted_export_into_one_folder_goes_on_as_in_an_older_version() {
    let (_dir, vault) = vault();
    let top = tempdir().unwrap();
    let card = folder(top.path(), "card");
    let plan = plan_export(&vault, &request(&vault, "es-de-linux", &card));
    let end = End { at: 12, step: AtomicU32::new(0), crash: false };
    write(&vault, plan, &end).unwrap_err();
    let id = vault.catalog.operations().unwrap()[0].id;
    let stored = vault.catalog.operation(id).unwrap().1;
    assert!(stored.get("apart").is_none() && stored["request"].get("folders").is_none());
    resume(&vault, id, &()).unwrap();
    assert!(card.join("ES-DE/gamelists/gba/gamelist.xml").is_file());
}
