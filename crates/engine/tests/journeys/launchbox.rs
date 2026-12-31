//! A LaunchBox library comes into the vault: the fixture of the research card
//! (cards/launchbox.md, Fixture), with its discs, details and regional covers.

use crate::support::*;
use engine::catalog::releases::Release;
use engine::import::{Choices, Source};
#[cfg(windows)]
use engine::import::{Lists, Request};
#[cfg(windows)]
use engine::reference::Reference;
use fixtures::{Snapshot, png};
use formats::model::{Field, MediaType};
use tempfile::{TempDir, tempdir};

const PLAYSTATION: &str = r#"<?xml version="1.0" standalone="yes"?>
<LaunchBox>
  <Game>
    <ApplicationPath>..\Roms\psx\Vampire's Voyage (USA) (Disc 1).cue</ApplicationPath>
    <ID>22222222-2222-4222-8222-222222222222</ID>
    <Platform>Sony Playstation</Platform>
    <ReleaseDate>1998-03-05T00:00:00-05:00</ReleaseDate>
    <StarRatingFloat>4.5</StarRatingFloat>
    <Title>Vampire's Voyage: Dawn</Title>
    <Region>North America</Region>
    <Genre>Role-Playing; Adventure</Genre>
    <PlayTime>3600</PlayTime>
  </Game>
  <AdditionalApplication>
    <GameID>22222222-2222-4222-8222-222222222222</GameID>
    <ApplicationPath>..\Roms\psx\Vampire's Voyage (USA) (Disc 1).cue</ApplicationPath>
    <UseEmulator>true</UseEmulator>
    <Disc>1</Disc>
  </AdditionalApplication>
  <AdditionalApplication>
    <GameID>22222222-2222-4222-8222-222222222222</GameID>
    <ApplicationPath>..\Roms\psx\Vampire's Voyage (USA) (Disc 2).cue</ApplicationPath>
    <UseEmulator>true</UseEmulator>
    <Disc>2</Disc>
  </AdditionalApplication>
</LaunchBox>"#;

#[test]
fn a_launchbox_library_comes_in_with_its_discs_details_and_regional_covers() {
    let drive = tempdir().unwrap();
    let (front, root_cover) = (png(8, 8, [10, 20, 30]), png(8, 8, [40, 50, 60]));
    let disc = |number: u8| {
        format!(
            "FILE \"Vampire's Voyage (USA) (Disc {number}).bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n"
        )
    };
    let (one, two) = (disc(1), disc(2));
    let files: &[(&str, &[u8])] = &[
        (
            "LaunchBox/Data/Platforms.xml",
            b"<LaunchBox><Platform><Name>Sony Playstation</Name></Platform></LaunchBox>",
        ),
        ("LaunchBox/Data/Platforms/Sony Playstation.xml", PLAYSTATION.as_bytes()),
        ("Roms/psx/Vampire's Voyage (USA) (Disc 1).cue", one.as_bytes()),
        ("Roms/psx/Vampire's Voyage (USA) (Disc 1).bin", &fixtures::bytes(1, 2352 * 4)),
        ("Roms/psx/Vampire's Voyage (USA) (Disc 2).cue", two.as_bytes()),
        ("Roms/psx/Vampire's Voyage (USA) (Disc 2).bin", &fixtures::bytes(2, 2352 * 4)),
        (
            "LaunchBox/Images/Sony Playstation/Box - Front/North America/Vampire_s Voyage_ Dawn-01.png",
            &front,
        ),
        (
            "LaunchBox/Images/Sony Playstation/Box - Front/Vampire's Voyage (USA) (Disc 1).png",
            &root_cover,
        ),
        ("LaunchBox/Videos/Sony Playstation/Vampire_s Voyage_ Dawn-01.mp4", b"video"),
    ];
    fixtures::tree(drive.path(), files);
    let before = Snapshot::take(drive.path());

    let (_dir, vault) = new_vault();
    let source = read(&drive.path().join("LaunchBox"), None);
    let report = import(&vault, &source);
    assert_eq!(report.games_added, 1);
    let game = game(&vault, "Vampire's Voyage: Dawn");
    assert_eq!(game.system, "psx");
    let shown = shown(&game);
    let field = |field| shown.get(&field).map(String::as_str);
    assert_eq!(field(Field::ReleaseDate), Some("1998-03-05"));
    assert_eq!(field(Field::Rating), Some("0.9"));
    assert_eq!(field(Field::PlayTime), Some("3600"));
    assert_eq!(field(Field::Genre), Some("Role-Playing; Adventure"));

    let discs: Vec<(Option<u32>, &str)> = game
        .parts
        .iter()
        .filter(|part| part.name.ends_with(".cue"))
        .map(|part| (part.disc, part.name.as_str()))
        .collect();
    assert_eq!(
        discs,
        [
            (Some(1), "Vampire's Voyage (USA) (Disc 1).cue"),
            (Some(2), "Vampire's Voyage (USA) (Disc 2).cue")
        ],
    );
    // The region folder says USA. The other cover's name says it too.
    let covers: Vec<([u8; 3], Option<&str>)> = game
        .media
        .iter()
        .filter(|media| media.kind == MediaType::Cover)
        .map(|media| (colour(&vault.resolve(&media.file.path).unwrap()), media.region.as_deref()))
        .collect();
    assert_eq!(covers, [([10, 20, 30], Some("USA")), ([40, 50, 60], Some("USA"))]);
    assert_eq!(game.media.iter().filter(|media| media.kind == MediaType::Video).count(), 1);

    assert!(before.diff(&Snapshot::take(drive.path())).is_empty(), "the source is unchanged");
}

