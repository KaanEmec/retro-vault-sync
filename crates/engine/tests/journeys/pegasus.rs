//! A library that a person wrote for Pegasus: into the vault, to ES-DE, and back beside the files
//! that are there.

use crate::support::*;
use engine::catalog::edits::Edit;
use engine::export::report::LossKind;
use fixtures::{Snapshot, png, rom, tree};
use formats::model::{Field, MediaType};
use std::fs;
use tempfile::tempdir;

const LIST: &str = "roms/snes/metadata.pegasus.txt";
const OTTER: &str = "# My shelf
collection: Super Nintendo
shortname: snes
launch: snes9x \"{file.path}\"

game: Star Otter
file: Star Otter (USA).sfc
rating: 86%
description:
  First paragraph.
  .
  Second paragraph.
x-vault-id: 01JABCDEF

game: Lamp: Quest
file: sub/Lamp Quest.sfc
";
/// The one that EmuDeck puts into each folder.
const EMUDECK: &str =
    "collection: Super Nintendo\nextensions: sfc\nlaunch: retroarch {file.path}\n";

fn library(home: &std::path::Path) {
    tree(
        home,
        &[
            (LIST, OTTER.as_bytes()),
            ("roms/snes/metadata.txt", EMUDECK.as_bytes()),
            ("roms/snes/Star Otter (USA).sfc", &rom::snes(1, false)),
            ("roms/snes/sub/Lamp Quest.sfc", &rom::snes(2, false)),
            ("roms/snes/Loose Game.sfc", &rom::snes(3, false)),
            ("roms/snes/media/Star Otter (USA)/boxFront.png", &png(30, 40, [200, 30, 30])),
            ("roms/snes/media/sub/Lamp Quest/screenshot1.png", &png(32, 24, [30, 200, 30])),
        ],
    );
}

#[test]
fn a_pegasus_library_keeps_its_rating_and_paragraphs_and_es_de_shows_them_rounded() {
    let home = tempdir().unwrap();
    library(home.path());
    let before = Snapshot::take(home.path());
    let (_dir, vault) = new_vault();
    let source = read(home.path(), None);
    let report = import(&vault, &source);
    assert_eq!(report.questions, 0);
    assert!(before.diff(&Snapshot::take(home.path())).is_empty(), "the source changed");
    assert_eq!(games(&vault).len(), 3);
    game(&vault, "Loose Game");
    let otter = game(&vault, "Star Otter");
    let details = shown(&otter);
    assert_eq!(details[&Field::Rating], "0.86");
    assert_eq!(details[&Field::Description], "First paragraph.\n\nSecond paragraph.");
    assert_eq!(pictures(&vault, &otter)[&MediaType::Cover], [[200, 30, 30]]);
    let lamp = game(&vault, "Lamp: Quest");
    assert_eq!(pictures(&vault, &lamp)[&MediaType::Screenshot], [[30, 200, 30]]);

    // ES-DE has half stars (es-de.md).
    let card = tempdir().unwrap();
    let report = export(&vault, &request(&vault, "es-de-linux", card.path()));
    let list = fs::read_to_string(card.path().join("ES-DE/gamelists/snes/gamelist.xml")).unwrap();
    assert!(list.contains("<rating>0.9</rating>"), "{list}");
    let rounded = |loss: &&engine::export::report::Loss| {
        loss.kind == LossKind::Changed && loss.field == Some(Field::Rating)
    };
    let loss = report.losses.iter().find(rounded).expect("the report names the rating");
    let example = loss.example.as_ref().unwrap();
    assert_eq!((&*example.vault, &*example.destination), ("0.86", "0.9"));

    let card = tempdir().unwrap();
    let report = export(&vault, &request(&vault, "pegasus", card.path()));
    assert_eq!(report.losses.iter().find(rounded), None);
    let list = fs::read_to_string(card.path().join(LIST)).unwrap();
    assert!(list.contains("\nrating: 86%\n"), "{list}");
    assert!(list.contains("\n  First paragraph.\n  .\n  Second paragraph.\n"), "{list}");
}

#[test]
fn an_export_beside_a_persons_pegasus_files_changes_only_what_the_vault_changed() {
    let home = tempdir().unwrap();
    library(home.path());
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    let card = tempdir().unwrap();
    library(card.path());
    let mine = "/mnt/other games\n";
    fixtures::write(card.path(), ".config/pegasus-frontend/game_dirs.txt", mine.as_bytes());
    let otter = game(&vault, "Star Otter").id;
    vault.catalog.edit(&[otter], Field::Developer, &Edit::Set("Moss".into())).unwrap();

    export(&vault, &request(&vault, "pegasus", card.path()));
    let read = |path: &str| fs::read_to_string(card.path().join(path)).unwrap();
    assert_eq!(read("roms/snes/metadata.txt"), EMUDECK);
    let list = read(LIST);
    // The comment, the launch line and the key of the person's own are where they were.
    assert!(list.starts_with(OTTER.split_once("\ngame: Lamp").unwrap().0.trim_end()), "{list}");
    assert!(list.contains("x-vault-id: 01JABCDEF\ndeveloper: Moss\n"), "{list}");
    assert!(list.contains("\ngame: Lamp: Quest\nfile: sub/Lamp Quest.sfc\n"), "{list}");
    assert!(list.contains("\ngame: Loose Game\nfile: Loose Game.sfc\n"), "{list}");
    let dirs = read(".config/pegasus-frontend/game_dirs.txt");
    assert_eq!(dirs, format!("{mine}/home/ada/roms/snes\n"));

    let before = Snapshot::take(card.path());
    export(&vault, &request(&vault, "pegasus", card.path()));
    assert!(before.diff(&Snapshot::take(card.path())).is_empty(), "the second export");
}

/// Artwork lies below the name in the list. Only where capitals count does Pegasus need the name
/// on the drive.
#[test]
fn a_list_in_other_capitals_is_respelled_only_where_the_drive_tells_them_apart() {
    let home = tempdir().unwrap();
    library(home.path());
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    let card = tempdir().unwrap();
    let old = "collection: Super Nintendo\ngame: Loose Game\nfile: LOOSE game.sfc\n";
    tree(card.path(), &[(LIST, old.as_bytes())]);
    let ignores_capitals = card.path().join(LIST.to_uppercase()).exists();
    export(&vault, &request(&vault, "pegasus", card.path()));
    let list = fs::read_to_string(card.path().join(LIST)).unwrap();
    assert_eq!(list.matches("game: Loose Game\n").count(), 1, "{list}");
    assert_eq!(list.contains("file: LOOSE game.sfc\n"), ignores_capitals, "{list}");
}
