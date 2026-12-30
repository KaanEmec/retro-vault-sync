//! Adding a library again: lost files come back, and nothing else is taken for known.

use super::import_copy::on_disk;
use super::*;
use crate::catalog::files::{Status, StoredFile};
use crate::health::{self, Depth};
use crate::testing::vault;
use fixtures::{bytes, disc, png, rom, tree, write, zip};
use std::collections::BTreeSet;
use std::fs::{self, File};
use tempfile::tempdir;

fn only_file(vault: &Vault) -> StoredFile {
    let games = releases(vault);
    assert_eq!(games.len(), 1, "{:?}", titles(vault));
    games[0].parts[0].file.clone().unwrap()
}

fn set_time(path: &Path, from: &fs::Metadata) {
    let file = File::options().write(true).open(path).unwrap();
    file.set_modified(from.modified().unwrap()).unwrap();
}

/// Imports one game, damages its copy in the vault, imports again and expects it repaired.
fn check_repair(damage: impl Fn(&Vault, &StoredFile, &Path)) {
    let dir = tempdir().unwrap();
    // Larger than what the samples cover.
    let content = bytes(1, 200_000);
    write(dir.path(), "nes/Orbit.nes", &content);
    let (vault_dir, vault) = vault();
    import(&vault, &read(dir.path()));
    let before = only_file(&vault);
    damage(&vault, &before, &dir.path().join("nes/Orbit.nes"));
    let changed = fs::read(place(&vault, &before)).ok();

    let source = read(dir.path());
    let plan = planned(&source, &Choices::default(), Some(&vault));
    assert_eq!(plan.restored, [dir.path().join("nes/Orbit.nes")]);
    assert_eq!((plan.new_games, plan.existing_games), (0, 1));
    assert!(plan.blockers.is_empty() && plan.needed_bytes >= 200_000, "{:?}", plan.blockers);

    let report = import(&vault, &source);
    assert_eq!((report.games_added, report.games_existing), (0, 1));
    assert_eq!((report.files_written, report.files_identical), (1, 0));
    let restored: Vec<_> =
        report.restored.iter().map(|item| (item.name.as_str(), item.detail.as_str())).collect();
    assert_eq!(restored, [("Orbit", "roms/nes/Orbit.nes")]);
    let after = only_file(&vault);
    assert_eq!((after.id, after.path, after.status), (before.id, before.path, Status::Available));
    assert_eq!(fs::read(vault.root().join("roms/nes/Orbit.nes")).unwrap(), content);
    assert_eq!(on_disk(&vault), ["roms/nes/Orbit.nes"]);
    // Somebody may have changed it on purpose.
    assert_eq!(fs::read(vault_dir.path().join("bin/Orbit.nes")).ok(), changed);
}

fn place(vault: &Vault, file: &StoredFile) -> std::path::PathBuf {
    vault.resolve(&file.path).unwrap()
}

#[test]
fn a_lost_file_comes_back_to_the_same_game() {
    check_repair(|vault, file, _| fs::remove_file(place(vault, file)).unwrap());
}

#[test]
fn a_lost_file_comes_back_when_the_source_has_another_time() {
    check_repair(|vault, file, source| {
        fs::remove_file(place(vault, file)).unwrap();
        let day = std::time::Duration::from_secs(86_400);
        let time = fs::metadata(source).unwrap().modified().unwrap() - day;
        File::options().write(true).open(source).unwrap().set_modified(time).unwrap();
    });
}

#[test]
fn a_file_that_a_check_found_missing_comes_back() {
    check_repair(|vault, file, _| {
        fs::remove_file(place(vault, file)).unwrap();
        health::check(vault, Depth::Quick, &()).unwrap();
    });
}

#[test]
fn a_file_that_was_cut_short_comes_back() {
    check_repair(|vault, file, _| fs::write(place(vault, file), "half").unwrap());
}

/// Nobody checked the vault yet, and size and time look right.
#[test]
fn a_file_that_was_damaged_in_silence_comes_back() {
    check_repair(|vault, file, source| {
        let place = place(vault, file);
        fs::write(&place, bytes(9, 200_000)).unwrap();
        set_time(&place, &fs::metadata(source).unwrap());
    });
}

#[test]
fn a_changed_file_stays_when_there_is_no_bin() {
    let dir = tempdir().unwrap();
    tree(dir.path(), &[("nes/Orbit.nes", &rom::nes(1)), ("nes/Tide.nes", &rom::nes(2))]);
    let (_vault_dir, mut vault) = vault();
    import(&vault, &read(dir.path()));
    let place = vault.root().join("roms/nes/Orbit.nes");
    fs::write(&place, b"a translation").unwrap();
    fs::remove_file(vault.root().join("roms/nes/Tide.nes")).unwrap();
    vault.bin = |_| Err(std::io::Error::other("no bin"));

    let report = import(&vault, &read(dir.path()));
    assert_eq!(fs::read(&place).unwrap(), b"a translation");
    let [failed] = &report.failed[..] else { panic!("{:?}", report.failed) };
    assert_eq!(failed.name, "Orbit");
    assert!(failed.detail.contains("was changed and stays"), "{}", failed.detail);
    assert_eq!(report.restored.len(), 1, "the missing one needs no bin");
    assert_eq!(on_disk(&vault), ["roms/nes/Orbit.nes", "roms/nes/Tide.nes"]);
}

