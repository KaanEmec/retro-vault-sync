//! Attract-Mode and Attract-Mode Plus. What the program makes of the files is in `crate::attract`.

use super::*;
use crate::attract::values;
use std::path::Path;

const ROOT: Option<&str> = Some("/home/ada/.attract");
const COMMAND: Option<&str> = Some("/usr/bin/retroarch -L {core} {file}");
const ROM: &[u8] = b"the exported game";
const SETTINGS: &str =
    "display\tArcade\n\tlayout               Moss\n\tromlist              mame\n";

fn export(
    card: &mut Card,
    id: &str,
    root: Option<&str>,
    command: Option<&str>,
    games: &[ExportGame],
) -> Result<Rendered, WriteError> {
    let run = |card: &Card| {
        let read = |path: &str| card.0.get(path).cloned();
        rendered(card, &read, id, root, command, games)
    };
    let rendered = run(card)?;
    card.0.extend(rendered.files.iter().cloned());
    assert_eq!(run(card)?.files, rendered.files, "{id}: second time");
    Ok(rendered)
}

fn rendered(
    card: &Card,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    id: &str,
    root: Option<&str>,
    command: Option<&str>,
    games: &[ExportGame],
) -> Result<Rendered, WriteError> {
    let files = |folder: &str| {
        let names = card.0.keys().filter_map(|path| path.strip_prefix(folder)?.strip_prefix('/'));
        names.filter(|name| !name.contains('/')).map(str::to_string).collect()
    };
    // What the export puts there is `ROM` in each of these tests.
    let same = |_: &str, there: &str| card.0.get(there).is_some_and(|there| there == ROM);
    render(
        target(id),
        root,
        command,
        games,
        &Choices::default(),
        &Destination { root: Path::new(""), read, files: &files, same: &same, is_ours: &|_| false },
    )
}

fn otter() -> ExportGame {
    let fields = [
        (Field::Title, "Star Otter; Again"),
        (Field::ReleaseDate, "1993-05"),
        (Field::Publisher, "Fable Soft"),
        (Field::Players, "1-2"),
        (Field::Favorite, "true"),
        (Field::Description, "An otter.\nIn space."),
    ];
    game("attract-mode", "snes", "Star Otter (USA).sfc", &fields)
}

#[test]
fn attract_gets_a_list_an_emulator_a_favourite_a_description_and_a_display() {
    let mut card = Card::with(&[("attract.cfg", SETTINGS)]);
    let rendered = export(&mut card, "attract-mode", ROOT, COMMAND, &[otter()]).unwrap();
    assert_eq!(codes(&rendered), [""; 0]);
    let list = card.text("romlists/snes.txt");
    assert_eq!(
        list.lines().nth(1).unwrap(),
        "Star Otter (USA);\"Star Otter; Again\";snes;;1993;Fable Soft;;2;;;;;;;;;;;;;;;;;"
    );
    assert_eq!(card.text("romlists/snes.tag"), "Star Otter (USA);snes\n");
    let overview = "scraper/snes/overview/Star Otter (USA).txt";
    assert_eq!(card.text(overview), "An otter.\nIn space.\n");
    assert_eq!(
        card.text("emulators/snes.cfg"),
        "executable           /usr/bin/retroarch
args                 -L snes9x \"[romfilename]\"
rompath              /home/ada/.attract/roms/snes
romext               .sfc
system               Super Nintendo
artwork    snap            /home/ada/.attract/artwork/snes/snap
artwork    wheel           /home/ada/.attract/artwork/snes/wheel
artwork    marquee         /home/ada/.attract/artwork/snes/marquee
artwork    flyer           /home/ada/.attract/artwork/snes/flyer
artwork    fanart          /home/ada/.attract/artwork/snes/fanart
"
    );
    let settings = card.text("attract.cfg");
    assert!(settings.starts_with(SETTINGS) && settings.contains("\tromlist              snes\n"));
}

