//! Names that a drive takes for one. Which ones it does is up to the drive, so these tests only
//! ask that every game keeps its own bytes.

use super::import_copy::on_disk;
use super::*;
use crate::hash::sha256;
use crate::import::stage::{Failure, Stage, Wanted};
use crate::testing::vault;
use fixtures::{bytes, png, write};
use std::fs;
use tempfile::tempdir;

/// Every listed file has its own bytes, and there is no other.
fn check_files(vault: &Vault, count: usize) {
    let files = vault.catalog.files_after(0, 1000).unwrap();
    assert_eq!((files.len(), on_disk(vault).len()), (count, count), "{:?}", on_disk(vault));
    for file in files {
        let found = sha256(&vault.resolve(&file.path).unwrap(), &()).unwrap();
        assert_eq!(file.sha256, Some(found), "{}", file.path);
    }
}

/// Two games with these names, each with a cover, from folders of their own.
fn library(root: &Path, names: [&str; 2]) {
    for (number, name) in (1..).zip(names) {
        write(root, &format!("ROMs/gba/{number}/{name}.gba"), &bytes(number, 5000));
        let cover = format!("ES-DE/downloaded_media/gba/covers/{number}/{name}.png");
        write(root, &cover, &png(8, 8, [number as u8, 9, 9]));
    }
    write(root, "ES-DE/gamelists/gba/gamelist.xml", b"<gameList />");
}

#[test]
fn games_whose_names_a_drive_takes_for_one_keep_their_own_files() {
    for names in [
        ["Straße", "STRASSE"],
        ["\u{b5}Tron", "\u{3bc}Tron"],
        ["Poke\u{301}mon", "Pok\u{e9}mon"],
        ["Orbit", "ORBIT"],
    ] {
        let dir = tempdir().unwrap();
        library(dir.path(), names);
        let (_vault_dir, vault) = vault();
        let report = import(&vault, &read(dir.path()));
        assert_eq!((report.games_added, report.failed), (2, vec![]), "{names:?}");
        check_files(&vault, 4);
    }
}

#[test]
fn a_file_that_shows_up_at_the_last_moment_is_neither_replaced_nor_removed() {
    struct Between<'a>(&'a Path);
    impl Progress for Between<'_> {
        fn report(&self, stage: &str, _: u64, _: u64, _: &str) {
            if stage == "saving" && !self.0.exists() {
                fs::create_dir_all(self.0.parent().unwrap()).unwrap();
                // As large as the game, which is all that a cleanup could go by.
                fs::write(self.0, bytes(7, 5000)).unwrap();
            }
        }
    }
    let dir = tempdir().unwrap();
    write(dir.path(), "gba/Orbit.gba", &bytes(1, 5000));
    let (_vault_dir, vault) = vault();
    let place = vault.root().join("roms/gba/Orbit.gba");
    let source = read(dir.path());
    start(&vault, &source, &Choices::default(), &Between(&place)).unwrap_err();
    assert_eq!(fs::read(&place).unwrap(), bytes(7, 5000));

    assert_eq!(import(&vault, &source).games_added, 1);
    assert_eq!(fs::read(&place).unwrap(), bytes(7, 5000));
    assert_eq!(on_disk(&vault), ["roms/gba/Orbit (2).gba", "roms/gba/Orbit.gba"]);
}

#[test]
fn the_vault_spells_accents_in_one_way_and_the_game_keeps_its_own_name() {
    let dir = tempdir().unwrap();
    let decomposed = "Poke\u{301}mon";
    library(dir.path(), [decomposed, "Orbit"]);
    let (_vault_dir, vault) = vault();
    let report = import(&vault, &read(dir.path()));
    assert_eq!(report.renamed, [], "nobody sees a difference");
    let paths: Vec<String> =
        vault.catalog.files_after(0, 10).unwrap().into_iter().map(|file| file.path).collect();
    for path in ["roms/gba/Pok\u{e9}mon.gba", "media/gba/covers/Pok\u{e9}mon.png"] {
        assert!(paths.contains(&path.to_string()), "{paths:?}");
    }
    let name = format!("{decomposed}.gba");
    assert!(releases(&vault).iter().any(|game| game.parts[0].name == name));

    // A picture that is added by hand.
    write(dir.path(), "Mu\u{308}hle.png", &png(9, 9, [1, 1, 1]));
    let game = releases(&vault)[0].id;
    let picture = dir.path().join("Mu\u{308}hle.png");
    crate::media::add(&vault, game, formats::model::MediaType::Logo, &picture, &()).unwrap();
    assert!(vault.catalog.file_at("media/gba/logos/M\u{fc}hle.png").unwrap().is_some());
}

/// Not made up of a whole import, because this drive can't hold such a source file either.
#[test]
fn a_name_that_the_drive_refuses_stops_only_its_own_game() {
    let (_dir, vault) = vault();
    let mut stage = Stage::new(&vault, 1).unwrap();
    let mut choose = |name: &str| {
        let files = vec![format!("roms/gba/{name}.gba")];
        stage.choose(|_| Wanted { files: files.clone(), own_folder: None })
    };
    // No character has this number yet, so macOS refuses it.
    match choose("Orbit \u{378}") {
        Err(Failure::File(reason)) => assert!(reason.contains("Orbit"), "{reason}"),
        Err(Failure::Stop(error)) => panic!("{error}"),
        Ok(_) if cfg!(target_os = "macos") => panic!("macOS took the name"),
        Ok(_) => {}
    }
    assert!(choose("Orbit").is_ok());
}
