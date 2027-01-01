use super::*;
use crate::catalog::edits::Edit;
use crate::catalog::files::NewFile;
use crate::catalog::operations::{OperationKind, OperationState};
use crate::catalog::releases::NewMedia;
use crate::catalog::search::{Filter, Sort};
use crate::testing::{game, vault, voyage};
use formats::model::Field;
use rusqlite::Connection;
use std::process::{Command, Stdio};

fn refused<T>(result: Result<T>) -> Error {
    result.err().expect("this should have been refused")
}

#[test]
fn a_moved_vault_keeps_its_ids_and_finds_every_file() {
    let (dir, vault) = vault();
    let game = voyage(&vault);
    let before = vault.catalog.releases(&[game]).unwrap();
    let id = vault.id().to_string();
    drop(vault);

    let moved = dir.path().join("elsewhere");
    fs::rename(dir.path().join("vault"), &moved).unwrap();
    let vault = Vault::open(&moved).unwrap();
    assert_eq!(vault.id(), id);
    assert_eq!(vault.catalog.releases(&[game]).unwrap(), before);
    for file in vault.catalog.files_after(0, 100).unwrap() {
        assert!(vault.resolve(&file.path).unwrap().is_file(), "{}", file.path);
    }
}

#[test]
fn a_vault_from_before_versions_were_searched_finds_them_once_opened() {
    let (dir, vault) = vault();
    let id = vault.catalog.add_release(&game("nes", "Comet")).unwrap();
    drop(vault);
    // As 1.5 left it: the version is stored, and the search index doesn't have it.
    let root = dir.path().join("vault");
    let db = Connection::open(root.join(FILE_NAME)).unwrap();
    db.execute_batch("DELETE FROM meta WHERE key = 'versions_searched'").unwrap();
    db.execute(
        "INSERT INTO release_fields (release_id, field, imported) VALUES (?1, 'revision', 'Rev 7')",
        [id],
    )
    .unwrap();
    drop(db);
    let vault = Vault::open(&root).unwrap();
    let filter = Filter { text: "comet rev".into(), ..Filter::default() };
    assert_eq!(vault.catalog.list_ids(&filter, Sort::Title, false).unwrap(), [id]);
}

#[test]
fn no_path_of_a_managed_file_is_absolute() {
    let (dir, vault) = vault();
    voyage(&vault);
    drop(vault);
    let db = Connection::open(dir.path().join("vault").join(FILE_NAME)).unwrap();
    let absolute: i64 = db
        .query_row(
            "SELECT count(*) FROM (SELECT path AS p FROM files UNION ALL
               SELECT name FROM release_files UNION ALL SELECT name FROM system_files)
             WHERE p LIKE '/%' OR p LIKE '_:%' OR p LIKE '%\\%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(absolute, 0);
}

#[test]
fn a_drive_that_is_not_connected_is_offline() {
    #[cfg(windows)]
    let root = {
        let free = ('A'..='Z').rev().find(|d| !Path::new(&format!("{d}:\\")).exists()).unwrap();
        format!("{free}:\\Games\\Vault")
    };
    #[cfg(not(windows))]
    let root = "/Volumes/NOT CONNECTED 4711/Games/Vault";
    assert!(matches!(refused(Vault::open(Path::new(&root))), Error::DriveOffline(_)));
}

#[cfg(not(windows))]
#[test]
fn drives_are_found_where_each_system_mounts_them() {
    for (path, drive) in [
        ("/Volumes/CARD/Vault", Some("/Volumes/CARD")),
        ("/run/media/me/CARD/Vault", Some("/run/media/me/CARD")),
        ("/media/me/CARD", Some("/media/me/CARD")),
        ("/mnt/games/a/b", Some("/mnt/games")),
        ("/home/me/Vault", None),
    ] {
        assert_eq!(volume(Path::new(path)), drive.map(PathBuf::from), "{path}");
    }
}

#[test]
fn a_folder_that_is_gone_or_holds_no_vault_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    for root in [dir.path().join("gone"), dir.path().to_path_buf()] {
        assert!(matches!(refused(Vault::open(&root)), Error::VaultMissing(_)));
        assert!(!root.join(FILE_NAME).exists(), "opening must not create a catalog");
    }
}

