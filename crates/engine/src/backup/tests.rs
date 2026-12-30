use super::*;
use crate::catalog::edits::Edit;
use crate::catalog::files::FileKind;
use crate::health::{Depth, check};
use crate::testing::{game, media, put, vault, voyage};
use formats::model::{Field, MediaType};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};

fn names(root: &Path) -> Vec<String> {
    list(root).unwrap().into_iter().map(|b| b.taken_at).collect()
}

/// Makes the file of a backup that was taken at another time.
fn pretend_backup(root: &Path, taken_at: &str) {
    fs::create_dir_all(root.join(FOLDER)).unwrap();
    fs::write(root.join(FOLDER).join(format!("library-{taken_at}.sqlite")), "").unwrap();
}

#[test]
fn a_snapshot_taken_during_writes_is_whole() {
    let (_dir, vault) = vault();
    let writer = vault.handle().unwrap();
    let (written, stop) = (&AtomicBool::new(false), &AtomicBool::new(false));
    std::thread::scope(|scope| {
        scope.spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                writer.catalog.add_release(&game("nes", "Flight")).unwrap();
                written.store(true, Ordering::Relaxed);
            }
        });
        while !written.load(Ordering::Relaxed) {
            std::thread::yield_now();
        }
        let backups = [take(&vault), take(&vault)];
        stop.store(true, Ordering::Relaxed);
        for backup in backups {
            let snapshot = Catalog::connect(&backup.unwrap().path).unwrap();
            snapshot.check().unwrap();
            assert!(!snapshot.all_releases().unwrap().is_empty());
        }
    });
}

#[test]
fn a_backup_says_how_many_changes_came_after_it() {
    let (_dir, vault) = vault();
    let id = voyage(&vault);
    vault.catalog.edit(&[id], Field::Title, &Edit::Set("My Voyage".into())).unwrap();
    let backup = take(&vault).unwrap();
    let later = || contents(&backup, Some(&vault)).unwrap();
    assert_eq!(later(), Contents { games: 1, later: Some(Later::default()) });

    vault.catalog.edit(&[id], Field::Title, &Edit::UseOriginal).unwrap();
    vault.catalog.edit(&[id], Field::Genre, &Edit::Set("Sailing".into())).unwrap();
    vault.catalog.tag(&[id], "Sea", true).unwrap();
    let changes = Later { changes: 3, ..Later::default() };
    assert_eq!(later(), Contents { games: 1, later: Some(changes) });
    assert_eq!(contents(&backup, None).unwrap().later, None);
}

#[test]
fn a_backup_says_how_many_games_and_pictures_came_after_it() {
    let (_dir, vault) = vault();
    let id = voyage(&vault);
    let backup = take(&vault).unwrap();
    vault.catalog.add_release(&game("nes", "Flight")).unwrap();
    let picture = put(&vault, FileKind::Media, "media/psx/logos/Voyage.png", b"logo");
    vault.catalog.add_media(id, &media(picture, MediaType::Logo)).unwrap();
    put(&vault, FileKind::Bios, "bios/psx/a.bin", b"bios");
    let later = contents(&backup, Some(&vault)).unwrap().later;
    assert_eq!(later, Some(Later { changes: 0, games: 1, pictures: 1, system_files: 1 }));
}

#[test]
fn a_restored_vault_has_its_edits_and_covers_and_reports_a_lost_track() {
    let (_dir, vault) = vault();
    let id = voyage(&vault);
    vault.catalog.edit(&[id], Field::Title, &Edit::Set("My Voyage".into())).unwrap();
    let backup = take(&vault).unwrap();
    let root = vault.root().to_path_buf();
    drop(vault);
    fs::write(root.join(FILE_NAME), "damaged, and long enough to be looked at").unwrap();
    fs::remove_file(root.join("roms/psx/Voyage/D2/Night.bin")).unwrap();
    assert!(matches!(Vault::open(&root), Err(Error::CatalogDamaged(_))));

    let vault = restore(&root, &backup).unwrap();
    check(&vault, Depth::Quick, &()).unwrap();
    let release = &vault.catalog.releases(&[id]).unwrap()[0];
    assert_eq!(release.title(), "My Voyage");
    assert_eq!(release.media.iter().filter(|m| m.kind == MediaType::Cover).count(), 2);
    assert_eq!(release.parts.len(), 6, "the links of the lost track are kept");
    let problems = vault.catalog.problems().unwrap();
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].name, "roms/psx/Voyage/D2/Night.bin");
    assert_eq!(problems[0].releases[0].release, id);
}

#[test]
fn an_open_vault_and_a_damaged_snapshot_are_not_restored() {
    let (_dir, vault) = vault();
    let id = vault.catalog.add_release(&game("nes", "Flight")).unwrap();
    let backup = take(&vault).unwrap();
    let root = vault.root().to_path_buf();
    assert!(matches!(restore(&root, &backup), Err(Error::AlreadyOpen)));
    drop(vault);
    fs::write(&backup.path, "damaged, and long enough to be looked at").unwrap();
    assert!(matches!(restore(&root, &backup), Err(Error::CatalogDamaged(_))));
    assert_eq!(Vault::open(&root).unwrap().catalog.all_releases().unwrap(), [id]);
}

#[test]
fn only_the_oldest_snapshot_beyond_the_limit_goes() {
    let (_dir, vault) = vault();
    let days: Vec<String> =
        (0..KEEP).map(|i| format!("2020-01-{:02}T00-00-00.000Z", i + 1)).collect();
    days.iter().for_each(|day| pretend_backup(vault.root(), day));
    let newest = take(&vault).unwrap().taken_at;
    let mut expected = days[1..].to_vec();
    expected.push(newest);
    expected.reverse();
    assert_eq!(names(vault.root()), expected);
}

