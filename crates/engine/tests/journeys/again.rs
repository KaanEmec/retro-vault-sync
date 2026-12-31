//! The same journey a second time, on cards that people have used in the meantime.

use crate::support::*;
use crate::there_and_back::library;
use engine::catalog::edits::Edit;
use engine::catalog::questions::{Proposal, QuestionState};
use engine::catalog::releases::NewMedia;
use engine::export::report::Renamed;
use engine::import::{Choices, Overwrite, Rule};
use engine::vault::Vault;
use fixtures::{Snapshot, png, rom, tree, write};
use formats::model::{Field, MediaType};
use std::fs;
use std::path::Path;
use tempfile::{TempDir, tempdir};

const TARGETS: [&str; 8] = [
    "es-de-linux",
    "retroarch-linux",
    "batocera",
    "onion",
    "minui",
    "muos",
    "attract-mode",
    "attract-mode-plus",
];

pub fn filled() -> (TempDir, Vault) {
    let home = tempdir().unwrap();
    library(home.path());
    let (dir, vault) = new_vault();
    let source = read(home.path(), Some(&home.path().join("Alternates")));
    import(&vault, &source);
    let first = games(&vault).len();
    let again = import(&vault, &source);
    let brought = (again.games_added, again.files_written, again.questions);
    assert_eq!(brought, (0, 0, 0), "a second import has nothing to add");
    assert_eq!(games(&vault).len(), first);
    (dir, vault)
}

#[test]
fn a_second_export_writes_nothing_and_a_second_import_adds_nothing() {
    let (_dir, vault) = filled();
    for target in TARGETS {
        let card = tempdir().unwrap();
        let request = request(&vault, target, card.path());
        assert!(export(&vault, &request).files_written > 0);
        let before = Snapshot::take(card.path());
        let second = export(&vault, &request);
        assert_eq!((second.files_written, second.files_updated), (0, 0), "{target}");
        fs::remove_dir_all(card.path().join(".retro-vault-sync")).unwrap();
        let mut changed = before.diff(&Snapshot::take(card.path()));
        changed.removed.retain(|path| !path.starts_with(".retro-vault-sync/"));
        assert!(changed.is_empty(), "{target}: {changed:?}");
    }
}

#[test]
fn a_card_that_the_app_wrote_brings_no_game_twice_into_the_same_vault() {
    let (_dir, vault) = filled();
    let known = games(&vault).len();
    let had: Vec<_> = games(&vault).iter().map(shown).collect();
    for target in TARGETS {
        let card = tempdir().unwrap();
        match target {
            "onion" => write(card.path(), ".tmp_update/onionVersion/version.txt", b"4.3"),
            "minui" => write(card.path(), ".system/rg35xx/paks/note.txt", b""),
            _ => {}
        }
        export(&vault, &request(&vault, target, card.path()));
        let report = import(&vault, &read(card.path(), None));
        assert_eq!(report.games_added, 0, "{target}");
        assert_eq!(games(&vault).len(), known, "{target}");
        let open = vault.catalog.questions(QuestionState::Open).unwrap();
        assert_eq!(open, [], "{target}");
        let now: Vec<_> = games(&vault).iter().map(shown).collect();
        assert_eq!(now, had, "{target}");
    }
}

/// The card shows a rounded rating, a whole date and a smaller cover, and the vault has moved on.
/// Only what a person changed on the card is news.
#[test]
fn a_card_of_the_app_asks_only_about_what_was_changed_on_it() {
    let (_dir, vault) = filled();
    let orbit = game(&vault, "Orbit").id;
    let rate = |rating: &str| {
        vault.catalog.edit(&[orbit], Field::Rating, &Edit::Set(rating.into())).unwrap();
    };
    rate("0.73");
    let card = tempdir().unwrap();
    export(&vault, &request(&vault, "es-de-linux", card.path()));
    let asking = Overwrite { all: Rule::Ask, ..Overwrite::default() };
    let asking = Choices { overwrite: asking, ..Choices::default() };
    let ask = || {
        import_with(&vault, &read(card.path(), None), &asking);
        let open = vault.catalog.questions(QuestionState::Open).unwrap();
        open.into_iter().map(|question| (question.release, question.proposal)).collect::<Vec<_>>()
    };
    assert_eq!(ask(), []);
    let rating = game(&vault, "Orbit").fields[&Field::Rating].clone();
    assert!(rating.is_personal() && rating.edited.as_deref() == Some("0.73"), "{rating:?}");

    let list = card.path().join("ES-DE/gamelists/gba/gamelist.xml");
    let text = fs::read_to_string(&list).unwrap();
    let changed = text.replace("<name>Orbit</name>", "<name>Orbit Gold</name>");
    assert_ne!(changed, text);
    fs::write(&list, changed).unwrap();
    let covers = card.path().join("ES-DE/downloaded_media/gba/covers");
    let mut covers = fs::read_dir(covers).unwrap().map(|entry| entry.unwrap().path());
    let cover = covers.find(|path| path.is_file()).unwrap();
    fs::write(&cover, png(120, 120, [9, 9, 9])).unwrap();
    let asked = ask();
    let [(Some(a), title), (Some(b), picture)] = &asked[..] else { panic!("{asked:?}") };
    assert_eq!((*a, *b), (orbit, orbit));
    assert!(
        matches!(title, Proposal::Field { field: Field::Title, value, .. } if value == "Orbit Gold")
    );
    assert!(matches!(picture, Proposal::Media(NewMedia { kind: MediaType::Cover, .. })));
}