fn codes(source: &Source) -> Vec<&str> {
    source.notes.iter().map(|note| note.code.as_str()).collect()
}

fn row(path: &str, values: &str) -> String {
    format!(
        "<AdditionalApplication><GameID>a1</GameID><ApplicationPath>{path}</ApplicationPath>\
         <UseEmulator>true</UseEmulator><SideA>false</SideA><SideB>false</SideB>{values}\
         </AdditionalApplication>"
    )
}

/// The file names say nothing about discs here, only LaunchBox does.
#[test]
fn discs_that_only_launchbox_numbers_are_one_game() {
    let drive = tempdir().unwrap();
    let list = [
        "<LaunchBox><Game><ID>a1</ID><Title>Quest</Title><ApplicationPath>..\\Roms\\Quest A.cue\
         </ApplicationPath><Platform>Sony Playstation</Platform></Game>"
            .to_string(),
        row(r"..\Roms\Quest B.cue", "<Disc>2</Disc>"),
        row(r"..\Roms\Quest C.cue", "<Disc>3</Disc>"),
        row(r"..\Roms\quest a.cue", "<Disc>1</Disc>"),
        row(r"..\Roms\Quest demo.cue", ""),
        "</LaunchBox>".to_string(),
    ];
    let sheet = |name: &str| {
        format!("FILE \"{name}.bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n")
    };
    fixtures::write(
        drive.path(),
        "LaunchBox/Data/Platforms.xml",
        b"<LaunchBox><Platform><Name>Sony Playstation</Name></Platform></LaunchBox>",
    );
    let platform = "LaunchBox/Data/Platforms/Sony Playstation.xml";
    fixtures::write(drive.path(), platform, list.concat().as_bytes());
    for (at, name) in ["Quest A", "Quest B", "Quest demo"].into_iter().enumerate() {
        fixtures::write(drive.path(), &format!("Roms/{name}.cue"), sheet(name).as_bytes());
        let bytes = fixtures::bytes(at as u64, 2352 * 4);
        fixtures::write(drive.path(), &format!("Roms/{name}.bin"), &bytes);
    }
    let (_dir, vault) = new_vault();
    let source = read(&drive.path().join("LaunchBox"), None);
    assert_eq!(codes(&source), ["entry-without-file"], "disc 3 isn't there");
    assert_eq!(import(&vault, &source).games_added, 2, "the discs, and the other version");
    let quest = games(&vault)
        .into_iter()
        .find(|game| game.parts.iter().any(|part| part.name == "Quest A.cue"))
        .unwrap();
    let parts: Vec<(Option<u32>, &str)> =
        quest.parts.iter().map(|part| (part.disc, part.name.as_str())).collect();
    assert_eq!(
        parts,
        [
            (Some(1), "Quest A.cue"),
            (Some(1), "Quest A.bin"),
            (Some(2), "Quest B.cue"),
            (Some(2), "Quest B.bin"),
            (Some(3), "Quest C.cue"),
        ]
    );
}

