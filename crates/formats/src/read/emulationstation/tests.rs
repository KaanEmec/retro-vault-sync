use crate::detect::Found;
use crate::model::{Field, MediaType, SourceEntry, SourceLibrary};
use crate::read::{ReadError, read};
use fixtures::{Snapshot, tree, write};
use std::path::Path;
use tempfile::TempDir;

mod batocera_family_read;
mod copied_lists_read;
mod recalbox_read;
mod retropie_family_read;

fn library(product: &str, root: &Path) -> SourceLibrary {
    let found = Found { product: product.into(), root: root.into(), ..Found::default() };
    read(&found).expect("a readable library")
}

fn card(files: &[(&str, &str)]) -> TempDir {
    let card = tempfile::tempdir().unwrap();
    for (path, text) in files {
        write(card.path(), path, text.as_bytes());
    }
    card
}

fn games(list: &str) -> String {
    format!("<?xml version=\"1.0\"?>\n<gameList>{list}</gameList>\n")
}

fn game(path: &str, rest: &str) -> String {
    format!("<game><path>{path}</path>{rest}</game>")
}

fn field(game: &SourceEntry, field: Field) -> Option<&str> {
    game.fields.get(&field).map(String::as_str)
}

fn extra(game: &SourceEntry, name: &str) -> Option<String> {
    game.extra.iter().find(|(n, _)| n == name).map(|(_, value)| value.clone())
}

/// Kind, path below `root` and whether the kind is a guess.
fn media(game: &SourceEntry, root: &Path) -> Vec<(MediaType, String, bool)> {
    let below = |path: &Path| {
        path.strip_prefix(root).unwrap().to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/")
    };
    game.media.iter().map(|m| (m.kind, below(&m.path), m.guessed)).collect()
}

fn keys(library: &SourceLibrary) -> Vec<&str> {
    library.entries.iter().map(|e| e.key.as_str()).collect()
}

fn noted<'a>(library: &'a SourceLibrary, code: &str) -> Vec<&'a str> {
    let notes = library.notes.iter().filter(|n| n.code == code);
    notes.map(|n| n.text.as_str()).collect()
}

#[test]
fn a_missing_folder_is_an_error() {
    let found = Found { product: "arkos".into(), root: "/no/such/card".into(), ..Found::default() };
    assert!(matches!(read(&found), Err(ReadError::Unreadable { .. })));
}

#[test]
fn reading_changes_nothing() {
    let card = card(&[
        ("psx/a.chd", "x"),
        ("psx/gamelist.xml", &games(&game("./a.chd", "<name>A</name>"))),
    ]);
    let before = Snapshot::take(card.path());
    library("arkos", card.path());
    assert!(before.diff(&Snapshot::take(card.path())).is_empty());
}

#[test]
fn a_broken_list_is_reported_and_the_console_is_still_listed() {
    let card = card(&[("psx/a.chd", "x"), ("psx/gamelist.xml", "<gameList><game>")]);
    let found = library("arkos", card.path());
    assert_eq!(found.systems[0].system.as_deref(), Some("psx"));
    assert!(found.entries.is_empty());
    assert_eq!(noted(&found, "broken-list").len(), 1);
}

#[test]
fn a_list_cannot_name_files_outside_the_library() {
    let outer = card(&[("secret.png", "x"), ("secret.chd", "x"), ("card/psx/a.chd", "x")]);
    let root = outer.path().join("card");
    let outside = outer.path().join("secret.png");
    let list = games(&format!(
        "{}{}",
        game(
            "./a.chd",
            &format!("<image>../../secret.png</image><video>{}</video>", outside.display())
        ),
        game("../../secret.chd", "")
    ));
    write(&root, "psx/gamelist.xml", list.as_bytes());
    let found = library("arkos", &root);
    assert_eq!(keys(&found), ["psx/a.chd"]);
    assert!(found.entries[0].media.is_empty());
    assert_eq!(noted(&found, "entry-without-file").len(), 1);
    assert_eq!(noted(&found, "media-without-file").len(), 2);
}

#[test]
fn an_entry_without_its_file_is_kept_apart_with_its_details_and_picture() {
    let root = card(&[("snes/Tide.sfc", "x"), ("snes/images/Gone-image.png", "x")]);
    let gone = "<name>Gone Again</name><image>./images/Gone-image.png</image>";
    let list = games(&format!("{}{}", game("./Tide.sfc", ""), game("/roms/snes/Gone.sfc", gone)));
    write(root.path(), "snes/gamelist.xml", list.as_bytes());
    let found = library("arkos", root.path());
    assert_eq!(keys(&found), ["snes/Tide.sfc"]);
    let gone = &found.unfiled[0];
    assert_eq!(
        (gone.key.as_str(), gone.fields[&Field::Title].as_str()),
        ("snes/Gone.sfc", "Gone Again")
    );
    assert_eq!(gone.path, root.path().join("snes/Gone.sfc"));
    assert!(gone.media[0].path.ends_with("images/Gone-image.png"));
    assert_eq!(noted(&found, "entry-without-file").len(), 1);
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_library_or_in_a_circle_is_not_followed() {
    let outer = card(&[("away/a.chd", "x"), ("card/bios/x.bin", "x"), ("card/psx/b.chd", "x")]);
    let root = outer.path().join("card");
    std::os::unix::fs::symlink(outer.path().join("away"), root.join("snes")).unwrap();
    std::os::unix::fs::symlink(&root, root.join("psx/again")).unwrap();
    let list = games(&game("./b.chd", ""));
    write(&root, "psx/gamelist.xml", list.as_bytes());
    let found = library("arkos", &root);
    assert_eq!(found.systems.len(), 1);
    assert_eq!(keys(&found), ["psx/b.chd"]);
}

#[test]
fn bytes_that_are_no_list_never_stop_the_reader() {
    let card = tempfile::tempdir().unwrap();
    tree(card.path(), &[("psx/a.chd", b"x"), ("psx/gamelist.xml", &[0xff, 0x00, 0x3c])]);
    assert!(library("emuelec", card.path()).entries.is_empty());
}