type Files = &'static [(&'static str, &'static [u8])];

/// The person's own games, saves, pictures and notes, by target.
const FOREIGN: [(&str, Files); 4] = [
    (
        "es-de-linux",
        &[
            ("ROMs/gba/Tide Pool.gba", b"mine"),
            ("ROMs/gba/Tide Pool.srm", b"a save"),
            ("ROMs/psx/notes.txt", b"which disc was it"),
            ("ES-DE/downloaded_media/gba/covers/Tide Pool.png", b"my picture"),
            ("ES-DE/settings/es_settings.xml", b"<string name=\"ThemeSet\" value=\"mine\" />"),
            ("saves/gba/Orbit (World) (Rev 1).srm", b"another save"),
        ],
    ),
    (
        "batocera",
        &[
            ("roms/gba/Tide Pool.gba", b"mine"),
            ("roms/gba/images/Tide Pool-image.png", b"my picture"),
            ("saves/gba/Orbit (World) (Rev 1).srm", b"a save"),
            ("system/batocera.conf", b"global.shaderset=none\n"),
        ],
    ),
    (
        "onion",
        &[
            ("Roms/GBA/Tide Pool.gba", b"mine"),
            ("Roms/GBA/Imgs/Tide Pool.png", b"my picture"),
            ("Saves/CurrentProfile/saves/gpSP/Orbit.srm", b"a save"),
        ],
    ),
    (
        "muos",
        &[
            ("ROMS/gba/Tide Pool.gba", b"mine"),
            ("MUOS/info/catalogue/Nintendo Game Boy Advance/box/Tide Pool.png", b"my picture"),
            ("MUOS/save/file/mGBA/Orbit.srm", b"a save"),
        ],
    ),
];

#[test]
fn an_export_never_touches_a_file_that_it_didnt_write() {
    let (_dir, vault) = filled();
    for (target, files) in FOREIGN {
        let card = tempdir().unwrap();
        tree(card.path(), files);
        let before = Snapshot::take(card.path());
        let request = request(&vault, target, card.path());
        export(&vault, &request);
        export(&vault, &request);
        let changed = before.diff(&Snapshot::take(card.path()));
        let touched = (&changed.removed, &changed.changed, &changed.touched);
        assert_eq!(touched, (&vec![], &vec![], &vec![]), "{target}");
    }
}

