//! What an export leaves of a person's own LaunchBox files. The records follow the research card
//! (cards/launchbox.md): its fixture, and the shape of files that LaunchBox wrote itself.

use crate::model::{ExportGame, Field, MediaType, Rendered};
use crate::rules;
use crate::write::{Destination, media_place, render, settle_titles};
use std::collections::BTreeMap;
use std::path::Path;

type Files = BTreeMap<String, String>;

const LIST: &str = "Data/Platforms/Sony Playstation.xml";
/// LaunchBox's own folder on this computer. Nothing there is read.
const ROOT: &str = if cfg!(windows) { r"D:\Apps\LaunchBox" } else { "/mnt/apps/LaunchBox" };
const ID: &str = "22222222-2222-4222-8222-222222222222";

/// A game with elements that the app doesn't know, one of them empty, as LaunchBox writes it.
const EDITED: &str = "<?xml version=\"1.0\" standalone=\"yes\"?>\r\n<LaunchBox>\r\n  <Game>\r\n    \
    <GogAppId />\r\n    <ApplicationPath>Games\\Sony Playstation\\Voyage.chd</ApplicationPath>\r\n    \
    <DateAdded>2024-06-09T16:45:10.9482935-04:00</DateAdded>\r\n    \
    <Emulator>11111111-1111-4111-8111-111111111111</Emulator>\r\n    \
    <ID>22222222-2222-4222-8222-222222222222</ID>\r\n    <Notes>Old &amp; short.</Notes>\r\n    \
    <Platform>Sony Playstation</Platform>\r\n    \
    <ReleaseDate>1998-03-05T00:00:00-05:00</ReleaseDate>\r\n    <PlayCount>3</PlayCount>\r\n    \
    <Title>Voyage</Title>\r\n    <FutureThing kind=\"new\"><Part>1</Part></FutureThing>\r\n    \
    <StarRating>4</StarRating>\r\n    <Region>United States</Region>\r\n  </Game>\r\n  \
    <!-- mine -->\r\n  <CustomField>\r\n    \
    <GameID>22222222-2222-4222-8222-222222222222</GameID>\r\n    <Name>Shelf</Name>\r\n    \
    <Value>B2</Value>\r\n  </CustomField>\r\n</LaunchBox>";

const PLATFORMS: &str = "<?xml version=\"1.0\" standalone=\"yes\"?>\r\n<LaunchBox>\r\n  \
    <Platform>\r\n    <Name>Sony Playstation</Name>\r\n    <Notes />\r\n  </Platform>\r\n\
    </LaunchBox>";

fn game(entry: &str, fields: &[(Field, &str)]) -> ExportGame {
    ExportGame {
        system: "psx".into(),
        folder: "Sony Playstation".into(),
        entry: entry.into(),
        fields: fields.iter().map(|(field, value)| (*field, value.to_string())).collect(),
        ..ExportGame::default()
    }
}

fn there(files: &[(&str, &str)]) -> Files {
    files.iter().map(|(path, text)| (path.to_string(), text.to_string())).collect()
}

fn export(files: &Files, games: &[ExportGame]) -> Rendered {
    let target = rules::get("launchbox").unwrap();
    let read = |path: &str| files.get(path).map(|text| text.clone().into_bytes());
    let names = |folder: &str| {
        let below = |path: &String| path.strip_prefix(folder)?.strip_prefix('/').map(Into::into);
        files.keys().filter_map(below).filter(|name: &String| !name.contains('/')).collect()
    };
    let destination = Destination { root: Path::new(ROOT), read: &read, files: &names };
    let mut games = games.to_vec();
    let mut settled: Vec<&mut ExportGame> = games.iter_mut().collect();
    let mut notes = settle_titles(target, None, &destination, &mut settled);
    let mut rendered = render(target, None, None, &games, &destination).unwrap();
    notes.append(&mut rendered.notes);
    Rendered { notes, ..rendered }
}