const NES: &str = "Nintendo Entertainment System";
const SNES: &str = "Super Nintendo Entertainment System";

fn game_row(id: &str, title: &str, path: &str) -> String {
    format!(
        "<Game><ID>{id}</ID><Title>{title}</Title><ApplicationPath>{path}</ApplicationPath></Game>"
    )
}

/// LaunchBox with the given lists, and files beside it that are all different.
fn drive_with(lists: &[(&str, String)], files: &[&str]) -> TempDir {
    let drive = tempdir().unwrap();
    let names = lists.iter().map(|(name, _)| format!("<Platform><Name>{name}</Name></Platform>"));
    let rows = format!("<LaunchBox>{}</LaunchBox>", names.collect::<String>());
    fixtures::write(drive.path(), "LaunchBox/Data/Platforms.xml", rows.as_bytes());
    for (name, list) in lists {
        let path = format!("LaunchBox/Data/Platforms/{name}.xml");
        let list = format!("<LaunchBox>{list}</LaunchBox>");
        fixtures::write(drive.path(), &path, list.as_bytes());
    }
    for (at, file) in files.iter().enumerate() {
        fixtures::write(drive.path(), file, &fixtures::bytes(at as u64, 3000));
    }
    drive
}

/// Console and first file of each game that comes in.
fn comes_in(source: &Source) -> Vec<(String, String)> {
    let (_dir, vault) = new_vault();
    import(&vault, source);
    let entry = |game: &Release| (game.system.clone(), game.parts[0].name.clone());
    let mut found: Vec<_> = games(&vault).iter().map(entry).collect();
    found.sort();
    found
}

fn pairs(games: &[(&str, &str)]) -> Vec<(String, String)> {
    games.iter().map(|(system, name)| (system.to_string(), name.to_string())).collect()
}

/// The deepest folder that holds all games of a platform can hold anything else as well.
#[test]
fn only_the_files_that_launchbox_lists_come_in() {
    let list = [
        game_row("a1", "Tide", r"..\Me\Desktop\Tide.nes"),
        game_row("a2", "Sea", r"..\Me\Roms\nes\Sea.nes"),
    ];
    let files = [
        "Me/Desktop/Tide.nes",
        "Me/Desktop/Tide.ips",
        "Me/Desktop/work.zip",
        "Me/Desktop/letter.txt",
        "Me/Documents/tax.zip",
        "Me/Roms/nes/Sea.nes",
        "Me/Roms/nes/Unlisted.nes",
        "Me/Roms/nes/Unlisted 2.nes",
        "Me/Roms/psx/Other.chd",
    ];
    let drive = drive_with(&[(NES, list.concat())], &files);
    let source = read(&drive.path().join("LaunchBox"), None);
    assert_eq!(comes_in(&source), pairs(&[("nes", "Sea.nes"), ("nes", "Tide.nes")]));
    let notes: Vec<(&str, &str)> =
        source.notes.iter().map(|note| (note.code.as_str(), note.text.as_str())).collect();
    let text = |names: &str| {
        format!("Files here that the launcher doesn't list: {names}. They are left out.")
    };
    let expected = [text("1, such as work.zip"), text("2, such as Unlisted 2.nes")];
    assert_eq!(notes, expected.each_ref().map(|text| ("not-listed", text.as_str())));
}

#[test]
fn a_game_has_the_platform_that_lists_it_wherever_it_lies() {
    let nes = game_row("a1", "Tide", r"..\Roms\nes\Tide.nes")
        + &game_row("a2", "Sea", r"..\Roms\snes\Sea.zip")
        + &game_row("a3", "Foam", r"..\Roms\both\Foam.zip");
    let snes = game_row("b1", "Orbit", r"..\Roms\snes\Orbit.zip");
    let own = game_row("c1", "Reef", r"..\Roms\both\Reef.zip");
    let files = [
        "Roms/nes/Tide.nes",
        "Roms/snes/Sea.zip",
        "Roms/both/Foam.zip",
        "Roms/snes/Orbit.zip",
        "Roms/both/Reef.zip",
    ];
    let lists = [(NES, nes), (SNES, snes), ("Sega Genesis", own)];
    let drive = drive_with(&lists, &files);
    let source = read(&drive.path().join("LaunchBox"), None);
    let expected = [
        ("megadrive", "Reef.zip"),
        ("nes", "Foam.zip"),
        ("nes", "Sea.zip"),
        ("nes", "Tide.nes"),
        ("snes", "Orbit.zip"),
    ];
    assert_eq!(comes_in(&source), pairs(&expected));
}

