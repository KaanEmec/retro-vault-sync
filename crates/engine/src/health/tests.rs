use super::*;
use crate::Error;
use crate::catalog::edits::Edit;
use crate::catalog::files::FileKind;
use crate::catalog::releases::{NewPart, NewRelease, Role};
use crate::catalog::system::{SystemGroup, SystemUse};
use crate::testing::{game, media, part, put, vault, voyage};
use formats::model::{Field, MediaType};
use std::fs::File;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

fn quick(vault: &Vault) -> Checked {
    check(vault, Depth::Quick, &()).unwrap()
}

fn add_game(vault: &Vault, title: &str, bytes: &[u8]) -> (i64, PathBuf) {
    let path = format!("roms/nes/{title}.nes");
    let file = put(vault, FileKind::Rom, &path, bytes);
    let parts = vec![part(&format!("{title}.nes"), file, Role::Entry)];
    let id = vault.catalog.add_release(&NewRelease { parts, ..game("nes", title) }).unwrap();
    (id, vault.resolve(&path).unwrap())
}

fn set_time(path: &Path, seconds_ago: u64) {
    let time = SystemTime::now() - Duration::from_secs(seconds_ago);
    File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
}

#[test]
fn one_missing_system_file_of_40_games_is_one_problem() {
    let (_dir, vault) = vault();
    for i in 0..40 {
        vault.catalog.add_release(&game("psx", &format!("Game {i}"))).unwrap();
    }
    vault.catalog.add_release(&game("nes", "Other")).unwrap();
    let file = put(&vault, FileKind::Bios, "bios/psx/boot.bin", b"invented");
    for emulator in ["one", "two"] {
        let use_ = SystemUse {
            system: "psx".into(),
            emulator: emulator.into(),
            group: SystemGroup::Bios,
            name: "boot.bin".into(),
        };
        vault.catalog.add_system_use(file, &use_).unwrap();
    }
    assert_eq!(quick(&vault), Checked { files: 1, ..Checked::default() });
    assert_eq!(vault.catalog.problems().unwrap(), []);

    fs::remove_file(vault.resolve("bios/psx/boot.bin").unwrap()).unwrap();
    assert_eq!(quick(&vault).missing, 1);
    let problems = vault.catalog.problems().unwrap();
    assert_eq!((problems.len(), problems[0].releases.len()), (1, 40));
    assert_eq!(problems[0].status, Status::Missing);
}

#[test]
fn a_renamed_file_is_moved_and_its_game_keeps_its_edits() {
    let (_dir, vault) = vault();
    let (id, path) = add_game(&vault, "Flight", b"invented bytes");
    add_game(&vault, "Orbit", b"other, longer bytes");
    vault.catalog.edit(&[id], Field::Title, &Edit::Set("My Flight".into())).unwrap();
    let folder = vault.root().join("roms/nes/sorted");
    fs::create_dir(&folder).unwrap();
    fs::rename(&path, folder.join("Renamed.nes")).unwrap();

    let checked = quick(&vault);
    let moved = ("roms/nes/Flight.nes".into(), "roms/nes/sorted/Renamed.nes".into());
    assert_eq!((checked.missing, checked.moved), (0, vec![moved]));
    let release = &vault.catalog.releases(&[id]).unwrap()[0];
    assert_eq!(release.title(), "My Flight");
    let entry = release.entry().unwrap();
    assert_eq!(entry.file.as_ref().unwrap().status, Status::Available);
    assert_eq!(entry.name, "Flight.nes", "exports keep the name the game had");
}

#[test]
fn a_file_renamed_only_in_case_is_still_found() {
    let (_dir, vault) = vault();
    let (_, path) = add_game(&vault, "Flight", b"1234");
    fs::rename(&path, path.with_file_name("FLIGHT.nes")).unwrap();
    assert_eq!(quick(&vault).missing, 0);
    assert_eq!(vault.catalog.problems().unwrap(), []);
}

/// Windows doesn't let go of a folder with an open catalog.
#[cfg(not(windows))]
#[test]
fn without_the_drive_no_file_is_marked_missing() {
    let (dir, vault) = vault();
    voyage(&vault);
    let root = vault.root().to_path_buf();
    fs::rename(&root, dir.path().join("unplugged")).unwrap();
    let result = check(&vault, Depth::Quick, &());
    assert!(matches!(result, Err(Error::VaultMissing(_) | Error::DriveOffline(_))));
    assert_eq!(vault.catalog.files_with_status(Status::Missing).unwrap(), []);
}

#[test]
fn checking_changes_no_file_and_no_modification_time() {
    let (_dir, vault) = vault();
    voyage(&vault);
    let state = || {
        let files = vault.catalog.files_after(0, 100).unwrap();
        files
            .iter()
            .map(|f| {
                let path = vault.resolve(&f.path).unwrap();
                (fs::read(&path).unwrap(), fs::metadata(&path).unwrap().modified().unwrap())
            })
            .collect::<Vec<_>>()
    };
    let before = state();
    check(&vault, Depth::Full, &()).unwrap();
    assert_eq!(state(), before);
}

