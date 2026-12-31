use super::*;
use crate::detect::detect;
use crate::model::{Field, MediaType};
use fixtures::{Snapshot, write};
use tempfile::TempDir;

/// The tree and list of `daijisho.md`, as an export leaves them.
const LIST: &str = r#"<?xml version="1.0"?>
<gameList>
  <game>
    <path>./Moss Kart (Europe).gba</path>
    <name>Moss Kart</name>
    <desc>Kart racing on a wet forest floor.</desc>
    <genre>Racing</genre>
  </game>
</gameList>
"#;

fn card(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let list = ("Daijisho-import/gba/gamelist.xml", LIST);
    let game = ("ROMs/gba/Moss Kart (Europe).gba", "game");
    for (path, text) in [list, game].iter().chain(files) {
        write(dir.path(), path, text.as_bytes());
    }
    dir
}

fn library(card: &TempDir) -> SourceLibrary {
    let before = Snapshot::take(card.path());
    let found = detect(card.path()).remove(0);
    assert_eq!((&*found.product, found.can_read), ("daijisho", true));
    let library = crate::read::read(&found).unwrap();
    assert!(before.diff(&Snapshot::take(card.path())).is_empty());
    library
}

fn entry<'a>(library: &'a SourceLibrary, key: &str) -> &'a SourceEntry {
    let found = library.entries.iter().find(|entry| entry.key == key);
    found.unwrap_or_else(|| panic!("no {key} in {:?}", library.entries))
}

fn codes(library: &SourceLibrary) -> Vec<&str> {
    library.notes.iter().map(|note| note.code.as_str()).collect()
}

#[test]
fn daijisho_fixture_comes_back_with_its_details_and_pictures() {
    let card = card(&[
        ("Daijisho-import/gba/box-art/Moss Kart (Europe).png", "cover"),
        ("Daijisho-import/gba/screenshots/Moss Kart (Europe).jpg", "shot"),
        ("Daijisho-import/gba/titles/Moss Kart (Europe).png", "title"),
    ]);
    let library = library(&card);
    assert_eq!(library.systems[0].system.as_deref(), Some("gba"));
    let game = entry(&library, "gba/Moss Kart (Europe).gba");
    let fields = [
        (Field::Title, "Moss Kart"),
        (Field::Description, "Kart racing on a wet forest floor."),
        (Field::Genre, "Racing"),
    ];
    assert_eq!(game.fields, fields.map(|(field, value)| (field, value.to_string())).into());
    let media: Vec<_> = game.media.iter().map(|media| (media.kind, media.guessed)).collect();
    let kinds = [MediaType::Cover, MediaType::Screenshot, MediaType::TitleScreen];
    assert_eq!(media, kinds.map(|kind| (kind, false)));
    assert_eq!((library.entries.len(), codes(&library)), (1, vec![]));
}

#[test]
fn daijisho_picture_finds_its_game_in_any_subfolder_and_without_a_list() {
    let card = card(&[
        ("ROMs/psx/Sea/Voyage.m3u", "Voyage/Voyage.cue"),
        ("ROMs/psx/Sea/Voyage.bin", "track"),
        ("Daijisho-import/psx/box-art/Voyage.png", "cover"),
    ]);
    let library = library(&card);
    assert_eq!(entry(&library, "psx/Sea/Voyage.m3u").media.len(), 1);
    assert_eq!((library.entries.len(), codes(&library)), (2, vec![]));
}

/// Daijisho would show the picture for both, which says nothing about whose it is.
#[test]
fn daijisho_picture_of_two_games_with_one_name_is_left_out_with_a_note() {
    let card = card(&[
        ("ROMs/gba/Hacks/Orbit.gba", "one"),
        ("ROMs/gba/Orbit.gba", "two"),
        ("Daijisho-import/gba/box-art/Orbit.png", "cover"),
    ]);
    let library = library(&card);
    assert_eq!(codes(&library), ["shared-picture"]);
    assert!(library.entries.iter().all(|entry| entry.media.is_empty()));
}

#[test]
fn daijisho_folder_with_things_left_over_names_them() {
    let card = card(&[
        ("Daijisho-import/gba/box-art/Gone.png", "cover"),
        ("Daijisho-import/gba/box-art/Moss Kart (Europe).txt", "words"),
        ("Daijisho-import/snes/box-art/Otter.png", "cover"),
    ]);
    let mut library = library(&card);
    library.notes.sort_by(|a, b| a.code.cmp(&b.code));
    assert_eq!(codes(&library), ["artwork-without-game", "list-without-folder", "not-pictures"]);
    assert!(
        library.notes[0].text.starts_with("1 picture fits no game"),
        "{}",
        library.notes[0].text
    );
}

