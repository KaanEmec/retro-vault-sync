//! A card for several launchers: which one is read or proposed, and that the others are named.

use super::shapes::check;
use super::*;
use crate::destinations::{Destination, inspect_destination};
use crate::error::OtherLibrary;
use crate::export::plan_export;
use crate::import::Library;
use crate::library::library_summary;
use crate::review::{undo_import, undo_import_preview};
use crate::tests::copying::everything;
use fixtures::write;

/// ES-DE with the three games of [`library`], beside MinUI with one. ES-DE keeps its games in a
/// folder that MinUI doesn't read.
fn both(card: &Path) {
    library(card);
    std::fs::rename(card.join("ROMs"), card.join("Games")).unwrap();
    games_of_es_de(card, &card.join("Games"));
    write(card, ".system/rg35xx/paks/note.txt", b"");
    write(card, "Roms/Game Boy (GB)/Tide (World).gb", &rom::gb(7));
}

fn games_of_es_de(card: &Path, folder: &Path) {
    let folder = folder.display();
    let settings =
        format!("<?xml version=\"1.0\"?>\n<string name=\"ROMDirectory\" value=\"{folder}\" />\n");
    write(card, "ES-DE/settings/es_settings.xml", settings.as_bytes());
}

fn playnite(folder: &Path) {
    write(folder, "library/database.json", b"");
    write(folder, "library/games.db", b"");
}

fn reading(card: &Path, product: &str) -> ScanRequest {
    let library = Library { product: product.into(), root: card.into() };
    ScanRequest { library: Some(library), ..request(card) }
}

fn names(others: &[OtherLibrary]) -> Vec<&str> {
    others.iter().map(|other| other.name.as_str()).collect()
}

fn games(desk: &Desk) -> u64 {
    library_summary(&desk.app).unwrap().games
}

#[test]
fn a_card_with_two_launchers_names_the_other_one_and_reads_the_chosen_one() {
    let desk = Desk::new();
    let card = desk.path("card");
    both(&card);
    let plan = desk.scan("card");
    assert_eq!((&*plan.source.origin.product, plan.new_games), ("minui", 1));
    assert_eq!(names(&plan.source.others), ["ES-DE"]);
    let other = &plan.source.others[0];
    assert!(other.can_read && other.root == card && other.place.is_none(), "{other:?}");
    check("OtherLibrary", other);

    let plan = scan_source(&desk.app, reading(&card, "es-de")).unwrap();
    assert_eq!((&*plan.source.origin.product, plan.new_games), ("es-de", 3));
    assert_eq!(names(&plan.source.others), ["MinUI"]);

    // The other card in the reader has no ES-DE, and MinUI can be read instead.
    std::fs::remove_dir_all(card.join("ES-DE")).unwrap();
    let error = scan_source(&desk.app, reading(&card, "es-de")).unwrap_err();
    assert_eq!((error.kind, names(&error.others)), ("source_changed", vec!["MinUI"]));
    assert!(error.others[0].place.is_none(), "{error:?}");
    assert!(error.message.starts_with("ES-DE is no longer in"), "{error:?}");
    assert!(desk.scan("card").source.others.is_empty());
}

#[test]
fn launchers_in_folders_of_their_own_are_named_with_their_folder() {
    let desk = Desk::new();
    library(&desk.path("shelf/Computer"));
    write(&desk.path("shelf/Handheld"), ".system/rg35xx/paks/note.txt", b"");
    write(&desk.path("shelf/Handheld"), "Roms/Game Boy (GB)/Tide (World).gb", &rom::gb(7));
    let plan = desk.scan("shelf");
    let others = &plan.source.others;
    assert_eq!((names(others), others[0].place.as_deref()), (vec!["MinUI"], Some("Handheld")));
    let library = Library { product: "minui".into(), root: others[0].root.clone() };
    let request = ScanRequest { library: Some(library), ..request(&desk.path("shelf")) };
    let plan = scan_source(&desk.app, request).unwrap();
    assert_eq!((plan.new_games, plan.source.others[0].place.as_deref()), (1, Some("Computer")));
}

#[test]
fn a_launcher_that_cannot_be_read_is_named_and_the_readable_one_is_read() {
    let signs: [(&str, &[&str]); 2] = [
        ("RetroArch", &["retroarch.cfg", "playlists/Orbit.lpl"]),
        ("Playnite", &["library/database.json", "library/games.db"]),
    ];
    for (name, files) in signs {
        let desk = Desk::new();
        library(&desk.path("card"));
        for file in files {
            write(&desk.path("card"), file, b"");
        }
        let plan = desk.scan("card");
        let read = (&*plan.source.origin.product, plan.source.support, plan.new_games);
        assert_eq!(read, ("es-de", "full", 3), "{name}");
        assert_eq!(names(&plan.source.others), [name]);
        assert!(!plan.source.others[0].can_read);
    }
}