/// LaunchBox leaves BIOS sets out of its list, and the games don't start without them.
#[test]
fn an_arcade_game_brings_the_bios_that_lies_beside_it() {
    let list = game_row("a1", "Orbit", r"..\Roms\orbit.zip");
    let files = ["Roms/orbit.zip", "Roms/neogeo.zip", "Roms/other.zip"];
    let drive = drive_with(&[("Arcade", list)], &files);
    let source = read(&drive.path().join("LaunchBox"), None);
    let names: Vec<String> = comes_in(&source).into_iter().map(|(_, name)| name).collect();
    assert_eq!(names, ["neogeo.zip", "orbit.zip"]);
    let left = source.notes.iter().find(|note| note.code == "not-listed").unwrap();
    assert!(left.text.contains("1, such as other.zip"), "{}", left.text);
}

/// The whole folder with the games is gone, but the vault has one of them.
#[test]
fn details_of_missing_games_reach_the_game_that_the_vault_has() {
    let list = game_row("a1", "Tide", r"..\Roms\nes\Tide.nes")
        .replace("</Game>", "<Notes>A calm sea.</Notes></Game>");
    let drive = drive_with(&[(NES, list)], &["Roms/nes/Tide.nes"]);
    let plain = tempdir().unwrap();
    std::fs::create_dir_all(plain.path().join("nes")).unwrap();
    std::fs::rename(drive.path().join("Roms/nes/Tide.nes"), plain.path().join("nes/Tide.nes"))
        .unwrap();
    std::fs::remove_dir_all(drive.path().join("Roms")).unwrap();
    let (_dir, vault) = new_vault();
    import(&vault, &read(plain.path(), None));
    let source = read(&drive.path().join("LaunchBox"), None);
    assert_eq!(codes(&source), ["entry-without-file"]);
    // Check matches finds the game, and the person accepts it.
    let matched = [(format!("{NES}/Tide.nes"), game(&vault, "Tide").id)].into();
    let choices = Choices { matched, no_new_games: true, ..Choices::default() };
    import_with(&vault, &source, &choices);
    let [tide] = &games(&vault)[..] else { panic!("one game") };
    assert_eq!(shown(tide).get(&Field::Description).map(String::as_str), Some("A calm sea."));
}

#[test]
fn a_disc_that_the_playlist_of_its_game_doesn_t_name_gets_a_note() {
    let list = game_row("a1", "Quest", r"..\Roms\Quest.m3u")
        + &row(r"..\Roms\Quest A.chd", "<Disc>1</Disc>")
        + &row(r"..\Roms\Quest B.chd", "<Disc>2</Disc>");
    let files = ["Roms/Quest A.chd", "Roms/Quest B.chd"];
    let drive = drive_with(&[("Sony Playstation", list)], &files);
    fixtures::write(drive.path(), "Roms/Quest.m3u", b"Quest A.chd\nQuest B.chd\n");
    let source = read(&drive.path().join("LaunchBox"), None);
    assert_eq!((comes_in(&source).len(), codes(&source)), (1, vec![]));
    fixtures::write(drive.path(), "Roms/Quest.m3u", b"Quest A.chd\n");
    let source = read(&drive.path().join("LaunchBox"), None);
    assert_eq!((comes_in(&source).len(), codes(&source)), (2, vec!["playlist-differs"]));
}

