use super::*;
use crate::catalog::edits::Edit;
use crate::catalog::files::Status;
use crate::catalog::operations::OperationKind;
use crate::catalog::questions::{NewQuestion, Proposal};
use crate::catalog::releases::{NewRelease, Role};
use crate::catalog::system::{SettingsUse, SystemGroup, SystemUse};
use crate::testing::{game, media, part, put, vault, voyage};
use fixtures::Snapshot;
use formats::model::{Field, MediaType};
use std::path::PathBuf;

/// A bin for tests, so that nothing lands in the real one.
fn bin_in(folder: PathBuf) -> impl Fn(&Path) -> Result<()> {
    move |path| {
        fs::create_dir_all(&folder).unwrap();
        fs::rename(path, folder.join(path.file_name().unwrap())).unwrap();
        Ok(())
    }
}

/// The files of a vault without its catalog.
fn files(vault: &Vault) -> Vec<Snapshot> {
    FILE_FOLDERS.iter().map(|folder| Snapshot::take(&vault.root().join(folder))).collect()
}

fn assert_same_files(vault: &Vault, before: &[Snapshot]) {
    for (before, now) in before.iter().zip(files(vault)) {
        assert_eq!(before.diff(&now), fixtures::Diff::default());
    }
}

/// A one-file game with its own cover. The file is `roms/<system>/<title>.rom`.
fn simple(vault: &Vault, system: &str, title: &str) -> i64 {
    let name = format!("{title}.rom");
    let text = format!("{system} {title}");
    let rom = put(vault, FileKind::Rom, &format!("roms/{system}/{name}"), text.as_bytes());
    let cover = format!("media/{system}/covers/{title}.png");
    let cover = put(vault, FileKind::Media, &cover, format!("cover {text}").as_bytes());
    let new = NewRelease {
        parts: vec![part(&name, rom, Role::Entry)],
        media: vec![media(cover, MediaType::Cover)],
        ..game(system, title)
    };
    vault.catalog.add_release(&new).unwrap()
}

fn paths(vault: &Vault, game: i64) -> Vec<String> {
    let release = vault.catalog.releases(&[game]).unwrap().remove(0);
    let parts = release.parts.into_iter().filter_map(|p| p.file).map(|f| f.path);
    parts.chain(release.media.into_iter().map(|m| m.file.path)).collect()
}

fn assert_all_there(vault: &Vault, game: i64) {
    for path in paths(vault, game) {
        assert!(vault.resolve(&path).unwrap().is_file(), "{path}");
    }
}

#[test]
fn removed_games_go_to_the_bin_and_shared_files_stay() {
    let (dir, vault) = vault();
    let gone = simple(&vault, "psx", "Orbit");
    let other = simple(&vault, "psx", "Harbour");
    let shared = put(&vault, FileKind::Media, "media/psx/covers/Both.png", b"both");
    for id in [gone, other] {
        vault.catalog.add_media(id, &media(shared, MediaType::Cover)).unwrap();
    }
    let bios = put(&vault, FileKind::Bios, "bios/psx/boot.bin", b"boot");
    let use_ = SystemUse {
        system: "psx".into(),
        emulator: String::new(),
        group: SystemGroup::Bios,
        name: "boot.bin".into(),
    };
    vault.catalog.add_system_use(bios, &use_).unwrap();

    let own = "psx Orbit".len() + "cover psx Orbit".len();
    let expected = Removal { games: 1, files: 2, bytes: own as u64, shared_files: 1 };
    assert_eq!(preview_removal(&vault, &[gone]).unwrap(), expected);

    let bin = dir.path().join("bin");
    remove_with(&vault, &[gone], &bin_in(bin.clone())).unwrap();
    assert_eq!(vault.catalog.all_releases().unwrap(), [other]);
    assert_all_there(&vault, other);
    assert!(vault.root().join("bios/psx/boot.bin").is_file());
    assert!(!vault.root().join("roms/psx/Orbit.rom").exists());
    let binned = fs::read_dir(bin).unwrap().next().unwrap().unwrap().path();
    assert_eq!(fs::read(binned.join("roms/psx/Orbit.rom")).unwrap(), b"psx Orbit");
    assert!(binned.join("media/psx/covers/Orbit.png").is_file());
    assert_eq!(vault.catalog.file_count().unwrap(), 4);
}