#[test]
fn daijisho_game_that_is_gone_keeps_its_details_and_picture_for_the_vault() {
    let card = card(&[("Daijisho-import/gba/box-art/Moss Kart (Europe).png", "cover")]);
    std::fs::remove_file(card.path().join("ROMs/gba/Moss Kart (Europe).gba")).unwrap();
    let library = library(&card);
    assert_eq!(codes(&library), ["entry-without-file"]);
    assert_eq!((library.entries.len(), library.unfiled.len()), (0, 1));
    assert_eq!((library.unfiled[0].fields.len(), library.unfiled[0].media.len()), (3, 1));
}

/// Cards ignore case, and so does the warning before an export.
#[test]
fn daijisho_picture_fits_a_name_in_any_case() {
    let card = card(&[
        ("ROMs/gba/Case.gba", "one"),
        ("Daijisho-import/gba/box-art/case.png", "cover"),
        ("ROMs/gba/Tide.gba", "two"),
        ("ROMs/gba/Hacks/tide.gba", "three"),
        ("Daijisho-import/gba/box-art/Tide.png", "cover"),
    ]);
    let library = library(&card);
    assert_eq!(entry(&library, "gba/Case.gba").media.len(), 1);
    assert_eq!(codes(&library), ["shared-picture"]);
    assert_eq!(library.entries.iter().map(|entry| entry.media.len()).sum::<usize>(), 1);
}

#[test]
fn daijisho_picture_of_a_listed_game_is_unsure_when_another_file_has_its_name() {
    let card = card(&[
        ("ROMs/gba/Hacks/Moss Kart (Europe).gba", "a hack"),
        ("Daijisho-import/gba/box-art/Moss Kart (Europe).png", "cover"),
    ]);
    let library = library(&card);
    assert_eq!(codes(&library), ["shared-picture"]);
    assert!(library.entries.iter().all(|entry| entry.media.is_empty()));
}

/// An export puts the discs into a folder with the name of their playlist.
#[test]
fn daijisho_disc_beside_its_playlist_is_no_other_game_of_that_name() {
    let list = LIST.replace("Moss Kart (Europe).gba", "Voyage.m3u");
    for list in [&*list, "<gameList></gameList>"] {
        let card = card(&[
            ("Daijisho-import/psx/gamelist.xml", list),
            ("ROMs/psx/Voyage.m3u", "Voyage/Voyage.chd"),
            ("ROMs/psx/Voyage/Voyage.chd", "disc"),
            ("Daijisho-import/psx/box-art/Voyage.png", "cover"),
        ]);
        let library = library(&card);
        assert_eq!(entry(&library, "psx/Voyage.m3u").media.len(), 1);
        assert_eq!((library.entries.len(), codes(&library)), (2, vec![]));
    }
}

/// The files of a disc can have its name, and a sheet names them. Any other file is another game.
#[test]
fn daijisho_picture_of_a_cue_sheet_is_unsure_when_another_game_has_its_name() {
    let sheet = "FILE \"Tide/Tide.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n";
    let own = [
        ("ROMs/psx/Tide.cue", sheet),
        ("ROMs/psx/Tide/Tide.bin", "track"),
        ("Daijisho-import/psx/box-art/Tide.png", "cover"),
    ];
    let library_of_one = library(&card(&own));
    assert_eq!(entry(&library_of_one, "psx/Tide.cue").media.len(), 1);
    assert_eq!((library_of_one.entries.len(), codes(&library_of_one)), (2, vec![]));

    let other = [&own[..], &[("ROMs/psx/Tide/Tide.chd", "another game")]].concat();
    let library = library(&card(&other));
    assert_eq!(codes(&library), ["shared-picture"]);
    assert!(library.entries.iter().all(|entry| entry.media.is_empty()));
}

/// Another launcher's list can have ratings, players and dates, which are missing in ours.
#[test]
fn daijisho_names_a_list_beside_the_games_that_it_did_not_read() {
    let card = card(&[("ROMs/gba/gamelist.xml", LIST), ("ROMs/snes/gamelist.xml", LIST)]);
    let library = library(&card);
    let lists = ["gba", "snes"]
        .map(|console| Some(card.path().join("ROMs").join(console).join("gamelist.xml")));
    assert_eq!(codes(&library), ["other-list", "other-list"]);
    assert_eq!(library.notes.iter().map(|note| note.path.clone()).collect::<Vec<_>>(), lists);
    assert_eq!(library.entries.len(), 1);
}

/// Its tags are for the emulator, which reads them from the file itself.
#[test]
fn daijisho_player_template_is_a_file_like_any_other() {
    let list = LIST.replace("Moss Kart (Europe).gba", "Tide.dpt");
    let text = "# Daijishou Player Template\n[vita_game_id] PCSX99999\n...\n";
    let card =
        card(&[("Daijisho-import/psvita/gamelist.xml", &list), ("ROMs/psvita/Tide.dpt", text)]);
    let library = library(&card);
    let game = entry(&library, "psvita/Tide.dpt");
    assert_eq!((game.fields.len(), &game.extra[..]), (3, &[][..]));
}