/// The files after an export, and after a second one that changes nothing.
fn after(files: &Files, games: &[ExportGame]) -> Files {
    let write = |files: &Files| {
        let rendered = export(files, games);
        assert_eq!(rendered.unreadable, [""; 0]);
        let texts = rendered.files.into_iter().map(|(p, b)| (p, String::from_utf8(b).unwrap()));
        let mut files = files.clone();
        files.extend(texts);
        files
    };
    let first = write(files);
    assert_eq!(write(&first), first, "a second export writes nothing");
    first
}

fn codes(rendered: &Rendered) -> Vec<&str> {
    rendered.notes.iter().map(|note| note.code.as_str()).collect()
}

#[test]
fn a_game_edited_in_launchbox_keeps_its_id_and_everything_the_app_does_not_know() {
    let files = there(&[(LIST, EDITED), ("Data/Platforms.xml", PLATFORMS)]);
    let fields = [
        (Field::Title, "Voyage"),
        (Field::Description, "New & \"longer\".\nTwo lines."),
        (Field::Developer, "Moss"),
        (Field::Region, "USA"),
        (Field::ReleaseDate, "1998-03-05"),
        (Field::Rating, "0.8"),
        (Field::PlayCount, "1"),
        (Field::Hidden, "false"),
    ];
    let written = after(&files, &[game("Voyage.chd", &fields)]);
    let expected = EDITED
        .replace("Old &amp; short.", "New &amp; \"longer\".\nTwo lines.")
        .replace("Region>\r\n", "Region>\r\n    <Developer>Moss</Developer>\r\n");
    assert_eq!(written[LIST], expected, "only what differs from the vault has changed");
    assert_eq!(written["Data/Platforms.xml"], PLATFORMS);
    assert_eq!(written.len(), 2, "a platform that is there needs no other file");
}

#[test]
fn a_file_without_a_difference_goes_back_byte_for_byte() {
    for text in [EDITED.to_string(), format!("\u{feff}{}\n", EDITED.replace("\r\n", "\n"))] {
        let files = there(&[(LIST, &text), ("Data/Platforms.xml", PLATFORMS)]);
        let same = [(Field::Title, "Voyage"), (Field::Rating, "0.8"), (Field::Region, "USA")];
        assert_eq!(after(&files, &[game("Voyage.chd", &same)]), files);
        let more = after(&files, &[game("Voyage.chd", &[(Field::Series, "Tides")])]);
        assert_eq!(
            more[LIST].replacen("    <Series>Tides</Series>", "", 1).len(),
            text.len() + if text.contains('\r') { 2 } else { 1 }
        );
    }
}

