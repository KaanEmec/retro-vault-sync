//! Exports into several folders that stop half-way, or lose one of the folders.

use crate::separate_folders::{ORBIT, apart, files, folder, vault};
use crate::stopped::End;
use crate::support::*;
use engine::Error;
use engine::catalog::operations::OperationState;
use engine::export::journal::{discard, unfinished};
use engine::export::place::Part;
use engine::export::write::resume;
use engine::progress::Progress;
use engine::vault::Vault;
use fixtures::Snapshot;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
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

/// Two cards with one folder of pictures, and both exports stopped.
#[test]
fn two_stopped_exports_into_one_folder_can_each_be_continued_or_discarded() {
    for (first_goes_on, second_goes_on) in [(true, false), (false, true), (true, true)] {
        let (_dir, vault) = vault();
        let top = tempdir().unwrap();
        let [one, two, shared] = ["one", "two", "shared"].map(|name| folder(top.path(), name));
        let ids = [&one, &two].map(|card| {
            let all = request(&vault, "es-de-linux", card);
            let plan = plan_export(&vault, &apart(all, &[(Part::Pictures, &shared)]));
            let end = End { at: 24, step: AtomicU32::new(0), crash: true };
            let run = std::panic::AssertUnwindSafe(|| write(&vault, plan, &end));
            assert!(std::panic::catch_unwind(run).is_err());
            vault.catalog.operations().unwrap()[0].id
        });
        let place = vault.root().to_path_buf();
        drop(vault);
        let vault = Vault::open(&place).unwrap();
        for (id, goes_on) in ids.into_iter().zip([first_goes_on, second_goes_on]) {
            unfinished(&vault, id).unwrap();
            match goes_on {
                true => drop(resume(&vault, id, &()).unwrap()),
                false => discard(&vault, id).unwrap(),
            }
        }
        let left = [&one, &two, &shared].map(|folder| files(folder).into_keys());
        assert_eq!(left.into_iter().flatten().filter(|path| path.ends_with(".part")).count(), 0);
        assert!(shared.join(ORBIT).is_file());
    }
}

/// Does something at one step, in the middle of an export.
struct Meanwhile<F>(u32, AtomicU32, F);

impl<F: Fn() + Sync> Progress for Meanwhile<F> {
    fn report(&self, _: &str, _: u64, _: u64, _: &str) {
        self.cancelled();
    }

    fn cancelled(&self) -> bool {
        if self.1.fetch_add(1, Ordering::Relaxed) == self.0 {
            self.2();
        }
        false
    }
}

#[test]
fn a_folder_that_goes_or_is_replaced_in_the_middle_harms_nobody() {
    let goes = |at: u32, away: usize, is_replaced: bool| {
        let (_dir, vault) = vault();
        let top = tempdir().unwrap();
        let there = ["card", "pictures", "lists"].map(|name| top.path().join(name));
        there.iter().for_each(|folder| fixtures::drive(folder));
        fixtures::write(&there[1], "gba/covers/Mine.png", b"theirs");
        let folders = [(Part::Pictures, &*there[1]), (Part::Lists, &*there[2])];
        let request = apart(request(&vault, "es-de-linux", &there[0]), &folders);
        let plan = plan_export(&vault, &request);
        let (from, to) = (&there[away], top.path().join("moved"));
        let swap = Meanwhile(at, AtomicU32::new(0), || {
            fs::rename(from, &to).unwrap();
            if is_replaced {
                fs::create_dir(from).unwrap();
            }
        });
        let result = write(&vault, plan, &swap);
        assert!(to.exists(), "step {at} came");
        let what = format!("step {at}, folder {away}, replaced {is_replaced}: {result:?}");
        assert!(is_replaced || !from.exists(), "made again, {what}");
        if from.exists() {
            fs::remove_dir_all(from).unwrap();
        }
        fs::rename(&to, from).unwrap();
        match result {
            Ok(_) => drop(export(&vault, &request)),
            Err(_) => {
                let id = vault.catalog.operations().unwrap()[0].id;
                resume(&vault, id, &()).unwrap_or_else(|error| panic!("{error}, {what}"));
            }
        }
        is_whole(&there);
        assert_eq!(copies(&there), 0, "{what}");
    };
    thread::scope(|scope| {
        for (away, is_replaced) in [(0, false), (1, false), (2, false), (1, true), (2, true)] {
            for at in [0, 12, 24, 36, 48] {
                scope.spawn(move || goes(at, away, is_replaced));
            }
        }
    });
}

#[cfg(target_os = "macos")]
fn hdiutil(arguments: &[&str]) {
    let done = std::process::Command::new("hdiutil").args(arguments).output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
}

/// With real drives: `cargo test -p engine --test journeys -- --ignored drive`. A pulled one
/// leaves its mount point behind as an empty folder.
#[cfg(target_os = "macos")]
#[ignore = "mounts disk images and takes half a minute"]
#[test]
fn a_pulled_drive_and_another_one_at_its_path_get_nothing() {
    for (at, is_another) in [(16, true), (22, false), (30, true), (37, false), (44, true)] {
        let (_dir, vault) = vault();
        let top = tempdir().unwrap();
        let [card, mount] = ["card", "mount"].map(|name| folder(top.path(), name));
        let image = |name: &str| top.path().join(name).to_str().unwrap().to_string();
        for name in ["ONE", "TWO"] {
            let arguments = ["create", "-quiet", "-size", "40m", "-fs", "MS-DOS", "-volname", name];
            hdiutil(&[&arguments[..], &[&image(name)]].concat());
        }
        let attach = |name: &str| {
            let (at, file) = (mount.to_str().unwrap(), image(name) + ".dmg");
            hdiutil(&["attach", "-quiet", "-nobrowse", "-mountpoint", at, &file]);
        };
        let pull = || hdiutil(&["detach", "-force", "-quiet", mount.to_str().unwrap()]);
        attach("ONE");
        fixtures::write(&mount, "gba/covers/Mine.png", b"theirs");
        let request =
            apart(request(&vault, "es-de-linux", &card), &[(Part::Pictures, mount.as_path())]);
        let plan = plan_export(&vault, &request);
        let result = write(&vault, plan, &Meanwhile(at, AtomicU32::new(0), pull));
        assert!(result.is_err(), "step {at}");
        assert_eq!(fs::read_dir(&mount).unwrap().count(), 0, "step {at}");
        let id = vault.catalog.operations().unwrap()[0].id;
        assert!(resume(&vault, id, &()).is_err());
        if is_another {
            attach("TWO");
            let before = Snapshot::take(&mount);
            assert!(resume(&vault, id, &()).is_err());
            assert_eq!(unfinished(&vault, id).unwrap().away, std::slice::from_ref(&mount));
            discard(&vault, id).unwrap();
            assert!(before.diff(&Snapshot::take(&mount)).is_empty());
        } else {
            attach("ONE");
            resume(&vault, id, &()).unwrap();
            assert!(mount.join(ORBIT).is_file());
            assert_eq!(fs::read(mount.join("gba/covers/Mine.png")).unwrap(), b"theirs");
            assert!(plan_export(&vault, &request).is_up_to_date());
            // The system made these two when the test wrote its file.
            let hidden = files(&mount).into_keys().filter(|path| path.contains("/._"));
            assert_eq!(hidden.collect::<Vec<_>>(), ["gba/._covers", "gba/covers/._Mine.png"]);
        }
        pull();
    }
}