/// The program and the files beside it. A folder that is a game has no file that starts it.
#[test]
fn a_program_comes_in_with_its_own_folder() {
    let list = game_row("a1", "Tide", r"..\Programs\Tide\Tide.exe")
        + &game_row("a2", "Sea", r"..\Programs\Sea\start.exe");
    let files = [
        "Programs/Tide/Tide.exe",
        "Programs/Tide/data/level.dat",
        "Programs/Sea/start.exe",
        "Programs/Sea/data.dat",
        "Programs/Office/word.exe",
    ];
    let drive = drive_with(&[("Windows", list)], &files);
    let source = read(&drive.path().join("LaunchBox"), None);
    assert_eq!(codes(&source), ["root-folder", "program-alone"]);
    let (_dir, vault) = new_vault();
    assert_eq!(import(&vault, &source).games_added, 2);
    let mut parts: Vec<String> =
        games(&vault).iter().flat_map(|g| &g.parts).map(|p| p.name.clone()).collect();
    parts.sort();
    assert_eq!(parts, ["Tide/Tide.exe", "Tide/data/level.dat", "start.exe"]);
}

/// The grouping sees two games in the folder, or one that lacks the settings beside it.
#[test]
fn a_folder_that_launchbox_has_as_a_game_stays_one() {
    let list = game_row("a1", "Reef", r"..\Programs\Reef")
        + &game_row("a2", "Sea", r"..\Programs\Sea\Sea.exe");
    let files = [
        "Programs/Reef/one.chd",
        "Programs/Reef/two.iso",
        "Programs/Sea/Sea.exe",
        "Programs/Sea/data/film.iso",
    ];
    let drive = drive_with(&[("Windows", list)], &files);
    let source = read(&drive.path().join("LaunchBox"), None);
    assert_eq!(codes(&source), ["root-folder"]);
    let (_dir, vault) = new_vault();
    assert_eq!(import(&vault, &source).games_added, 2);
    let parts = |title: &str| game(&vault, title).parts.len();
    assert_eq!((parts("Reef"), parts("Sea")), (2, 2));
}

/// Disc 2 is on another drive, and disc 3 should be there too.
#[test]
fn a_disc_on_another_drive_keeps_its_title_and_a_missing_one_is_no_game() {
    let list = game_row("a1", "Quest", r"E:\psx\qa.chd")
        + &row(r"F:\more\qb.chd", "<Disc>2</Disc>")
        + &row(r"F:\more\qc.chd", "<Disc>3</Disc>");
    let files = ["E/psx/qa.chd", "F/more/qb.chd"];
    let drive = drive_with(&[("Sony Playstation", list)], &files);
    let mut found = formats::detect::detect(&drive.path().join("LaunchBox")).remove(0);
    for letter in ["E", "F"] {
        found.moved.insert(format!("{letter}:\\"), drive.path().join(letter));
    }
    let library = formats::read::read(&found).unwrap();
    let titles: Vec<&str> = library.entries.iter().map(|e| &*e.fields[&Field::Title]).collect();
    assert_eq!(titles, ["Quest", "Quest"]);
    let codes: Vec<&str> = library.notes.iter().map(|note| note.code.as_str()).collect();
    assert_eq!(codes, ["entry-without-file"]);
}