#[test]
fn a_new_platform_gets_its_games_its_row_and_its_parent() {
    let categories = "<?xml version=\"1.0\" standalone=\"yes\"?>\r\n<LaunchBox>\r\n  <Parent>\r\n    \
        <PlatformCategoryName>Consoles</PlatformCategoryName>\r\n  </Parent>\r\n</LaunchBox>";
    let files = there(&[
        ("Data/Platforms.xml", "<?xml version=\"1.0\" standalone=\"yes\"?>\r\n<LaunchBox />"),
        ("Data/Parents.xml", categories),
        (
            "Data/Emulators.xml",
            "<LaunchBox><EmulatorPlatform><Emulator>other</Emulator><Platform>Sony Playstation\
             </Platform><Default>false</Default></EmulatorPlatform><EmulatorPlatform>\
             <Emulator>11111111-1111-4111-8111-111111111111</Emulator>\
             <Platform>Sony Playstation</Platform><Default>true</Default></EmulatorPlatform>\
             </LaunchBox>",
        ),
    ]);
    let fields = [
        (Field::Title, "Vampire's Voyage: Dawn"),
        (Field::ReleaseDate, "1998-03-05"),
        (Field::Rating, "0.9"),
        (Field::Players, "1-4"),
        (Field::Region, "USA; Japan"),
        (Field::Genre, "Role-Playing; Adventure"),
        (Field::Favorite, "true"),
        (Field::Hidden, "false"),
        (Field::LastPlayed, "2024-06-09T16:45:10"),
    ];
    let written = after(&files, &[game("Sea/Voyage & Co.m3u", &fields)]);
    let list = &written[LIST];
    let id = list.split("<ID>").nth(1).unwrap().split('<').next().unwrap();
    let expected = format!(
        "<?xml version=\"1.0\" standalone=\"yes\"?>\r\n<LaunchBox>\r\n  <Game>\r\n    \
         <ApplicationPath>Games\\Sony Playstation\\Sea\\Voyage &amp; Co.m3u</ApplicationPath>\r\n    \
         <Emulator>11111111-1111-4111-8111-111111111111</Emulator>\r\n    <ID>{id}</ID>\r\n    \
         <Platform>Sony Playstation</Platform>\r\n    <Title>Vampire's Voyage: Dawn</Title>\r\n    \
         <Favorite>true</Favorite>\r\n    <Genre>Role-Playing; Adventure</Genre>\r\n    \
         <LastPlayedDate>2024-06-09T16:45:10</LastPlayedDate>\r\n    <MaxPlayers>4</MaxPlayers>\r\n    \
         <Region>North America, Japan</Region>\r\n    <ReleaseDate>1998-03-05</ReleaseDate>\r\n    \
         <StarRatingFloat>4.5</StarRatingFloat>\r\n  </Game>\r\n</LaunchBox>"
    );
    assert_eq!(*list, expected);
    // A GUID as LaunchBox writes one: lower case and without braces.
    let lengths: Vec<usize> = id.split('-').map(str::len).collect();
    assert_eq!(lengths, [8, 4, 4, 4, 12]);
    assert!(id.chars().all(|c| c == '-' || c.is_ascii_digit() || ('a'..='f').contains(&c)));
    assert_eq!(
        written["Data/Platforms.xml"],
        "<?xml version=\"1.0\" standalone=\"yes\"?>\r\n<LaunchBox>\r\n  <Platform>\r\n    \
         <Name>Sony Playstation</Name>\r\n  </Platform>\r\n</LaunchBox>"
    );
    let row = "\r\n  <Parent>\r\n    <PlatformName>Sony Playstation</PlatformName>\r\n  </Parent>";
    assert_eq!(
        written["Data/Parents.xml"],
        categories.replace("\r\n</LaunchBox>", &format!("{row}\r\n</LaunchBox>"))
    );
    assert_eq!(written["Data/Emulators.xml"], files["Data/Emulators.xml"]);
}

/// The name of its file can't have the `/`.
#[test]
fn a_platform_keeps_the_characters_that_its_file_name_lacks() {
    for (system, folder, name) in [
        ("dragon32", "Dragon 32_64", "Dragon 32/64"),
        ("piece", "Aquaplus P_ECE", "Aquaplus P/ECE"),
    ] {
        let game =
            ExportGame { system: system.into(), folder: folder.into(), ..game("Orbit.cas", &[]) };
        let written = after(&Files::new(), &[game]);
        let list = &written[&format!("Data/Platforms/{folder}.xml")];
        assert!(list.contains(&format!("<Platform>{name}</Platform>")), "{list}");
        assert!(written["Data/Platforms.xml"].contains(&format!("<Name>{name}</Name>")));
    }
}

#[test]
fn a_date_that_is_not_complete_is_left_out_and_never_replaces_a_complete_one() {
    let files = there(&[(LIST, EDITED), ("Data/Platforms.xml", PLATFORMS)]);
    for date in ["1998", "1998-03"] {
        let fields = [(Field::ReleaseDate, date), (Field::LastPlayed, "2024-06")];
        let games = [game("Voyage.chd", &fields), game("Orbit.chd", &fields)];
        let written = after(&files, &games);
        assert!(written[LIST].contains("Orbit.chd"));
        assert_eq!(written[LIST].matches("<ReleaseDate>").count(), 1, "{date}");
        assert!(written[LIST].contains("<ReleaseDate>1998-03-05T00:00:00-05:00</ReleaseDate>"));
        assert!(!written[LIST].contains("LastPlayedDate"));
    }
}

