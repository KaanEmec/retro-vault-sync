//! A games folder that was copied out of some product, recognised and read as the app does it.

use crate::detect::detect;
use crate::model::{Field, MediaType, SourceLibrary};
use fixtures::write;
use std::path::Path;

const BATOCERA: &str = r#"<gameList><game id="7"><path>./Tide.sfc</path><name>Tide</name>
<gametime>90</gametime><boxart>./images/Tide.png</boxart></game></gameList>"#;

fn copy(list: &str) -> tempfile::TempDir {
    let copy = tempfile::tempdir().unwrap();
    write(copy.path(), "snes/gamelist.xml", list.as_bytes());
    write(copy.path(), "snes/images/Tide.png", b"cover");
    write(copy.path(), "snes/Tide.sfc", b"game");
    write(copy.path(), "nes/Orbit.nes", b"game");
    copy
}

fn library(chosen: &Path) -> SourceLibrary {
    let found = detect(chosen).remove(0);
    assert_eq!(found.product, "gamelists");
    crate::read::read(&found).unwrap()
}

#[test]
fn the_tags_say_how_to_read_a_copied_folder() {
    let copy = copy(BATOCERA);
    let library = library(copy.path());
    assert_eq!(library.systems.len(), 2);
    let tide = &library.entries[0];
    assert_eq!(tide.key, "snes/Tide.sfc");
    assert_eq!(tide.fields[&Field::PlayTime], "90");
    assert_eq!(tide.media[0].kind, MediaType::Cover);
}

#[test]
fn one_console_folder_can_be_read_alone() {
    let copy = copy(BATOCERA);
    std::fs::rename(copy.path().join("nes"), copy.path().join("Holiday")).unwrap();
    let library = library(&copy.path().join("snes"));
    let folders: Vec<_> = library.systems.iter().map(|s| s.folder.as_str()).collect();
    assert_eq!((folders, library.entries.len()), (vec!["snes"], 1));
}

#[test]
fn each_family_is_known_by_its_own_tags() {
    for (tag, field) in [
        ("<playtime>90</playtime>", Field::PlayTime),
        ("<timeplayed>90</timeplayed>", Field::PlayTime),
        ("<governor>x</governor><core>90</core>", Field::Core),
        ("<sortname>90</sortname>", Field::SortTitle),
    ] {
        let list = format!("<gameList><game><path>./Tide.sfc</path>{tag}</game></gameList>");
        let copy = copy(&list);
        assert_eq!(library(copy.path()).entries[0].fields[&field], "90", "{tag}");
    }
}