#[test]
fn a_launcher_alone_that_cannot_be_read_is_the_same_at_every_import() {
    let desk = Desk::new();
    let card = desk.path("card");
    playnite(&card);
    write(&card, "gb/Tide (World).gb", &rom::gb(7));
    let read = || {
        let source = desk.scan("card").source;
        (source.origin.product_name, source.support, source.others.len())
    };
    let first = read();
    assert_eq!(first, ("Playnite".into(), "games_only", 0));
    is_done(&desk.import("card", Some("vault")));
    assert_eq!(read(), first);
}

#[test]
fn a_problem_with_one_launcher_leaves_the_way_to_the_other() {
    let desk = Desk::new();
    let card = desk.path("card");
    both(&card);
    games_of_es_de(&card, Path::new("/invented/place/of/games"));
    let error = scan_source(&desk.app, reading(&card, "es-de")).unwrap_err();
    assert_eq!((error.kind, names(&error.others)), ("source_folder_missing", vec!["MinUI"]));
}

#[test]
fn the_chosen_launcher_is_kept_for_the_next_import_and_undo_takes_back_only_its_games() {
    let desk = Desk::new();
    let card = desk.path("card");
    both(&card);
    let import = |product: &str, new_vault: Option<&str>| {
        let plan = scan_source(&desk.app, reading(&card, product)).unwrap();
        let new_vault_path = new_vault.map(|name| desk.path(name));
        let choices = ImportChoices { new_vault_path, ..plan.choices };
        let done = desk.finished(start_import(&desk.app, plan.scan_id, choices).unwrap().id);
        is_done(&done);
        done.id
    };
    import("es-de", Some("vault"));
    assert_eq!(games(&desk), 3);
    let again = desk.scan("card");
    assert_eq!((&*again.source.origin.product, again.existing_games), ("es-de", 3));
    assert_eq!(names(&again.source.others), ["MinUI"]);

    let second = import("minui", None);
    assert_eq!(games(&desk), 4);
    assert_eq!(desk.scan("card").source.origin.product, "minui");
    let preview = undo_import_preview(&desk.app, second).unwrap();
    undo_import(&desk.app, preview).unwrap();
    assert_eq!(games(&desk), 3);
    let again = desk.scan("card");
    assert_eq!((&*again.source.origin.product, again.new_games), ("minui", 1));
}

#[test]
fn an_export_names_the_other_launchers_of_the_card() {
    let desk = Desk::with_games();
    let seen =
        |name: &str| -> Destination { inspect_destination(&desk.app, desk.path(name)).unwrap() };
    both(&desk.path("card"));
    let detected = seen("card").detected.unwrap();
    assert_eq!(
        (detected.target_id.as_deref(), names(&detected.others)),
        (Some("minui"), vec!["ES-DE"])
    );
    check("Detected", &detected);

    // Playnite can't be written, but ES-DE beside it can.
    let shelf = desk.path("shelf");
    library(&shelf);
    games_of_es_de(&shelf, &shelf.join("ROMs"));
    playnite(&shelf);
    let place = seen("shelf");
    let detected = place.detected.unwrap();
    assert_eq!((&*detected.name, names(&detected.others)), ("ES-DE", vec!["Playnite"]));
    assert_eq!(place.problem, None);

    // ES-DE in a folder of its own doesn't make the shelf around it a place for an export.
    let computer = desk.path("other/Computer");
    playnite(&desk.path("other"));
    library(&computer);
    games_of_es_de(&computer, &computer.join("ROMs"));
    let place = seen("other");
    assert_eq!((place.problem, place.detected.is_none()), (Some("unsupported"), true));

    let single = desk.path("single");
    library(&single);
    games_of_es_de(&single, &single.join("ROMs"));
    assert!(seen("single").detected.unwrap().others.is_empty());
    std::fs::create_dir(desk.path("empty")).unwrap();
    assert!(seen("empty").detected.is_none());
}

#[test]
fn a_target_that_the_person_picks_is_recognised_behind_the_proposed_one() {
    let desk = Desk::with_games();
    let card = desk.path("card");
    write(&card, ".system/rg35xx/paks/note.txt", b"");
    write(&card, ".tmp_update/onionVersion/version.txt", b"0.0.7\n");
    write(&card, "Roms/GB/note.txt", b"");
    let detected = inspect_destination(&desk.app, card).unwrap().detected.unwrap();
    assert_eq!(
        (detected.target_id.as_deref(), names(&detected.others)),
        (Some("minui"), vec!["Onion"])
    );
    let plan = plan_export(&desk.app, everything(&desk, "onion", "card")).unwrap();
    let notices = serde_json::to_string(&plan.notices).unwrap();
    assert!(notices.contains("0.0.7"), "{notices}");
}

#[test]
fn recalbox_with_its_own_emulationstation_can_be_imported() {
    let desk = Desk::new();
    let card = desk.path("card");
    write(&card, "system/recalbox.conf", b"");
    write(&card, "system/.emulationstation/es_systems.cfg", b"<systemList/>");
    write(&card, "roms/snes/Orbit.sfc", &rom::gb(7));
    let plan = desk.scan("card");
    assert_eq!((&*plan.source.origin.product, plan.new_games), ("recalbox", 1));
    assert!(plan.source.others.is_empty());
}