#[test]
fn a_cleared_detail_goes_and_what_launchbox_counted_stays() {
    let files = there(&[(LIST, EDITED), ("Data/Platforms.xml", PLATFORMS)]);
    let fields = [
        (Field::Description, ""),
        (Field::ReleaseDate, ""),
        (Field::PlayCount, "9"),
        (Field::Rating, "0.5"),
    ];
    let list = after(&files, &[game("Voyage.chd", &fields)]).remove(LIST).unwrap();
    assert!(!list.contains("Notes") && !list.contains("ReleaseDate"));
    assert!(list.contains("<PlayCount>3</PlayCount>"));
    assert!(list.contains("<StarRating>2</StarRating>"));
    assert!(list.contains("<StarRatingFloat>2.5</StarRatingFloat>"));
}

#[test]
fn a_game_that_launchbox_starts_from_another_place_is_not_added_again() {
    // The person's games are outside LaunchBox, and one starts with the first of its discs.
    let list =
        EDITED.replace("Games\\Sony Playstation\\Voyage.chd", "..\\Roms\\Voyage (Disc 1).cue");
    let files = there(&[(LIST, &list), ("Data/Platforms.xml", PLATFORMS)]);
    let games = [game("Voyage.m3u", &[(Field::Title, "Voyage"), (Field::Developer, "Moss")])];
    assert_eq!(codes(&export(&files, &games)), ["other-file"]);
    let written = after(&files, &games);
    assert_eq!(written[LIST].matches("<Game>").count(), 1);
    assert!(written[LIST].contains("..\\Roms\\Voyage (Disc 1).cue"));
    assert!(written[LIST].contains("<Developer>Moss</Developer>"));

    // Two games with that name: nobody can tell which one it is.
    let games = [game("Voyage.m3u", &[]), game("Hacks/Voyage.m3u", &[])];
    let written = after(&files, &games);
    assert_eq!(written[LIST].matches("<Game>").count(), 3);
}

#[test]
fn a_game_that_the_person_made_a_part_of_another_or_moved_stays_there() {
    let part = format!(
        "<AdditionalApplication><GameID>{ID}</GameID><ApplicationPath>Games\\Sony Playstation\\\
         Orbit.chd</ApplicationPath></AdditionalApplication></LaunchBox>"
    );
    let list = EDITED.replace("</LaunchBox>", &part);
    let files = there(&[(LIST, &list), ("Data/Platforms.xml", PLATFORMS)]);
    assert_eq!(codes(&export(&files, &[game("Orbit.chd", &[])])), ["part-of-game"]);
    assert_eq!(after(&files, &[game("Orbit.chd", &[])]), files);

    let empty = there(&[("Data/Platforms.xml", PLATFORMS)]);
    let mut moved = after(&empty, &[game("Orbit.chd", &[])]);
    let list = moved.remove(LIST).unwrap();
    moved.insert("Data/Platforms/My Favourites.xml".into(), list);
    let rendered = export(&moved, &[game("Orbit.chd", &[])]);
    assert!(codes(&rendered).contains(&"other-platform"), "{:?}", rendered.notes);
    let written = after(&moved, &[game("Orbit.chd", &[])]);
    assert!(!written[LIST].contains("Orbit"));
}