#[test]
fn files_shared_only_among_the_removed_games_go_too() {
    let (dir, vault) = vault();
    let games = [simple(&vault, "psx", "Orbit"), simple(&vault, "psx", "Harbour")];
    let shared = put(&vault, FileKind::Media, "media/psx/covers/Both.png", b"both");
    for id in games {
        vault.catalog.add_media(id, &media(shared, MediaType::Cover)).unwrap();
    }
    assert_eq!(preview_removal(&vault, &games).unwrap().shared_files, 0);
    remove_with(&vault, &games, &bin_in(dir.path().join("bin"))).unwrap();
    assert_eq!(vault.catalog.file_count().unwrap(), 0);
    assert!(!vault.root().join("media/psx").exists());
}

#[test]
fn a_setting_for_one_game_goes_with_it_and_a_picture_in_question_stays() {
    let (dir, vault) = vault();
    let gone = simple(&vault, "psx", "Orbit");
    let other = simple(&vault, "psx", "Harbour");
    let config = put(&vault, FileKind::Settings, "configs/retroarch/default/Orbit.cfg", b"x");
    let use_ = SettingsUse {
        emulator: "retroarch".into(),
        preset: "default".into(),
        kind: "override".into(),
        system: None,
        release: Some(gone),
    };
    vault.catalog.add_settings_use(config, &use_).unwrap();
    let cover = vault.catalog.file_at("media/psx/covers/Orbit.png").unwrap().unwrap();
    let question = NewQuestion {
        group: "covers".into(),
        subject: "orbit".into(),
        release: Some(other),
        proposal: Proposal::Media { file: cover.id, media: MediaType::Cover, source: None },
    };
    vault.catalog.ask(&question).unwrap();

    remove_with(&vault, &[gone], &bin_in(dir.path().join("bin"))).unwrap();
    assert!(vault.catalog.settings_files().unwrap().is_empty());
    assert!(!vault.root().join("configs/retroarch").exists());
    assert!(vault.root().join("media/psx/covers/Orbit.png").is_file());
}

#[test]
fn without_a_bin_nothing_is_removed() {
    let (_dir, vault) = vault();
    let id = voyage(&vault);
    let before = files(&vault);
    let game = vault.catalog.releases(&[id]).unwrap();
    let no_bin = |_: &Path| Err(Error::Refused("no bin".into()));
    assert!(remove_with(&vault, &[id], &no_bin).is_err());
    assert_same_files(&vault, &before);
    assert_eq!(vault.catalog.releases(&[id]).unwrap(), game);
    let left: Vec<_> = fs::read_dir(vault.root()).unwrap().flatten().collect();
    assert!(!left.iter().any(|e| e.file_name().to_string_lossy().starts_with("Removed")));
}

#[test]
fn a_source_remembers_that_its_game_was_removed() {
    let (dir, vault) = vault();
    let id = voyage(&vault);
    remove_with(&vault, &[id], &bin_in(dir.path().join("bin"))).unwrap();
    let source = vault.catalog.sources().unwrap()[0].id;
    assert_eq!(vault.catalog.known_entries(source).unwrap()["psx/Sea/Voyage.m3u"], None);
}