/// A game leaves the vault, a console isn't chosen, a title changes and a cover has another file
/// type now. What the first export wrote stays, unless the report says what took its place.
#[test]
fn files_that_are_no_longer_wanted_stay_or_the_report_names_them() {
    let (dir, vault) = filled();
    let cards: Vec<_> = TARGETS
        .into_iter()
        .map(|target| {
            let card = tempdir().unwrap();
            if target.starts_with("attract-mode") {
                // Without a layout the report says that the displays are missing.
                write(card.path(), "attract.cfg", b"display Moss\n\tlayout Moss\n");
            }
            let request = request(&vault, target, card.path());
            export(&vault, &request);
            (target, request, Snapshot::take(card.path()), card)
        })
        .collect();

    engine::manage::remove(&vault, &[game(&vault, "Océan 海").id]).unwrap();
    let orbit = game(&vault, "Orbit").id;
    vault.catalog.edit(&[orbit], Field::Title, &Edit::Set("Orbit Two".into())).unwrap();
    let cover = dir.path().join("cover.jpg");
    fs::write(&cover, fixtures::jpeg(300, 300, [0, 90, 200])).unwrap();
    engine::media::add(&vault, orbit, MediaType::Cover, &cover, &()).unwrap();
    let mut cover =
        game(&vault, "Orbit Two").media.into_iter().filter(|m| m.kind == MediaType::Cover);
    vault.catalog.choose_main_media(cover.next_back().unwrap().id, MediaType::Cover).unwrap();

    for (target, mut request, before, card) in cards {
        request.scope.systems = vec!["gba".into()];
        let report = export(&vault, &request);
        let mut gone = before.diff(&Snapshot::take(card.path())).removed;
        gone.retain(|path| !path.starts_with(".retro-vault-sync/"));
        let named: Vec<_> = report.notes.iter().map(|(path, _)| path.clone()).collect();
        assert_eq!(gone, named, "{target}");
        let texts: Vec<_> = report.notes.iter().map(|(_, text)| text.as_str()).collect();
        // The others only take one file type, or have pictures under the new title.
        match target {
            "es-de-linux" | "attract-mode" | "attract-mode-plus" => {
                assert_eq!(texts, ["Replaced by Orbit (World) (Rev 1).jpg."]);
            }
            "batocera" => assert_eq!(texts, ["Replaced by Orbit (World) (Rev 1)-thumb.jpg."]),
            _ => assert_eq!(texts, [] as [&str; 0], "{target}"),
        }
    }
}

const PLAYED: &[u8] = br#"<?xml version="1.0"?>
<!-- mine -->
<gameList>
	<game>
		<path>./Orbit (World) (Rev 1).gba</path>
		<name>orbit</name>
		<favorite>true</favorite>
		<playcount>40</playcount>
		<shelf row="2">B2</shelf>
	</game>
	<game>
		<path>./Tide Pool.gba</path>
		<name>Tide Pool</name>
		<shelf>C1</shelf>
	</game>
</gameList>
"#;

#[test]
fn a_list_that_the_launcher_filled_keeps_unknown_tags_and_games_through_two_exports() {
    let (_dir, vault) = filled();
    for (target, list) in
        [("es-de-linux", "ES-DE/gamelists/gba/gamelist.xml"), ("batocera", "roms/gba/gamelist.xml")]
    {
        let card = tempdir().unwrap();
        write(card.path(), list, PLAYED);
        let request = request(&vault, target, card.path());
        for _ in 0..2 {
            export(&vault, &request);
            let text = fs::read_to_string(card.path().join(list)).unwrap();
            for kept in [
                "<!-- mine -->",
                "<shelf row=\"2\">B2</shelf>",
                "<name>Tide Pool</name>\n\t\t<shelf>C1</shelf>",
                "<name>Orbit</name>",
                "<favorite>true</favorite>",
            ] {
                assert_eq!(text.matches(kept).count(), 1, "{target}: {kept}\n{text}");
            }
        }
    }
}

#[test]
fn games_with_one_file_name_arrive_side_by_side_with_their_own_titles_and_covers() {
    let home = tempdir().unwrap();
    let list = br#"<gameList>
        <game><path>./Sea/Flight.gba</path><name>Sea Flight</name></game>
        <game><path>./Land/Flight.gba</path><name>Land Flight</name></game>
    </gameList>"#;
    let covers = "ES-DE/downloaded_media/gba/covers";
    tree(
        home.path(),
        &[
            ("ROMs/gba/Sea/Flight.gba", &rom::gba(1)),
            ("ROMs/gba/Land/Flight.gba", &rom::gba(2)),
            ("ES-DE/gamelists/gba/gamelist.xml", list),
            ("ES-DE/settings/es_settings.xml", b""),
            (&format!("{covers}/Sea/Flight.png"), &png(10, 10, [0, 0, 200])),
            (&format!("{covers}/Land/Flight.png"), &png(10, 10, [0, 200, 0])),
        ],
    );
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    let renamed = [Renamed { from: "Flight.gba".into(), to: "Flight (2).gba".into() }];
    // TrimUI looks into folders, and has one folder for the pictures of a console all the same.
    for target in TARGETS.into_iter().chain(["knulli", "trimui"]) {
        let card = tempdir().unwrap();
        match target {
            "knulli" => write(card.path(), "system/knulli.conf", b""),
            "trimui" => write(card.path(), "Emus/note.txt", b""),
            _ => {}
        }
        let report = export(&vault, &request(&vault, target, card.path()));
        assert_eq!((report.games, &report.skipped[..]), (2, &[][..]), "{target}");
        assert_eq!(report.renamed, renamed, "{target}");
        let names = files(card.path());
        assert!(names.contains(&"Flight.gba".into()) && names.contains(&"Flight (2).gba".into()));
        if ["retroarch-linux", "minui"].contains(&target) {
            continue;
        }
        if target == "onion" {
            write(card.path(), ".tmp_update/onionVersion/version.txt", b"4.3");
        }
        let (_dir, back) = new_vault();
        import(&back, &read(card.path(), None));
        for (title, shows) in [("Sea Flight", [0, 0, 200]), ("Land Flight", [0, 200, 0])] {
            let bytes = content(&game(&vault, title));
            let game = games(&back).into_iter().find(|game| content(game) == bytes).unwrap();
            assert_eq!(pictures(&back, &game)[&MediaType::Cover], [shows], "{target}: {title}");
            if target != "trimui" {
                assert_eq!(game.title(), title, "{target}");
            }
        }
    }
}