#[test]
fn a_snapshot_is_due_once_a_day() {
    let (_dir, vault) = vault();
    pretend_backup(vault.root(), "2020-01-01T00-00-00.000Z");
    let taken = take_if_due(&vault).unwrap().unwrap();
    assert_eq!(list(vault.root()).unwrap()[0], taken);
    assert_eq!(take_if_due(&vault).unwrap(), None);
}

#[test]
fn a_snapshot_from_a_wrong_clock_stops_no_backup() {
    let (_dir, vault) = vault();
    let future: Vec<String> =
        (0..KEEP).map(|i| format!("2999-01-{:02}T00-00-00.000Z", i + 1)).collect();
    future.iter().for_each(|day| pretend_backup(vault.root(), day));
    let taken = take_if_due(&vault).unwrap().expect("a snapshot is due");
    assert_eq!(names(vault.root()).len(), KEEP + 1);
    assert!(taken.path.is_file());
    assert_eq!(take_if_due(&vault).unwrap(), None);
}

#[test]
fn snapshots_taken_at_once_leave_each_other_alone() {
    let (_dir, vault) = vault();
    voyage(&vault);
    let handles: Vec<Vault> = (0..4).map(|_| vault.handle().unwrap()).collect();
    std::thread::scope(|scope| {
        for handle in handles {
            scope.spawn(move || {
                for _ in 0..3 {
                    let taken = take(&handle).unwrap();
                    assert_eq!(Catalog::count_games(&taken.path).unwrap(), 1);
                }
            });
        }
    });
    assert!(!vault.root().join(FOLDER).join("unfinished").exists());
}

/// The files of a vault whose app crashed: the last edit is only in `library.sqlite-wal`.
fn crashed(vault: &Vault, root: &Path) {
    fs::create_dir(root).unwrap();
    for name in [FILE_NAME, "library.sqlite-wal"] {
        fs::copy(vault.root().join(name), root.join(name)).unwrap();
    }
}

#[test]
fn a_restore_keeps_the_latest_edits_of_the_old_catalog() {
    let (dir, vault) = vault();
    let id = voyage(&vault);
    let backup = take(&vault).unwrap();
    vault.catalog.edit(&[id], Field::Title, &Edit::Set("My Voyage".into())).unwrap();
    let root = dir.path().join("crashed");
    crashed(&vault, &root);

    let restored = restore(&root, &backup).unwrap();
    assert_eq!(restored.catalog.releases(&[id]).unwrap()[0].title(), "Voyage & Tide");

    // The old one is a backup like the others, and brings everything back.
    let replaced = list(&root).unwrap().remove(0);
    assert!(replaced.is_replaced);
    assert_eq!(contents(&replaced, Some(&restored)).unwrap().games, 1);
    drop(restored);
    let undone = restore(&root, &replaced).unwrap();
    assert_eq!(undone.catalog.releases(&[id]).unwrap()[0].title(), "My Voyage");
    assert_eq!(list(&root).unwrap().len(), 2);
}

#[test]
fn a_replaced_catalog_neither_counts_as_a_backup_nor_goes_with_the_oldest() {
    let (_dir, vault) = vault();
    for day in 1..=KEEP {
        let name = format!("replaced-2020-01-{day:02}T00-00-00.000Z.sqlite");
        fixtures::write(vault.root(), &format!("{FOLDER}/{name}"), b"");
    }
    take_if_due(&vault).unwrap().expect("a snapshot is due");
    assert_eq!(names(vault.root()).len(), KEEP + 1);
}

#[test]
fn a_restore_that_was_cut_short_never_opens_half_a_catalog() {
    let (dir, vault) = vault();
    let id = voyage(&vault);
    let backup = take(&vault).unwrap();
    vault.catalog.edit(&[id], Field::Title, &Edit::Set("My Voyage".into())).unwrap();
    let root = dir.path().join("crashed");
    crashed(&vault, &root);
    // A folder with the name of the second companion can't be removed as a file.
    let stop = root.join("library.sqlite-shm");
    fs::create_dir(&stop).unwrap();
    assert!(restore(&root, &backup).is_err());
    assert!(matches!(Vault::open(&root), Err(Error::VaultMissing(_) | Error::CatalogDamaged(_))));

    fs::remove_dir(&stop).unwrap();
    let vault = restore(&root, &backup).unwrap();
    assert_eq!(vault.catalog.releases(&[id]).unwrap()[0].title(), "Voyage & Tide");
}

#[test]
fn the_json_lists_every_game_edit_and_file() {
    let (dir, vault) = vault();
    let id = voyage(&vault);
    vault.catalog.edit(&[id], Field::Title, &Edit::Set("My Voyage".into())).unwrap();
    vault.catalog.add_release(&game("nes", "Flight")).unwrap();
    let to = dir.path().join("details.json");
    write_json(&vault, &to).unwrap();

    let json: Value = serde_json::from_slice(&fs::read(&to).unwrap()).unwrap();
    assert_eq!(json["vault"], vault.id());
    let releases = json["releases"].as_array().unwrap();
    assert_eq!(releases.len(), 2);
    let title = &releases[0]["fields"]["title"];
    assert_eq!(
        (&title["imported"], &title["edited"]),
        (&"Voyage & Tide".into(), &"My Voyage".into())
    );
    let paths = |list: &str| -> Vec<String> {
        let list = releases[0][list].as_array().unwrap();
        list.iter().map(|p| p["file"]["path"].as_str().unwrap().to_string()).collect()
    };
    let mut listed = [paths("parts"), paths("media")].concat();
    listed.sort();
    let mut files: Vec<String> =
        vault.catalog.files_after(0, 100).unwrap().into_iter().map(|f| f.path).collect();
    files.sort();
    assert_eq!(listed, files);
}