#[test]
fn another_system_keeps_ids_edits_and_covers_and_moves_the_files() {
    let (_dir, vault) = vault();
    let games = [voyage(&vault), simple(&vault, "psx", "Orbit"), simple(&vault, "snes", "Tide")];
    vault.catalog.edit(&games[1..2], Field::Title, &Edit::Set("Orbit Two".into())).unwrap();
    let before = vault.catalog.releases(&games).unwrap();
    change_system(&vault, &games, "saturn").unwrap();

    let after = vault.catalog.releases(&games).unwrap();
    for (before, after) in before.iter().zip(&after) {
        assert_eq!(after.system, "saturn");
        assert_eq!((before.id, &before.fields), (after.id, &after.fields));
        let ids = |r: &crate::catalog::releases::Release| {
            let parts = r.parts.iter().filter_map(|p| p.file.as_ref()).map(|f| f.id);
            parts.chain(r.media.iter().map(|m| m.file.id)).collect::<Vec<_>>()
        };
        assert_eq!(ids(before), ids(after));
        assert_all_there(&vault, after.id);
    }
    assert!(paths(&vault, games[0]).contains(&"roms/saturn/Voyage/D1/Day.cue".to_string()));
    assert!(paths(&vault, games[0]).contains(&"media/saturn/covers/Voyage.png".to_string()));
    assert!(!vault.root().join("roms/psx").exists());
}

#[test]
fn a_taken_name_gets_a_number_and_a_games_folder_stays_together() {
    let (_dir, vault) = vault();
    let id = voyage(&vault);
    put(&vault, FileKind::Rom, "roms/saturn/voyage/Other.bin", b"other");
    let orbits = [simple(&vault, "psx", "Orbit"), simple(&vault, "snes", "Orbit")];
    change_system(&vault, &[id, orbits[0], orbits[1]], "saturn").unwrap();
    let roms: Vec<_> = paths(&vault, id).into_iter().filter(|p| p.starts_with("roms")).collect();
    assert!(roms.iter().all(|p| p.starts_with("roms/saturn/Voyage (2)/")), "{roms:?}");
    let names = orbits.map(|id| paths(&vault, id)[0].clone());
    assert_eq!(names, ["roms/saturn/Orbit.rom", "roms/saturn/Orbit (2).rom"]);
    orbits.iter().for_each(|id| assert_all_there(&vault, *id));
}

#[test]
fn a_file_of_a_game_that_stays_does_not_move() {
    let (_dir, vault) = vault();
    let (moved, stays) = (simple(&vault, "psx", "Orbit"), simple(&vault, "psx", "Harbour"));
    let cover = vault.catalog.file_at("media/psx/covers/Orbit.png").unwrap().unwrap();
    vault.catalog.add_media(stays, &media(cover.id, MediaType::Cover)).unwrap();
    change_system(&vault, &[moved], "saturn").unwrap();
    assert_eq!(paths(&vault, moved), ["roms/saturn/Orbit.rom", "media/psx/covers/Orbit.png"]);
    assert_all_there(&vault, stays);
}

#[test]
fn undo_brings_back_each_system_and_the_files() {
    let (_dir, vault) = vault();
    let games = [voyage(&vault), simple(&vault, "snes", "Tide")];
    let before = files(&vault);
    let releases = vault.catalog.releases(&games).unwrap();
    change_system(&vault, &games, "saturn").unwrap();
    let change = vault.catalog.last_change().unwrap().unwrap();
    assert_eq!(change.action, "system");
    undo(&vault, change.id).unwrap();
    assert_same_files(&vault, &before);
    assert_eq!(vault.catalog.releases(&games).unwrap(), releases);
}

#[test]
fn an_error_halfway_leaves_files_and_catalog_as_they_were() {
    let (_dir, vault) = vault();
    let games = [simple(&vault, "psx", "Orbit"), voyage(&vault)];
    // A file where the folder for the second game's media should be.
    fixtures::write(vault.root(), "roms/saturn", b"in the way");
    let before = files(&vault);
    let releases = vault.catalog.releases(&games).unwrap();
    assert!(change_system(&vault, &games, "saturn").is_err());
    assert_same_files(&vault, &before);
    assert_eq!(vault.catalog.releases(&games).unwrap(), releases);
    assert_eq!(vault.catalog.meta(JOURNAL).unwrap(), None);
}