#[test]
fn a_damaged_empty_or_lost_catalog_is_damaged() {
    let (dir, vault) = vault();
    backup::take(&vault).unwrap();
    drop(vault);
    let root = dir.path().join("vault");
    let catalog = root.join(FILE_NAME);

    fs::write(&catalog, "not a catalog at all, but long enough to be read").unwrap();
    assert!(matches!(refused(Vault::open(&root)), Error::CatalogDamaged(_)));
    fs::write(&catalog, "").unwrap();
    assert!(matches!(refused(Vault::open(&root)), Error::CatalogDamaged(_)));
    fs::remove_file(&catalog).unwrap();
    assert!(matches!(refused(Vault::open(&root)), Error::CatalogDamaged(_)));
}

#[test]
fn a_vault_of_a_newer_app_is_refused_and_left_alone() {
    let (dir, vault) = vault();
    drop(vault);
    let root = dir.path().join("vault");
    let db = Connection::open(root.join(FILE_NAME)).unwrap();
    db.pragma_update(None, "user_version", 99).unwrap();
    drop(db);
    assert!(matches!(refused(Vault::open(&root)), Error::NewerVault(99)));
}

#[test]
fn a_closed_vault_is_free_even_while_a_starting_program_shares_its_lock() {
    let (dir, vault) = vault();
    let shared = vault.lock.0.try_clone().unwrap();
    drop(vault);
    Vault::open(&dir.path().join("vault")).unwrap();
    drop(shared);
}

#[test]
fn a_vault_opens_once_and_again_after_it_was_closed() {
    let (dir, vault) = vault();
    let root = dir.path().join("vault");
    let handle = vault.handle().unwrap();
    assert!(matches!(refused(Vault::open(&root)), Error::AlreadyOpen));
    drop(vault);
    assert!(matches!(refused(Vault::open(&root)), Error::AlreadyOpen), "still in use");
    drop(handle);
    Vault::open(&root).unwrap();
}

/// Not a test of its own: the next one runs it as a second app and kills it.
#[test]
#[ignore = "helper process"]
fn hold_a_vault_open() {
    let Ok(root) = std::env::var("HELD_VAULT") else { return };
    let vault = Vault::create(Path::new(&root)).unwrap();
    vault.catalog.add_release(&game("nes", "Flight")).unwrap();
    vault.catalog.start_operation(OperationKind::Import, "/cards/old", "es-de", &()).unwrap();
    fs::write(vault.root().join(".ready"), "").unwrap();
    std::thread::sleep(std::time::Duration::from_secs(20));
}

#[test]
fn a_vault_opens_after_a_crash_with_its_games_and_interrupted_work() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("vault");
    let mut app = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "vault::tests::hold_a_vault_open", "--ignored"])
        .env("HELD_VAULT", &root)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    for _ in 0..500 {
        if root.join(".ready").exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let while_open = Vault::open(&root);
    app.kill().unwrap();
    app.wait().unwrap();
    assert!(matches!(refused(while_open), Error::AlreadyOpen));

    let vault = Vault::open(&root).unwrap();
    assert_eq!(vault.catalog.all_releases().unwrap().len(), 1);
    assert_eq!(vault.catalog.operations().unwrap()[0].state, OperationState::Interrupted);
}

#[test]
fn a_folder_with_other_things_does_not_become_a_vault() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(".DS_Store"), "").unwrap();
    fs::write(dir.path().join("letter.txt"), "").unwrap();
    assert!(matches!(refused(Vault::create(dir.path())), Error::Refused(_)));
    fs::remove_file(dir.path().join("letter.txt")).unwrap();
    Vault::create(dir.path()).unwrap();
}

#[test]
fn a_handle_sees_changes_while_the_vault_stays_in_use() {
    let (_dir, vault) = vault();
    let handle = vault.handle().unwrap();
    let work = std::thread::spawn(move || {
        handle.catalog.add_release(&game("nes", "Flight")).unwrap();
    });
    work.join().unwrap();
    let id = vault.catalog.all_releases().unwrap()[0];
    vault.catalog.edit(&[id], Field::Title, &Edit::Set("Glide".into())).unwrap();
    assert_eq!(vault.catalog.releases(&[id]).unwrap()[0].title(), "Glide");
}