#[test]
fn attract_plus_gets_its_display_where_it_keeps_them() {
    let files = [("attract.cfg", SETTINGS), ("config/attract.cfg", "general\n")];
    let mut card = Card::with(&[&files[..], &[("config/displays.cfg", SETTINGS)]].concat());
    export(&mut card, "attract-mode-plus", ROOT, COMMAND, &[otter()]).unwrap();
    assert!(card.text("config/displays.cfg").contains("romlist              snes\n"));
    assert_eq!(card.text("attract.cfg"), SETTINGS);
    assert_eq!(card.text("config/attract.cfg"), "general\n");
}

#[test]
fn attract_without_settings_says_once_that_the_displays_are_missing() {
    let games = [otter(), titled("attract-mode", "gba", "Orbit.gba", "Orbit")];
    let rendered = export(&mut Card::default(), "attract-mode", ROOT, COMMAND, &games).unwrap();
    assert_eq!(codes(&rendered), ["display-missing"]);
    assert!(!paths(&rendered).iter().any(|path| path.contains("attract.cfg")));
}

#[test]
fn attract_on_windows_gets_its_own_kind_of_path() {
    let mut card = Card::default();
    let command = Some(r#""C:\RetroArch-Win64\retroarch.exe" -L {core} {file}"#);
    export(&mut card, "attract-mode", Some(r"D:\Attract"), command, &[otter()]).unwrap();
    let emulator = card.text("emulators/snes.cfg");
    assert!(emulator.contains(r"executable           C:\RetroArch-Win64\retroarch.exe"));
    assert!(emulator.contains("rompath              D:\\Attract\\roms\\snes\n"));
}

#[test]
fn attract_asks_for_a_command_only_when_an_emulator_file_is_missing() {
    let missing = export(&mut Card::default(), "attract-mode", ROOT, None, &[otter()]);
    assert!(matches!(missing, Err(WriteError::LaunchCommand { why: None, .. })));
    let mut card = Card::with(&[("emulators/snes.cfg", "executable           snes9x\n")]);
    export(&mut card, "attract-mode", ROOT, None, &[otter()]).unwrap();
    assert!(card.text("emulators/snes.cfg").starts_with("executable           snes9x\nrompath "));
    let split = export(&mut card, "attract-mode", Some("/home/a;b"), None, &[otter()]);
    assert!(matches!(split, Err(WriteError::DeviceRoot { why: Some(_), .. })));
}

#[test]
fn attract_games_that_the_program_would_mix_up_or_skip_are_named() {
    let same = |entry| titled("attract-mode", "snes", entry, entry);
    let mut hidden = same("Moss.sfc");
    hidden.fields.insert(Field::Hidden, "true".into());
    let disc = game("attract-mode", "snes", "Orbit (Disc 1).cue", &[(Field::Hidden, "true")]);
    let games = [same("Orbit.smc7"), same("Orbit.sfc"), same("#1.sfc"), hidden, disc];
    let mut card = Card::with(&[("attract.cfg", SETTINGS)]);
    let rendered = export(&mut card, "attract-mode", ROOT, COMMAND, &games).unwrap();
    let list = card.text("romlists/snes.txt").lines().map(values);
    let listed: Vec<String> = list.filter_map(|line| line.get(1).cloned()).collect();
    assert_eq!(listed, ["Moss.sfc", "Orbit.sfc"]);
    assert_eq!(codes(&rendered), ["not-started", "not-started"]);
}

#[test]
fn attract_a_list_that_is_no_text_stays_as_it_is() {
    let mut card = Card::with(&[("attract.cfg", SETTINGS)]);
    card.0.insert("romlists/snes.txt".into(), b"orbit;\xff;snes\n".to_vec());
    let rendered = export(&mut card, "attract-mode", ROOT, COMMAND, &[otter()]).unwrap();
    assert_eq!(rendered.unreadable, ["romlists/snes.txt"]);
    assert_eq!(paths(&rendered), [""; 0]);
}

#[test]
fn attract_shows_the_year_and_the_most_players_of_what_the_vault_has() {
    let shown = |field, value| {
        let game = game("attract-mode", "snes", "Orbit.sfc", &[(field, value)]);
        kept(target("attract-mode"), &game, field)
    };
    assert_eq!(shown(Field::ReleaseDate, "1993-05"), Kept::As("1993".into()));
    assert_eq!(shown(Field::Players, "1-4"), Kept::Same);
    assert_eq!(shown(Field::Players, "2-4"), Kept::As("1-4".into()));
    assert_eq!(shown(Field::Title, "Orbit; Again"), Kept::Same);
    assert_eq!(shown(Field::Description, "One.\nTwo."), Kept::Same);
}

#[test]
fn attract_a_cleared_favourite_and_description_are_gone_after_the_next_export() {
    let overview = "scraper/snes/overview/Star Otter (USA).txt";
    let mut card = Card::with(&[("attract.cfg", SETTINGS)]);
    export(&mut card, "attract-mode", ROOT, COMMAND, &[otter()]).unwrap();
    let mut cleared = otter();
    cleared.fields.insert(Field::Favorite, "false".into());
    cleared.fields.insert(Field::Description, String::new());
    export(&mut card, "attract-mode", ROOT, COMMAND, &[cleared]).unwrap();
    assert_eq!(card.text("romlists/snes.tag"), "");
    assert_eq!(card.text(overview).trim(), "");
}

/// A library whose files the person wrote in capitals.
fn capitals() -> Card {
    Card::with(&[
        ("attract.cfg", "display SNES\n\tlayout Moss\n\tromlist SNES\n"),
        ("romlists/SNES.txt", "#Name;Title;Emulator\nSTAR OTTER (USA);My Otter;SNES\n"),
        ("romlists/SNES.tag", "STAR OTTER (USA)\n"),
        ("emulators/SNES.cfg", "executable snes9x\nromext .sfc\n"),
        ("scraper/SNES/overview/STAR OTTER (USA).txt", "An otter.\r\nIn space.\r\n"),
    ])
}

#[test]
fn attract_files_that_the_person_spelled_in_capitals_are_used_where_case_means_nothing() {
    let card = capitals();
    let read = |wanted: &str| {
        let mut files = card.0.iter();
        files.find(|(path, _)| path.eq_ignore_ascii_case(wanted)).map(|(_, bytes)| bytes.clone())
    };
    // The command isn't asked for either, because the emulator file is there.
    let new = rendered(&card, &read, "attract-mode", ROOT, None, &[otter()]).unwrap();
    let mut there: Vec<&str> = card.0.keys().map(String::as_str).collect();
    there.sort();
    assert_eq!(paths(&new), there);
    let text = |path: &str| {
        let file = new.files.iter().find(|(known, _)| known == path);
        String::from_utf8(file.unwrap().1.clone()).unwrap()
    };
    let list = text("romlists/SNES.txt");
    assert_eq!(list.lines().count(), 2, "{list}");
    assert!(list.contains("STAR OTTER (USA);\"Star Otter; Again\";SNES;;1993;Fable Soft;"));
    assert_eq!(text("romlists/SNES.tag"), "STAR OTTER (USA)\n");
    assert_eq!(text("attract.cfg"), card.text("attract.cfg"));
    // The line ends of a description that says the same stay, too.
    let overview = "scraper/SNES/overview/STAR OTTER (USA).txt";
    assert_eq!(text(overview), card.text(overview));
}

#[test]
fn attract_games_that_differ_only_in_case_stay_apart_where_case_counts() {
    let mut card = capitals();
    export(&mut card, "attract-mode", ROOT, COMMAND, &[otter()]).unwrap();
    // The console is the person's, but the game is another file there.
    assert_eq!(card.text("romlists/SNES.txt").lines().count(), 3);
    assert_eq!(card.text("romlists/SNES.tag"), "STAR OTTER (USA)\nStar Otter (USA);SNES\n");
    assert!(card.text("scraper/SNES/overview/Star Otter (USA).txt").starts_with("An otter."));

    let mut card = capitals();
    card.0.insert("romlists/snes.txt".into(), b"#Name\n".to_vec());
    card.0.insert("emulators/snes.cfg".into(), b"executable other\n".to_vec());
    export(&mut card, "attract-mode", ROOT, COMMAND, &[otter()]).unwrap();
    for path in ["romlists/SNES.txt", "emulators/SNES.cfg", "romlists/SNES.tag"] {
        assert_eq!(card.text(path), capitals().text(path), "{path}");
    }
    assert!(card.text("romlists/snes.txt").contains(";snes;"));
    assert_eq!(card.text("romlists/snes.tag"), "Star Otter (USA);snes\n");
    assert!(card.text("attract.cfg").contains("romlist              snes\n"));
}

#[test]
fn attract_a_game_that_the_list_has_for_another_emulator_is_named() {
    let list = "Star Otter (USA);My Otter;bsnes\nOther;Other;bsnes\n";
    let mut card = Card::with(&[("attract.cfg", SETTINGS), ("romlists/snes.txt", list)]);
    let rendered = export(&mut card, "attract-mode", ROOT, COMMAND, &[otter()]).unwrap();
    assert_eq!(codes(&rendered), ["listed-twice"]);
    let text = &rendered.notes[0].text;
    assert!(text.starts_with("1 game is in this list twice: for your emulator bsnes"), "{text}");
}

#[test]
fn attract_a_name_with_a_space_at_its_end_and_a_game_in_a_subfolder_are_named() {
    let mut card = Card::with(&[("attract.cfg", SETTINGS)]);
    let mut games = ["Orbit .sfc", "Hacks/Moss.sfc", "Sea.sfc"]
        .map(|entry| titled("attract-mode", "snes", entry, "Game"));
    games[0].fields.insert(Field::Favorite, "true".into());
    let rendered = export(&mut card, "attract-mode", ROOT, COMMAND, &games).unwrap();
    let mut notes: Vec<_> =
        rendered.notes.iter().map(|n| (n.code.as_str(), n.text.as_str())).collect();
    notes.sort();
    let subfolder = "Attract-Mode doesn't look into subfolders, so it isn't in the list.";
    let space = "Attract-Mode drops the space at the end of a name and can't find the file, so it \
                 isn't in the list.";
    assert_eq!(notes, [("not-started", subfolder), ("not-started", space)]);
    assert_eq!(card.text("romlists/snes.txt").lines().count(), 2);
    assert!(!card.0.contains_key("romlists/snes.tag"));
}

#[test]
fn attract_settings_that_are_no_text_stay_and_the_reason_is_right() {
    let mut card = Card::default();
    card.0.insert("attract.cfg".into(), b"display \xff\n\tlayout Moss\n".to_vec());
    let rendered = export(&mut card, "attract-mode", ROOT, COMMAND, &[otter()]).unwrap();
    assert_eq!(rendered.unreadable, ["attract.cfg"]);
    assert_eq!(codes(&rendered), [""; 0]);
}

#[test]
fn attract_the_question_about_the_folder_shows_one_that_fits() {
    for id in ["attract-mode", "attract-mode-plus"] {
        let error = export(&mut Card::default(), id, None, COMMAND, &[otter()]).unwrap_err();
        let WriteError::DeviceRoot { example, .. } = error else { panic!("{error}") };
        assert_eq!(example, r"/home/ada/.attract or D:\Attract");
    }
}

/// The person's own Orbit in another folder of their emulator, with its line and description.
fn orbit_of_the_person(rompath: &str) -> Card {
    let emulator = format!("executable snes9x\nrompath {rompath}\nromext .sfc\n");
    Card::with(&[
        ("attract.cfg", SETTINGS),
        ("romlists/snes.txt", "Orbit;My Own Hack;snes;;2020\n"),
        ("romlists/snes.tag", "Orbit;snes\n"),
        ("emulators/snes.cfg", &emulator),
        ("scraper/snes/overview/Orbit.txt", "My own text"),
    ])
}

fn orbit_and_moss(title: &str) -> [ExportGame; 2] {
    let details =
        [(Field::Title, title), (Field::Description, "A racer."), (Field::Favorite, "false")];
    ["Orbit.sfc", "Moss.sfc"].map(|entry| game("attract-mode", "snes", entry, &details))
}

const OF_ORBIT: [&str; 2] = ["romlists/snes.tag", "scraper/snes/overview/Orbit.txt"];

#[test]
fn attract_a_line_for_another_game_of_the_same_name_stays_and_the_report_says_so() {
    for (rompath, there) in [
        ("$HOME/.attract/mygames", "mygames/Orbit.sfc"),
        ("/home/ada/.attract/[emulator]/", "snes/Orbit.sfc"),
        ("mygames;/srv/roms", "mygames/Orbit.SFC"),
    ] {
        let old = orbit_of_the_person(rompath);
        let mut card = Card(old.0.clone());
        card.0.insert(there.into(), b"another game".to_vec());
        let rendered =
            export(&mut card, "attract-mode", ROOT, None, &orbit_and_moss("New")).unwrap();
        assert_eq!(codes(&rendered), ["kept-line"], "{rompath}");
        assert!(rendered.notes[0].text.contains("of 1 exported games there stay"));
        assert!(rendered.notes[0].text.ends_with("such as Orbit."));
        let list = card.text("romlists/snes.txt");
        assert!(list.starts_with("Orbit;My Own Hack;snes;;2020\nMoss;New;snes;"), "{list}");
        for path in OF_ORBIT {
            assert_eq!(card.text(path), old.text(path), "{path}");
        }
        assert_eq!(card.text("scraper/snes/overview/Moss.txt"), "A racer.\n");

        // Without a line of theirs, ours would start their game under our title.
        card.0.insert("romlists/snes.txt".into(), b"#Name\n".to_vec());
        export(&mut card, "attract-mode", ROOT, None, &orbit_and_moss("New")).unwrap();
        assert!(!card.text("romlists/snes.txt").contains("Orbit"));

        // The same game gets the details of the vault.
        let mut card = Card(old.0.clone());
        card.0.insert(there.into(), ROM.to_vec());
        let rendered =
            export(&mut card, "attract-mode", ROOT, None, &orbit_and_moss("New")).unwrap();
        assert_eq!(codes(&rendered), [""; 0], "{rompath}");
        assert!(card.text("romlists/snes.txt").starts_with("Orbit;New;snes;;2020\n"));
    }
}

#[test]
fn attract_games_outside_the_library_keep_their_lines_and_those_of_the_export_follow_the_vault() {
    for (root, rompath) in [
        ("/home/ada/.attract", "../roms/snes"),
        ("/home/ada/.attract", "/srv/roms"),
        (r"D:\Attract", r"\nas\roms"),
        (r"D:\Attract", r"D:\Attract Old\roms"),
    ] {
        let old = orbit_of_the_person(rompath);
        let mut card = Card(old.0.clone());
        for title in ["First", "Second"] {
            let games = orbit_and_moss(title);
            let rendered = export(&mut card, "attract-mode", Some(root), None, &games).unwrap();
            assert_eq!(codes(&rendered), ["kept-line"], "{rompath}");
            let list = card.text("romlists/snes.txt");
            let expected = format!("Orbit;My Own Hack;snes;;2020\nMoss;{title};snes;");
            assert!(list.starts_with(&expected), "{list}");
            for path in OF_ORBIT {
                assert_eq!(card.text(path), old.text(path), "{path}");
            }
        }
    }
}