#[test]
fn changed_bytes_are_found_and_a_new_time_alone_is_fine() {
    let (_dir, vault) = vault();
    let (id, path) = add_game(&vault, "Flight", b"1234");
    set_time(&path, 5000);
    assert_eq!(quick(&vault).changed, 0);

    fs::write(&path, b"12345").unwrap();
    assert_eq!(quick(&vault).changed, 1);
    fs::write(&path, b"4321").unwrap();
    assert_eq!(quick(&vault).changed, 1, "the same size with other bytes");
    assert_eq!(vault.catalog.problems().unwrap()[0].releases[0].release, id);
    fs::write(&path, b"1234").unwrap();
    assert_eq!(quick(&vault).changed, 0);
    assert_eq!(vault.catalog.problems().unwrap(), []);
}

#[test]
fn only_a_full_check_reads_files_whose_size_and_time_are_the_same() {
    let (_dir, vault) = vault();
    let (_, path) = add_game(&vault, "Flight", b"1234");
    let time = fs::metadata(&path).unwrap().modified().unwrap();
    fs::write(&path, b"4321").unwrap();
    File::options().write(true).open(&path).unwrap().set_modified(time).unwrap();
    assert_eq!(quick(&vault).changed, 0);
    assert_eq!(check(&vault, Depth::Full, &()).unwrap().changed, 1);
    assert_eq!(quick(&vault).changed, 1, "a quick check doesn't clear it");
}

#[test]
fn a_missing_video_is_a_problem_but_not_a_broken_game() {
    let (_dir, vault) = vault();
    let (id, _) = add_game(&vault, "Flight", b"1234");
    let video = put(&vault, FileKind::Media, "media/nes/videos/Flight.mp4", b"film");
    vault.catalog.add_media(id, &media(video, MediaType::Video)).unwrap();
    fs::remove_file(vault.resolve("media/nes/videos/Flight.mp4").unwrap()).unwrap();
    quick(&vault);
    let problem = vault.catalog.problems().unwrap().remove(0);
    assert_eq!(problem.file.unwrap().kind, FileKind::Media);
    let page = vault.catalog.list(&Default::default(), Default::default(), false, 0, 1).unwrap();
    assert_eq!(page.rows[0].status, Status::Available);
}

#[test]
fn a_check_can_be_stopped() {
    struct StopAfterFirst(AtomicBool);
    impl Progress for StopAfterFirst {
        fn report(&self, _: &str, _: u64, _: u64, _: &str) {
            self.0.store(true, Ordering::Relaxed);
        }
        fn cancelled(&self) -> bool {
            self.0.load(Ordering::Relaxed)
        }
    }
    let (_dir, vault) = vault();
    add_game(&vault, "Flight", b"1234");
    let result = check(&vault, Depth::Quick, &StopAfterFirst(AtomicBool::new(false)));
    assert!(matches!(result, Err(Error::Cancelled)));
}

#[test]
fn an_ignored_problem_is_marked_and_comes_back_when_its_file_changes_again() {
    let (_dir, vault) = vault();
    let (_, path) = add_game(&vault, "Flight", b"invented bytes");
    fs::write(&path, b"other").unwrap();
    quick(&vault);
    let problem = || vault.catalog.problems().unwrap().remove(0);
    let id = problem().id;
    vault.catalog.ignore(&id, true).unwrap();
    quick(&vault);
    assert!(problem().ignored);
    vault.catalog.ignore(&id, false).unwrap();
    assert!(!problem().ignored);

    vault.catalog.ignore(&id, true).unwrap();
    fs::remove_file(&path).unwrap();
    quick(&vault);
    assert_eq!((problem().id, problem().ignored), (id, false));
}

#[test]
fn a_part_that_was_never_found_can_be_ignored() {
    let (_dir, vault) = vault();
    let disc = NewPart { file: None, ..part("Night.bin", 0, Role::Track) };
    let new = NewRelease { parts: vec![disc], ..game("psx", "Voyage") };
    vault.catalog.add_release(&new).unwrap();
    vault.catalog.ignore(&vault.catalog.problems().unwrap()[0].id, true).unwrap();
    assert!(vault.catalog.problems().unwrap()[0].ignored);
}

#[test]
fn an_accepted_change_is_the_new_content() {
    let (_dir, vault) = vault();
    let (id, path) = add_game(&vault, "Flight", b"invented bytes");
    fs::write(&path, b"translated").unwrap();
    quick(&vault);
    let file = vault.catalog.problems().unwrap().remove(0).file.unwrap();
    accept_change(&vault, file.id, &()).unwrap();
    assert_eq!(vault.catalog.problems().unwrap(), []);
    check(&vault, Depth::Full, &()).unwrap();
    assert_eq!(vault.catalog.problems().unwrap(), []);
    let size = vault.catalog.releases(&[id]).unwrap()[0].parts[0].file.as_ref().unwrap().size;
    assert_eq!(size, 10);
}

#[test]
fn the_last_result_is_remembered_and_a_missing_disc_named() {
    let (_dir, vault) = vault();
    let id = voyage(&vault);
    assert_eq!(last_check(&vault).unwrap(), None);
    std::fs::remove_file(vault.root().join("roms/psx/Voyage/D2/Night.bin")).unwrap();
    quick(&vault);
    let last = last_check(&vault).unwrap().unwrap();
    assert_eq!((last.files, last.missing, last.changed, last.unreadable), (8, 1, 0, 0));
    assert_eq!(vault.catalog.releases(&[id]).unwrap()[0].missing_disc(), Some(2));
    let totals = vault.catalog.totals().unwrap();
    assert_eq!((totals[0].games, totals[0].available, totals[0].favorites), (1, 0, 1));
}