/// Emulators know an arcade set by its file name. Titles go into lists, and characters that a
/// card can't hold only matter for files.
#[test]
fn a_new_title_never_renames_an_arcade_set_and_names_that_differ_in_case_both_arrive() {
    let home = tempdir().unwrap();
    let set = fixtures::zip(&[("orbitk.1", b"program"), ("orbitk.2", b"pictures")]);
    tree(
        home.path(),
        &[
            ("ROMs/arcade/orbitk.zip", &set),
            ("ROMs/gba/Sea/Drift.gba", &rom::gba(1)),
            ("ROMs/gba/Land/DRIFT.gba", &rom::gba(2)),
            ("ES-DE/settings/es_settings.xml", b""),
        ],
    );
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    let set = games(&vault).into_iter().find(|game| game.system == "arcade").unwrap().id;
    vault.catalog.edit(&[set], Field::Title, &Edit::Set("Orbit: King?".into())).unwrap();
    // MinUI has no arcade.
    for target in TARGETS.into_iter().filter(|target| *target != "minui") {
        let card = tempdir().unwrap();
        let report = export(&vault, &request(&vault, target, card.path()));
        assert_eq!((report.games, &report.skipped[..]), (3, &[][..]), "{target}");
        let names = files(card.path());
        assert_eq!(names.iter().filter(|name| *name == "orbitk.zip").count(), 1, "{target}");
        let mut drifts: Vec<_> = names.iter().filter(|name| name.ends_with(".gba")).collect();
        drifts.sort_by_key(|name| name.to_lowercase());
        assert_eq!(drifts.len(), 2, "{target}");
        assert_ne!(drifts[0].to_lowercase(), drifts[1].to_lowercase(), "{target}");
    }
}

fn files(folder: &Path) -> Vec<String> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        if entry.path().is_dir() {
            names.extend(files(&entry.path()));
        } else {
            names.push(entry.file_name().into_string().unwrap());
        }
    }
    names.sort();
    names
}

/// On Windows and macOS `GBA.cfg` and `gba.cfg` are one file. Elsewhere the console is still the
/// person's, and only a game that is spelled in another way would be another one.
#[test]
fn attract_mode_keeps_the_names_that_a_person_wrote_in_capitals() {
    let (_dir, vault) = filled();
    let card = tempdir().unwrap();
    let theirs: Files = &[
        ("attract.cfg", b"display GBA\n\tlayout Moss\n\tromlist GBA\n"),
        ("romlists/GBA.txt", b"#Name;Title;Emulator\nOrbit (World) (Rev 1);My Orbit;GBA;;1998\n"),
        ("romlists/GBA.tag", b"Orbit (World) (Rev 1);GBA\n"),
        ("emulators/GBA.cfg", b"executable mgba\nrompath roms/gba\nromext .gba\n"),
    ];
    tree(card.path(), theirs);
    let mut request = request(&vault, "attract-mode", card.path());
    request.scope.systems = vec!["gba".into()];
    export(&vault, &request);
    let names = |folder: &str| files(&card.path().join(folder));
    assert_eq!(names("romlists"), ["GBA.tag", "GBA.txt"]);
    assert_eq!(names("emulators"), ["GBA.cfg"]);
    let text = |path: &str| fs::read_to_string(card.path().join(path)).unwrap();
    assert_eq!(text("romlists/GBA.txt").matches("Orbit (World) (Rev 1);").count(), 1);
    assert_eq!(text("attract.cfg"), "display GBA\n\tlayout Moss\n\tromlist GBA\n");
}