#[test]
fn a_removable_drive_has_a_name_and_the_own_disk_has_none() {
    let name = |path: &str| volume_name(Path::new(path));
    if cfg!(unix) {
        assert_eq!(name("/Volumes/Archive/Retro Vault").as_deref(), Some("Archive"));
        assert_eq!(name("/run/media/me/CARD/Vault").as_deref(), Some("CARD"));
        assert_eq!(name("/home/me/Vault"), None);
    } else {
        let own = std::env::var("SystemDrive").unwrap();
        assert_eq!(name(&format!(r"{own}\Users\me\Vault")), None);
        let other = if own.eq_ignore_ascii_case("E:") { "F:" } else { "E:" };
        assert_eq!(name(&format!(r"{other}\Vault")), Some(format!(r"{other}\")));
    }
}

#[test]
fn a_link_takes_nothing_out_of_the_vault() {
    use crate::catalog::files::FileKind;
    use crate::{copy, hash};
    let (dir, vault) = vault();
    let outside = dir.path().join("outside");
    fs::create_dir(&outside).unwrap();
    let source = dir.path().join("a.nes");
    fs::write(&source, "invented").unwrap();
    let sha256 = hash::sha256(&source, &()).unwrap();
    let add = || copy::add(&vault, &source, &sha256, FileKind::Rom, "roms/nes/a.nes", &());
    let refuses = |linked: &str| {
        let folder = vault.root().join(linked);
        let _ = fs::remove_dir(&folder);
        fixtures::link(&outside, &folder);
        assert!(matches!(add(), Err(Error::Refused(_))), "{linked}");
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 0, "{linked}");
        fs::remove_dir(&folder).or_else(|_| fs::remove_file(&folder)).unwrap();
    };
    refuses("cache");
    refuses("roms");
    fixtures::link(&outside, &vault.root().join("backups"));
    assert!(matches!(backup::take(&vault), Err(Error::Refused(_))));
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
    // A link inside the vault does no harm.
    fs::create_dir_all(vault.root().join("roms/famicom")).unwrap();
    fixtures::link(Path::new("famicom"), &vault.root().join("roms/nes"));
    add().unwrap();
    assert!(vault.root().join("roms/famicom/a.nes").is_file());
}

#[test]
fn another_vault_at_the_same_path_is_not_taken_for_the_open_one() {
    let dir = tempfile::tempdir().unwrap();
    let [root, other] = ["vault", "other"].map(|name| dir.path().join(name));
    fixtures::drive(&root);
    let vault = Vault::create(&root).unwrap();
    voyage(&vault);
    drop(Vault::create(&other).unwrap());
    // What a swapped card looks like.
    fs::rename(&root, dir.path().join("away")).unwrap();
    fs::rename(&other, &root).unwrap();
    assert!(matches!(vault.check_present(), Err(Error::VaultMissing(_))));
    assert!(matches!(refused(vault.handle()), Error::VaultMissing(_)));

    let old = vault.id().to_string();
    // SQLite on Windows takes two catalogs at one path for one. The app closes the old one first.
    if cfg!(windows) {
        drop(vault);
    }
    let reopened = Vault::open(&root).unwrap();
    assert_ne!(reopened.id(), old);
    reopened.handle().unwrap();
}

#[test]
fn the_size_tells_games_and_media_apart_and_counts_a_shared_file_once() {
    let (_dir, vault) = vault();
    let add = |path: &str, kind, size| {
        let path = path.into();
        vault.catalog.add_file(&NewFile { path, kind, size, mtime: 0, sha256: None }).unwrap()
    };
    let (first, second) =
        (voyage(&vault), vault.catalog.add_release(&game("nes", "Comet")).unwrap());
    let before = vault.size().unwrap();
    let cover = add("media/nes/Comet/cover.png", FileKind::Media, 1000);
    for release in [first, second] {
        let media = NewMedia::named(cover, MediaType::BackCover, "Comet.png", None);
        vault.catalog.add_media(release, &media).unwrap();
    }
    add("roms/nes/Comet.nes", FileKind::Rom, 50);
    add("bios/disksys.rom", FileKind::Bios, 7);
    let size = vault.size().unwrap();
    assert_eq!(size.media, before.media + 1000);
    assert_eq!(size.games, before.games + 50);
    // The catalog file itself may grow meanwhile.
    assert!(size.total >= before.total + 1057, "{size:?} {before:?}");
}