#[test]
fn a_lost_cover_and_a_lost_system_file_come_back() {
    let dir = tempdir().unwrap();
    tree(
        dir.path(),
        &[
            ("system/batocera.conf", b"system.language=en_US\n"),
            ("roms/snes/Orbit.sfc", &rom::snes(1, false)),
            ("roms/snes/images/Orbit-image.png", &png(8, 8, [1, 2, 3])),
            ("bios/scph5501.bin", &bytes(3, 524_288)),
        ],
    );
    let (_vault_dir, vault) = vault();
    import(&vault, &read(dir.path()));
    let files = vault.catalog.files_after(0, 100).unwrap();
    assert_eq!(files.len(), 3);
    for file in files.iter().filter(|file| file.kind.as_str() != "rom") {
        fs::remove_file(place(&vault, file)).unwrap();
    }
    let source = read(dir.path());
    let plan = planned(&source, &Choices::default(), Some(&vault));
    assert_eq!((plan.restored.len(), plan.blockers.len()), (2, 0));
    let report = import(&vault, &source);
    let restored: BTreeSet<_> = report.restored.iter().map(|item| item.detail.clone()).collect();
    let lost = files.iter().filter(|file| file.kind.as_str() != "rom");
    assert_eq!(restored, lost.map(|file| file.path.clone()).collect());
    assert_eq!(vault.catalog.file_count().unwrap(), 3);
    assert!(files.iter().all(|file| place(&vault, file).is_file()));
    assert_eq!((report.questions, report.games_existing), (0, 1));
}

/// A card that was filled anew: another game with the name, size and time of the old one.
#[test]
fn another_file_with_the_same_name_size_and_time_is_another_game() {
    let dir = tempdir().unwrap();
    write(dir.path(), "nes/Orbit.nes", &rom::nes(1));
    let (_vault_dir, vault) = vault();
    import(&vault, &read(dir.path()));
    let path = dir.path().join("nes/Orbit.nes");
    let about = fs::metadata(&path).unwrap();
    assert_eq!(rom::nes(2).len(), rom::nes(1).len());
    fs::write(&path, rom::nes(2)).unwrap();
    set_time(&path, &about);

    let report = import(&vault, &read(dir.path()));
    assert_eq!((report.games_added, report.files_written), (1, 1));
    assert!(report.restored.is_empty());
    let stored: Vec<_> = releases(&vault)
        .iter()
        .map(|game| fs::read(place(&vault, game.parts[0].file.as_ref().unwrap())).unwrap())
        .collect();
    assert_eq!(stored, [rom::nes(1), rom::nes(2)]);
}

#[test]
fn equal_files_of_one_game_are_kept_once_and_ask_nothing() {
    let dir = tempdir().unwrap();
    let track = |number: u32, kind: &str| {
        format!("FILE \"t{number}.bin\" BINARY\n  TRACK 0{number} {kind}\n    INDEX 01 00:00:00\n")
    };
    let sheet = [track(1, "MODE2/2352"), track(2, "AUDIO"), track(3, "AUDIO")].concat();
    let (silence, picture) = (vec![0; 2352 * 40], png(8, 8, [1, 2, 3]));
    tree(
        dir.path(),
        &[
            ("psx/Voyage/Voyage.cue", sheet.as_bytes()),
            ("psx/Voyage/t1.bin", &disc::ps1(1, "ABCD-12345")),
            ("psx/Voyage/t2.bin", &silence),
            ("psx/Voyage/t3.bin", &silence),
            ("nes/Orbit.nes", &rom::nes(1)),
            ("nes/covers/Orbit.png", &picture),
            ("nes/screenshots/Orbit.png", &picture),
        ],
    );
    let (_vault_dir, vault) = vault();
    let first = import(&vault, &read(dir.path()));
    assert_eq!((first.files_written, first.files_identical), (5, 2));
    assert!(first.renamed.is_empty(), "{:?}", first.renamed);
    assert_eq!(on_disk(&vault).len(), 5);
    let games = releases(&vault);
    let voyage = games.iter().find(|game| game.system == "psx").unwrap();
    let names: Vec<_> = voyage.parts.iter().map(|part| part.name.as_str()).collect();
    assert_eq!(names, ["Voyage.cue", "t1.bin", "t2.bin", "t3.bin"]);
    let orbit = games.iter().find(|game| game.system == "nes").unwrap();
    assert_eq!(orbit.media.len(), 2, "the picture is a cover and a screenshot");

    let second = import(&vault, &read(dir.path()));
    assert_eq!((second.games_added, second.games_existing), (0, 2));
    assert_eq!((second.files_written, second.questions), (0, 0));
}

#[test]
fn one_game_in_two_differently_packed_zips_is_one_game_with_two_files() {
    let dir = tempdir().unwrap();
    let (game, notes) = (rom::nes(1), b"notes");
    tree(
        dir.path(),
        &[
            ("nes/Orbit.zip", &zip(&[("Orbit.nes", &game), ("notes.txt", notes)])),
            ("nes/xk-0042.zip", &zip(&[("NOTES.TXT", notes), ("xk-0042.nes", &game)])),
            ("nes/Tide.zip", &zip(&[("Tide.nes", &rom::nes(2)), ("notes.txt", notes)])),
        ],
    );
    let (_vault_dir, vault) = vault();
    import(&vault, &read(dir.path()));
    let games = releases(&vault);
    let of = |title: &str| games.iter().find(|game| game.title() == title).unwrap().game;
    assert_eq!(games.len(), 3);
    assert_eq!(of("Orbit"), of("xk-0042"));
    assert_ne!(of("Orbit"), of("Tide"));
    // Also when the second one comes later, from somewhere else.
    let other = tempdir().unwrap();
    write(other.path(), "nes/A.zip", &zip(&[("a.nes", &rom::nes(2)), ("b.txt", notes)]));
    import(&vault, &read(other.path()));
    let games = releases(&vault);
    let of = |title: &str| games.iter().find(|game| game.title() == title).unwrap().game;
    assert_eq!(of("A"), of("Tide"));
}