/// The second folder of "Sony Playstation" once had the name of the next console.
#[cfg(windows)]
#[test]
fn games_of_one_platform_on_two_drives_keep_their_console() {
    let one =
        game_row("a1", "Tide", r"E:\psx\Tide.chd") + &game_row("a2", "Sea", r"F:\psx\Sea.chd");
    let two = game_row("b1", "Orbit", r"E:\ps2\Orbit.iso");
    let lists = [("Sony Playstation", one), ("Sony Playstation 2", two)];
    let drive = drive_with(&lists, &["E/psx/Tide.chd", "F/psx/Sea.chd", "E/ps2/Orbit.iso"]);
    let mut found = formats::detect::detect(&drive.path().join("LaunchBox")).remove(0);
    found.moved.insert(r"E:\".into(), drive.path().join("E"));
    // Windows takes this form of a path as another drive.
    let other = format!(r"\\?\{}", drive.path().join("F").display());
    found.moved.insert(r"F:\".into(), other.into());
    let request = Request { chosen: drive.path().join("LaunchBox"), found, media: None };
    let lists = Lists { reference: &Reference::none(), arcade: &[] };
    let source = Source::read(request, lists, &()).unwrap();
    let expected = [("ps2", "Orbit.iso"), ("psx", "Sea.chd"), ("psx", "Tide.chd")];
    assert_eq!(comes_in(&source), pairs(&expected));
}

/// LaunchBox can list a track, and the sheet that names the others has any name.
#[test]
fn a_listed_track_brings_the_sheet_that_names_it() {
    let list = game_row("a1", "Sky", r"..\Roms\Sky\track01.bin")
        + &game_row("a2", "Sea", r"..\Roms\Sea\one.bin");
    let files = [
        "Roms/Sky/track01.bin",
        "Roms/Sky/track02.raw",
        "Roms/Sea/one.bin",
        "Roms/Sea/two.bin",
        "Roms/Sea/other.bin",
    ];
    let drive = drive_with(&[("Sega Dreamcast", list)], &files);
    let sheet = |path: &str, text: &str| fixtures::write(drive.path(), path, text.as_bytes());
    let cue = |names: &[&str]| {
        let track = |(at, name): (usize, &&str)| {
            format!(
                "FILE \"{name}\" BINARY\n  TRACK 0{} MODE1/2352\n    INDEX 01 00:00:00\n",
                at + 1
            )
        };
        names.iter().enumerate().map(track).collect::<String>()
    };
    sheet("Roms/Sky/disc.gdi", "2\n1 0 4 2352 track01.bin 0\n2 450 0 2352 track02.raw 0\n");
    // The same disc once more, for another emulator.
    sheet("Roms/Sky/a.cue", &cue(&["track01.bin", "track02.raw"]));
    sheet("Roms/Sea/disc.cue", &cue(&["ONE.bin", "two.bin"]));
    sheet("Roms/Sea/a.cue", &cue(&["other.bin"]));
    let source = read(&drive.path().join("LaunchBox"), None);
    let (_dir, vault) = new_vault();
    import(&vault, &source);
    let parts = |title: &str| -> Vec<String> {
        game(&vault, title).parts.iter().map(|part| part.name.clone()).collect()
    };
    assert_eq!(parts("Sky"), ["disc.gdi", "track01.bin", "track02.raw"]);
    assert_eq!(parts("Sea"), ["disc.cue", "one.bin", "two.bin"]);
    assert_eq!(games(&vault).len(), 2);
}

/// LaunchBox lists the tracks of both discs, and each has a sheet.
#[test]
fn two_discs_that_are_listed_by_a_track_are_one_game() {
    let list = game_row("a1", "Quest", r"..\Roms\qa.bin")
        + &row(r"..\Roms\qa.bin", "<Disc>1</Disc>")
        + &row(r"..\Roms\qb.bin", "<Disc>2</Disc>");
    let drive = drive_with(&[("Sony Playstation", list)], &["Roms/qa.bin", "Roms/qb.bin"]);
    for name in ["qa", "qb"] {
        let sheet =
            format!("FILE \"{name}.bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n");
        fixtures::write(drive.path(), &format!("Roms/{name}.cue"), sheet.as_bytes());
    }
    let source = read(&drive.path().join("LaunchBox"), None);
    let (_dir, vault) = new_vault();
    assert_eq!(import(&vault, &source).games_added, 1);
    let parts: Vec<(Option<u32>, String)> =
        game(&vault, "Quest").parts.iter().map(|part| (part.disc, part.name.clone())).collect();
    let expected = [(1, "qa.cue"), (1, "qa.bin"), (2, "qb.cue"), (2, "qb.bin")];
    assert_eq!(parts, expected.map(|(disc, name)| (Some(disc), name.to_string())));
}

#[test]
fn a_listed_playlist_brings_discs_that_lie_outside_its_folder() {
    let list = game_row("a1", "Quest", r"..\Roms\m3u\Quest.m3u");
    let files = ["Roms/discs/A.chd", "Roms/discs/B.chd", "Roms/discs/Other.chd"];
    let drive = drive_with(&[("Sony Playstation", list)], &files);
    fixtures::write(drive.path(), "Roms/m3u/Quest.m3u", b"../discs/A.chd\r\n..\\discs\\b.chd\r\n");
    let source = read(&drive.path().join("LaunchBox"), None);
    assert!(!codes(&source).contains(&"missing-part"), "{:?}", source.notes);
    let (_dir, vault) = new_vault();
    import(&vault, &source);
    let parts: Vec<String> =
        game(&vault, "Quest").parts.iter().map(|part| part.name.clone()).collect();
    assert_eq!(parts, ["m3u/Quest.m3u", "discs/A.chd", "discs/B.chd"]);

    // A folder with the name of its playlist is the game.
    std::fs::remove_dir_all(drive.path().join("Roms/m3u")).unwrap();
    let playlist = "Roms/m3u/Quest.m3u/Quest.m3u";
    fixtures::write(drive.path(), playlist, b"../../discs/A.chd\n../../discs/B.chd\n");
    let source = read(&drive.path().join("LaunchBox"), None);
    let (_dir, vault) = new_vault();
    import(&vault, &source);
    let mut parts: Vec<String> =
        game(&vault, "Quest").parts.iter().map(|part| part.name.clone()).collect();
    parts.sort();
    assert_eq!(parts, ["discs/A.chd", "discs/B.chd", "m3u/Quest.m3u/Quest.m3u"]);
}

#[test]
fn the_first_of_two_platforms_with_one_file_gives_the_console() {
    let arcade = game_row("a1", "Orbit", r"..\Roms\orbit.zip");
    let own = game_row("b1", "Orbit too", r"..\Roms\orbit.zip");
    let drive = drive_with(&[("Arcade", arcade), ("SNK Neo Geo MVS", own)], &["Roms/orbit.zip"]);
    let source = read(&drive.path().join("LaunchBox"), None);
    let note = source.notes.iter().find(|note| note.code == "same-file").unwrap();
    assert!(note.text.ends_with("one game of Arcade, not of SNK Neo Geo MVS."), "{}", note.text);
    let (_dir, vault) = new_vault();
    import(&vault, &source);
    assert_eq!(game(&vault, "Orbit").system, "arcade");
}

/// The vault has these games as whole folders. A game from GOG starts the DOSBox in its own.
#[test]
fn games_that_are_folders_still_start_after_an_export() {
    let list = || {
        let command = r"<CommandLine>-conf ..\Tide.conf</CommandLine></Game>";
        let rooted = format!(r"<RootFolder>..\GOG\Tide</RootFolder>{command}");
        game_row("a1", "Tide", r"..\GOG\Tide\DOSBOX\DOSBox.exe").replace("</Game>", &rooted)
            + &game_row("a2", "Digger", r"..\dos\Digger\DIG.EXE")
    };
    let games = ["GOG/Tide/DOSBOX/DOSBox.exe", "GOG/Tide/TIDE.EXE", "GOG/Tide/Tide.conf"];
    let files = [&games[..], &["dos/Digger/DIG.EXE", "dos/Digger/LEVELS.DAT"]].concat();
    let drive = drive_with(&[("MS-DOS", list())], &files);
    let (_dir, vault) = new_vault();
    assert_eq!(import(&vault, &read(&drive.path().join("LaunchBox"), None)).games_added, 2);

    // A copy of the same library on another drive.
    let copy = drive_with(&[("MS-DOS", list())], &files);
    let before = Snapshot::take(copy.path());
    let there = request(&vault, "launchbox", &copy.path().join("LaunchBox"));
    let plan = plan_export(&vault, &there);
    let copied: Vec<&str> = plan.files.iter().map(|file| file.path.as_str()).collect();
    assert!(copied.iter().all(|path| path.starts_with("Data/")), "{copied:?}");
    write(&vault, plan, &()).unwrap();
    let diff = before.diff(&Snapshot::take(copy.path()));
    let is_kept = |path: &String| !path.ends_with("MS-DOS.xml") && !path.contains("Games/");
    assert!(diff.changed.iter().chain(&diff.removed).chain(&diff.added).all(is_kept), "{diff:?}");

    // A LaunchBox without games.
    let empty = tempdir().unwrap();
    export(&vault, &request(&vault, "launchbox", empty.path()));
    let list = empty.path().join("Data/Platforms/MS-DOS.xml");
    let written = std::fs::read_to_string(list).unwrap();
    let starts = |file: &str| written.contains(&format!("<ApplicationPath>Games\\MS-DOS\\{file}<"));
    assert!(starts(r"GOG\Tide\TIDE.EXE") && starts(r"dos\Digger\DIG.EXE"), "{written}");
    assert!(empty.path().join("Games/MS-DOS/GOG/Tide/TIDE.EXE").is_file());
    assert!(plan_export(&vault, &request(&vault, "launchbox", empty.path())).is_up_to_date());
}