/// Writes the journal and moves some of the files, as if the app had crashed then.
fn crash_after(vault: &Vault, journal: &Journal, moved: usize) {
    vault.catalog.set_meta(JOURNAL, &serde_json::to_string(journal).unwrap()).unwrap();
    move_files(vault, &journal.moves[..moved]).unwrap();
}

#[test]
fn opening_after_a_crash_puts_the_moved_files_back() {
    let (dir, vault) = vault();
    let id = voyage(&vault);
    let before = files(&vault);
    let moves = plan_moves(&vault, &[(id, "saturn".to_string())].into()).unwrap();
    assert_eq!(moves.len(), 8);
    crash_after(&vault, &Journal { moves, removal: None }, 5);
    drop(vault);
    let vault = Vault::open(&dir.path().join("vault")).unwrap();
    assert_same_files(&vault, &before);
    assert_eq!(vault.catalog.releases(&[id]).unwrap()[0].system, "psx");
}

#[test]
fn a_crash_after_the_files_reached_the_bin_finishes_the_removal() {
    let (dir, vault) = vault();
    let id = simple(&vault, "psx", "Orbit");
    let folder = "Removed games x".to_string();
    let moves = paths(&vault, id).into_iter().map(|p| (p.clone(), format!("{folder}/{p}")));
    let journal = Journal {
        moves: moves.collect(),
        removal: Some(Removing { games: vec![id], folder: folder.clone() }),
    };
    crash_after(&vault, &journal, 2);
    fs::rename(vault.root().join(&folder), dir.path().join("bin")).unwrap();
    drop(vault);
    let vault = Vault::open(&dir.path().join("vault")).unwrap();
    assert!(vault.catalog.all_releases().unwrap().is_empty());
    assert_eq!(vault.catalog.file_count().unwrap(), 0);
    assert_eq!(vault.catalog.meta(JOURNAL).unwrap(), None);
}

#[test]
fn nothing_moves_while_an_import_or_export_runs() {
    let (_dir, vault) = vault();
    let id = simple(&vault, "psx", "Orbit");
    vault.catalog.start_operation(OperationKind::Export, "/card", "onion", &()).unwrap();
    assert!(matches!(change_system(&vault, &[id], "saturn"), Err(Error::Refused(_))));
}

#[test]
fn a_missing_file_does_not_stop_a_change_or_a_removal() {
    let (dir, vault) = vault();
    let id = simple(&vault, "psx", "Orbit");
    let rom = vault.catalog.file_at("roms/psx/Orbit.rom").unwrap().unwrap();
    fs::remove_file(vault.root().join("roms/psx/Orbit.rom")).unwrap();
    vault.catalog.set_status(&[rom.id], Status::Missing).unwrap();
    change_system(&vault, &[id], "saturn").unwrap();
    assert_eq!(paths(&vault, id), ["roms/psx/Orbit.rom", "media/saturn/covers/Orbit.png"]);
    remove_with(&vault, &[id], &bin_in(dir.path().join("bin"))).unwrap();
    assert_eq!(vault.catalog.file_count().unwrap(), 0);
}

/// Leaves one invented file in the bin of the computer it runs on.
#[test]
#[ignore = "uses the computer's real bin"]
fn the_real_bin_takes_removed_games() {
    let (_dir, vault) = vault();
    let id = simple(&vault, "psx", "Orbit");
    remove(&vault, &[id]).unwrap();
    assert!(vault.catalog.all_releases().unwrap().is_empty());
    assert_eq!(vault.catalog.file_count().unwrap(), 0);
    let left: Vec<_> = fs::read_dir(vault.root()).unwrap().flatten().collect();
    assert!(!left.iter().any(|e| e.file_name().to_string_lossy().starts_with("Removed")));
}