#[test]
fn pictures_are_named_after_the_title_in_launchbox_or_the_id_of_a_shared_one() {
    let target = rules::get("launchbox").unwrap();
    let cover = target.media.iter().find(|slot| slot.from == [MediaType::Cover]).unwrap();
    let files = there(&[(LIST, EDITED), ("Data/Platforms.xml", PLATFORMS)]);
    let read = |path: &str| files.get(path).map(|text| text.clone().into_bytes());
    let destination = Destination { root: Path::new(ROOT), read: &read, files: &|_| Vec::new() };
    let title = |title: &str| [(Field::Title, title.to_string())].into();
    let long = "Tide ".repeat(60);
    let mut games = [
        game("Voyage.chd", &[(Field::Title, "Voyage: Gold")]),
        game("Dawn.chd", &[(Field::Title, "Vampire's Voyage: Dawn")]),
        game("Orbit 1.chd", &[(Field::Title, "Orbit")]),
        game("Orbit 2.chd", &[(Field::Title, "ORBIT")]),
        game("Tide.chd", &[(Field::Title, &long)]),
    ];
    let mut settled: Vec<&mut ExportGame> = games.iter_mut().collect();
    let notes = settle_titles(target, None, &destination, &mut settled);
    assert_eq!(notes.iter().map(|note| note.code.as_str()).collect::<Vec<_>>(), ["title-kept"]);
    assert_eq!(games[0].fields, title("Voyage"), "its pictures there have this name");

    let name = |game: &ExportGame| {
        let path = media_place(target, cover, game, "png", false);
        path.strip_prefix("Images/Sony Playstation/Box - Front/").unwrap().to_string()
    };
    assert_eq!(name(&games[0]), "Voyage-01.png");
    assert_eq!(name(&games[1]), "Vampire_s Voyage_ Dawn-01.png");
    let (one, two) = (name(&games[2]), name(&games[3]));
    assert!(one.starts_with("Orbit.") && one.ends_with("-01.png") && one.len() == 49, "{one}");
    assert!(two.starts_with("ORBIT.") && two[6..] != one[6..], "{two}");
    assert!(name(&games[4]).len() < 230 && name(&games[4]).starts_with("Tide Tide"));

    // The names lead to the games that the export then adds.
    let list = after(&files, &games).remove(LIST).unwrap();
    assert!(list.contains(&format!("<ID>{}</ID>", &one[6..42])), "{one}");
}

#[test]
fn a_game_that_an_export_added_gets_a_new_title_of_the_vault() {
    let files = there(&[("Data/Platforms.xml", PLATFORMS)]);
    let titled = |title| [game("Orbit.chd", &[(Field::Title, title)])];
    let written = after(&files, &titled("Orbit"));
    let again = after(&written, &titled("Orbit: Moon"));
    let new = written[LIST].replace(">Orbit<", ">Orbit: Moon<");
    assert_eq!(again[LIST], new);
    assert_eq!(codes(&export(&written, &titled("Orbit: Moon"))), ["no-emulator"; 0]);
}

#[test]
fn a_file_that_cannot_be_read_stays_and_nothing_is_built_on_it() {
    let games = [game("Voyage.chd", &[(Field::Developer, "Moss")])];
    let broken = there(&[(LIST, &EDITED[..200]), ("Data/Platforms.xml", PLATFORMS)]);
    let rendered = export(&broken, &games);
    assert_eq!(rendered.files, [("Data/Platforms.xml".into(), PLATFORMS.into())]);
    assert_eq!(rendered.unreadable, [LIST]);
    let broken = there(&[(LIST, EDITED), ("Data/Platforms.xml", "<LaunchBox><Platform>")]);
    let rendered = export(&broken, &games);
    assert_eq!(rendered.files, []);
    assert_eq!(rendered.unreadable, ["Data/Platforms.xml", LIST]);
}

#[test]
fn a_platform_without_an_emulator_is_named_and_its_games_get_the_one_added_later() {
    let files = there(&[("Data/Platforms.xml", PLATFORMS)]);
    let games = [game("Orbit.chd", &[])];
    let rendered = export(&files, &games);
    assert_eq!(codes(&rendered), ["no-emulator"]);
    assert!(rendered.notes[0].text.contains("Sony Playstation"));
    let mut written = after(&files, &games);
    let emulators = "<LaunchBox><EmulatorPlatform><Emulator>e1</Emulator>\
                     <Platform>Sony Playstation</Platform></EmulatorPlatform></LaunchBox>";
    written.insert("Data/Emulators.xml".into(), emulators.into());
    assert!(after(&written, &games)[LIST].contains("<Emulator>e1</Emulator>"));
}

#[test]
fn a_platform_with_another_name_keeps_it() {
    let row = "<LaunchBox><Platform><Name>PS: Mine</Name><ScrapeAs>Sony Playstation</ScrapeAs>\
               </Platform></LaunchBox>";
    let files = there(&[("Data/Platforms.xml", row)]);
    let mine = ExportGame { folder: "PS_ Mine".into(), ..game("Orbit.chd", &[]) };
    let written = after(&files, &[mine]);
    assert!(written["Data/Platforms/PS_ Mine.xml"].contains("<Platform>PS: Mine</Platform>"));
    assert_eq!(written["Data/Platforms.xml"], row);
}
