//! What an export leaves of a person's own LaunchBox files. The records follow the research card
//! (cards/launchbox.md): its fixture, and the shape of files that LaunchBox wrote itself.

use crate::model::{Choices, ExportGame, Field, MediaType, Rendered};
use crate::rules;
use crate::write::{Destination, media_place, render, settle_folders, settle_titles};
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
    export_to(Path::new(ROOT), files, games)
}

fn export_to(root: &Path, files: &Files, games: &[ExportGame]) -> Rendered {
    let target = rules::get("launchbox").unwrap();
    let read = |path: &str| files.get(path).map(|text| text.clone().into_bytes());
    let names = |folder: &str| {
        let below = |path: &String| path.strip_prefix(folder)?.strip_prefix('/').map(Into::into);
        files.keys().filter_map(below).filter(|name: &String| !name.contains('/')).collect()
    };
    let destination =
        Destination { root, read: &read, files: &names, same: &|_, _| false, is_ours: &|_| false };
    let mut games = games.to_vec();
    let settled = settle_folders(target, &destination, &games.iter().collect::<Vec<_>>());
    for (game, settled) in games.iter_mut().zip(settled.unwrap()) {
        (game.folder, game.moved.games) = (settled.folder, settled.games);
    }
    let mut settled: Vec<&mut ExportGame> = games.iter_mut().collect();
    let mut notes = settle_titles(target, None, &destination, &mut settled);
    let mut rendered =
        render(target, None, None, &games, &Choices::default(), &destination).unwrap();
    notes.append(&mut rendered.notes);
    Rendered { notes, ..rendered }
}

/// The files after an export, and after a second one that changes nothing.
fn after(files: &Files, games: &[ExportGame]) -> Files {
    after_in(Path::new(ROOT), files, games)
}

fn after_in(root: &Path, files: &Files, games: &[ExportGame]) -> Files {
    let write = |files: &Files| {
        let rendered = export_to(root, files, games);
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

    // The person moved it into a platform of their own.
    let platforms = PLATFORMS.replace(
        "</LaunchBox>",
        "<Platform><Name>My Favourites</Name><Notes /></Platform></LaunchBox>",
    );
    let empty = there(&[("Data/Platforms.xml", &platforms)]);
    let mut moved = after(&empty, &[game("Orbit.chd", &[])]);
    let list = moved.remove(LIST).unwrap();
    moved.remove("Data/Parents.xml");
    moved.insert("Data/Platforms/My Favourites.xml".into(), list);
    assert_eq!(after(&moved, &[game("Orbit.chd", &[])]), moved);
    let written = after(&moved, &[game("Orbit.chd", &[(Field::Developer, "Moss")])]);
    assert!(written["Data/Platforms/My Favourites.xml"].contains("Moss"));
    assert_eq!(written.len(), moved.len());
}

#[test]
fn pictures_are_named_after_the_title_in_launchbox_or_the_id_of_a_shared_one() {
    let target = rules::get("launchbox").unwrap();
    let cover = target.media.iter().find(|slot| slot.from == [MediaType::Cover]).unwrap();
    let files = there(&[(LIST, EDITED), ("Data/Platforms.xml", PLATFORMS)]);
    let read = |path: &str| files.get(path).map(|text| text.clone().into_bytes());
    let destination = Destination {
        is_ours: &|_| false,
        root: Path::new(ROOT),
        read: &read,
        same: &|_, _| false,
        files: &|_| vec!["Sony Playstation.xml".into()],
    };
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

/// One platform file with these games: ID, title, file and more elements of each.
fn list_of(games: &[(&str, &str, &str, &str)]) -> String {
    let game = |(id, title, file, more): &(&str, &str, &str, &str)| {
        format!(
            "<Game><ID>{id}</ID><Title>{title}</Title><ApplicationPath>{file}</ApplicationPath>\
             {more}</Game>"
        )
    };
    format!("<LaunchBox>{}</LaunchBox>", games.iter().map(game).collect::<String>())
}

fn count(list: &str) -> usize {
    list.matches("<Game>").count()
}

#[test]
fn a_hack_with_the_file_name_of_the_original_keeps_its_details() {
    let hack = r"..\Roms\Hacks\Orbit.chd";
    let own = "<Developer>Fan</Developer><Notes>My hack.</Notes>";
    let list = list_of(&[(ID, "Orbit Kaizo", hack, own)]);
    let files = there(&[(LIST, &list), ("Data/Platforms.xml", PLATFORMS)]);
    let orbit = [game("Orbit.chd", &[(Field::Title, "Orbit"), (Field::Developer, "Moss")])];
    let rendered = export(&files, &orbit);
    assert_eq!(codes(&rendered), ["same-file-name", "no-emulator"]);
    assert!(rendered.notes[0].text.contains("Orbit Kaizo"), "{}", rendered.notes[0].text);
    let written = after(&files, &orbit);
    assert!(written[LIST].starts_with(list.strip_suffix("</LaunchBox>").unwrap()));
    assert_eq!(count(&written[LIST]), 2);
    assert!(written[LIST].contains(r"Games\Sony Playstation\Orbit.chd"));
}

/// With the title too it is the same game, but nobody knows whose details are better.
#[test]
fn a_game_known_by_its_file_name_and_title_gets_only_what_it_lacks() {
    let own = "<Developer>Fan</Developer><Notes></Notes>";
    let list = list_of(&[(ID, "The Orbit!", r"..\Roms\Orbit.chd", own)]);
    let files = there(&[(LIST, &list), ("Data/Platforms.xml", PLATFORMS)]);
    let fields =
        [(Field::Title, "Orbit"), (Field::Developer, "Moss"), (Field::Description, "A moon.")];
    let games = [game("Orbit.chd", &fields)];
    assert_eq!(codes(&export(&files, &games)), ["title-kept", "other-file"]);
    let expected = list.replace("<Notes></Notes>", "<Notes>A moon.</Notes>");
    assert_eq!(after(&files, &games)[LIST], expected);

    // Two of them: nobody can tell which one it is.
    let two = list_of(&[
        (ID, "Orbit", r"..\Roms\Orbit.chd", ""),
        ("b2", "Orbit", r"..\Old\Orbit.chd", ""),
    ]);
    let files = there(&[(LIST, &two), ("Data/Platforms.xml", PLATFORMS)]);
    assert_eq!(count(&after(&files, &games)[LIST]), 3);
}

/// The version behind a title that two games of the export share hides no game of the person's.
#[test]
fn a_game_of_the_person_is_known_and_keeps_its_title_when_the_export_adds_the_version() {
    let list = list_of(&[(ID, "Orbit", r"..\Roms\Orbit.chd", "")]);
    let files = there(&[(LIST, &list), ("Data/Platforms.xml", PLATFORMS)]);
    let with_version = |entry: &str, version: &str| ExportGame {
        plain_title: Some("Orbit".into()),
        ..game(entry, &[(Field::Title, &format!("Orbit ({version})"))])
    };
    let games = [with_version("Orbit.chd", "World"), with_version("Orbit hack.chd", "hack")];
    assert_eq!(codes(&export(&files, &games)), ["other-file", "no-emulator"]);
    let written = &after(&files, &games)[LIST];
    assert_eq!(count(written), 2);
    assert!(written.contains("<Title>Orbit</Title>"), "{written}");
    assert!(written.contains("<Title>Orbit (hack)</Title>"), "{written}");
}

#[test]
fn a_game_that_starts_another_file_now_belongs_to_that_file() {
    let files = there(&[("Data/Platforms.xml", PLATFORMS)]);
    let orbit = |by| game("Orbit.chd", &[(Field::Title, "Orbit"), (Field::Developer, by)]);
    let kite = game("Kite.chd", &[(Field::Title, "Kite"), (Field::Developer, "Reed")]);
    let mut written = after(&files, &[orbit("Moss")]);
    let list = written[LIST].replace("Orbit.chd", "Kite.chd");
    written.insert(LIST.into(), list);
    for games in [[kite.clone(), orbit("Fern")], [orbit("Fern"), kite]] {
        let list = &after(&written, &games)[LIST];
        assert_eq!(count(list), 2);
        let ids: Vec<&str> = list.split("<ID>").skip(1).map(|rest| &rest[..36]).collect();
        assert_ne!(ids[0], ids[1]);
        let (first, second) = list.split_once("</Game>").unwrap();
        assert!(first.contains("Kite.chd") && first.contains("Reed"), "{list}");
        assert!(second.contains("Orbit.chd") && second.contains("Fern"), "{list}");
    }
}

fn row(name: &str, more: &str) -> String {
    format!("<Platform><Name>{name}</Name><Notes />{more}</Platform>")
}

fn on(system: &str, folder: &str, entry: &str, fields: &[(Field, &str)]) -> ExportGame {
    ExportGame { system: system.into(), folder: folder.into(), ..game(entry, fields) }
}

/// The platforms and the number of games in each.
fn counts(files: &Files) -> Vec<(&str, usize)> {
    let lists = files.iter().filter_map(|(path, list)| {
        Some((path.strip_prefix("Data/Platforms/")?.strip_suffix(".xml")?, count(list)))
    });
    lists.collect()
}

#[test]
fn a_console_with_a_platform_of_another_name_gets_no_second_one() {
    let platforms = |rows: &[String]| format!("<LaunchBox>{}</LaunchBox>", rows.concat());
    let cases = [
        ("mame", "Arcade", "orbit.zip", vec!["MAME"]),
        ("cps2", "Arcade", "orbit.zip", vec!["Arcade Games", "Capcom Play System II"]),
        ("nes", "Nintendo Entertainment System", "o.nes", vec!["Nintendo Famicom"]),
        ("megadrive", "Sega Genesis", "o.md", vec!["Sega Genesis", "Sega Mega Drive"]),
        ("neogeo", "SNK Neo Geo AES", "orbit.zip", vec!["SNK Neo Geo AES", "SNK Neo Geo MVS"]),
    ];
    for (system, folder, entry, names) in cases {
        // The last platform has the game, once in its own folder and once outside.
        let last = names.last().unwrap();
        let rows: Vec<String> = names.iter().map(|name| row(name, "")).collect();
        for place in [format!(r"Games\{last}"), r"..\Roms".into()] {
            let list = list_of(&[("a1", "Orbit", &format!(r"{place}\{entry}"), "")]);
            let path = format!("Data/Platforms/{last}.xml");
            let files = there(&[(&path, &list), ("Data/Platforms.xml", &platforms(&rows))]);
            let games = [on(system, folder, entry, &[(Field::Title, "Orbit")])];
            assert_eq!(after(&files, &games), files, "{last}, {place}");
        }
        // A new game goes to the platform that has one of the vault's already.
        let there_already = format!(r"Games\{last}\{entry}");
        let list = list_of(&[("a1", "Orbit", &there_already, "")]);
        let path = format!("Data/Platforms/{last}.xml");
        let files = there(&[(&path, &list), ("Data/Platforms.xml", &platforms(&rows))]);
        let games =
            [on(system, folder, entry, &[]), on(system, folder, &format!("new {entry}"), &[])];
        assert_eq!(counts(&after(&files, &games)), [(*last, 2)]);
    }
}

#[test]
fn a_new_game_goes_to_the_first_of_several_platforms_and_the_note_names_them() {
    let scrape_as = "<ScrapeAs>Sony Playstation</ScrapeAs>";
    let rows = [row("PS US", scrape_as), row("PS JP", scrape_as)].concat();
    let files = there(&[("Data/Platforms.xml", &format!("<LaunchBox>{rows}</LaunchBox>"))]);
    let games = [game("Orbit.chd", &[]), game("Kite.chd", &[])];
    let rendered = export(&files, &games);
    assert_eq!(codes(&rendered), ["several-platforms", "no-emulator"]);
    assert!(rendered.notes[0].text.contains("PS JP, PS US. New games go to PS JP."));
    assert_eq!(counts(&after(&files, &games)), [("PS JP", 2)]);
}

#[test]
fn a_version_outside_launchbox_is_found_like_a_game() {
    let version = format!(
        "<AdditionalApplication><GameID>{ID}</GameID><ApplicationPath>..\\Roms\\Orbit (Japan).chd\
         </ApplicationPath><UseEmulator>true</UseEmulator></AdditionalApplication></LaunchBox>"
    );
    let list = list_of(&[(ID, "Orbit", r"..\Roms\Orbit (USA).chd", "")]);
    let list = list.replace("</LaunchBox>", &version);
    let files = there(&[(LIST, &list), ("Data/Platforms.xml", PLATFORMS)]);
    let title = [(Field::Title, "Orbit")];
    let games = [game("Orbit (USA).chd", &title), game("Orbit (Japan).chd", &title)];
    let drive = tempfile::tempdir().unwrap();
    let root = &drive.path().join("LaunchBox");
    for name in ["USA", "Japan"] {
        fixtures::write(drive.path(), &format!("Roms/Orbit ({name}).chd"), b"disc");
    }
    let rendered = export_to(root, &files, &games);
    assert_eq!(codes(&rendered), ["part-of-game", "other-file"]);
    assert!(rendered.notes[0].text.contains("isn't copied"), "{}", rendered.notes[0].text);
    assert_eq!(after_in(root, &files, &games), files);
    // The drive with the version is away, so the game comes with the export.
    assert_eq!(count(&after(&files, &games)[LIST]), 2);
}

#[test]
fn a_manual_or_tool_with_the_name_of_a_game_is_not_that_game() {
    let drive = tempfile::tempdir().unwrap();
    let root = &drive.path().join("LaunchBox");
    for (file, content, is_it) in [
        ("Orbit.pdf", "manual", false),
        ("Orbit.exe", "editor", false),
        ("Orbit (Disc 2).chd", "other disc", false),
        ("Orbit.chd", "", false),
        ("Orbit.chd", "disc", true),
        ("Orbit.zip", "archive", true),
    ] {
        fixtures::write(drive.path(), &format!("Roms/{file}"), content.as_bytes());
        let theirs = format!(r"..\Roms\{file}");
        let part = format!(
            "<AdditionalApplication><GameID>{ID}</GameID><ApplicationPath>{theirs}\
             </ApplicationPath></AdditionalApplication></LaunchBox>"
        );
        let own = list_of(&[(ID, "Orbit", &theirs, "")]);
        let with_part = list_of(&[(ID, "Orbit", r"..\Roms\Orbit Kaizo.chd", "")])
            .replace("</LaunchBox>", &part);
        for list in [own, with_part] {
            let files = there(&[(LIST, &list), ("Data/Platforms.xml", PLATFORMS)]);
            let written = after_in(root, &files, &[game("Orbit.chd", &[(Field::Title, "Orbit")])]);
            assert_eq!(count(&written[LIST]), if is_it { 1 } else { 2 }, "{file} in {list}");
        }
    }
    // A playlist is the game that starts its first disc.
    for (disc, games) in [(1, 1), (2, 2)] {
        let list = list_of(&[(ID, "Orbit", &format!(r"..\Roms\Orbit (Disc {disc}).chd"), "")]);
        let files = there(&[(LIST, &list), ("Data/Platforms.xml", PLATFORMS)]);
        let written = after(&files, &[game("Orbit.m3u", &[(Field::Title, "Orbit")])]);
        assert_eq!(count(&written[LIST]), games, "disc {disc}");
    }
}

#[test]
fn another_game_in_the_folder_of_a_game_keeps_its_details() {
    let platforms = format!("<LaunchBox>{}</LaunchBox>", row("Windows", ""));
    let path = "Data/Platforms/Windows.xml";
    let fields = [(Field::Title, "Tide"), (Field::Developer, "Moss")];
    let tide = [ExportGame {
        starts: Some("Tide/tide.exe".into()),
        ..on("windows", "Windows", "Tide", &fields)
    }];
    let reef = ("m", "Reef: The Expansion", r"Games\Windows\Tide\reef.exe", "<Notes>Mine.</Notes>");
    let reef_entry = list_of(&[reef]).replace("<LaunchBox>", "").replace("</LaunchBox>", "");
    let own = ("t", "Tide", r"Games\Windows\Tide\tide.exe", "");
    let chosen = ("t", "Tide", r"Games\Windows\Tide\bin\tide64.exe", "");
    for (games, expected) in
        [(vec![reef, own], 2), (vec![own, reef], 2), (vec![reef, chosen], 2), (vec![reef], 2)]
    {
        let list = list_of(&games);
        let files = there(&[(path, &list), ("Data/Platforms.xml", &platforms)]);
        let list = &after(&files, &tide)[path];
        assert!(list.contains(&reef_entry), "{list}");
        assert_eq!((count(list), list.matches("Moss").count()), (expected, 1), "{list}");
    }
}

#[test]
fn a_whole_path_into_launchbox_itself_is_the_same_file() {
    let file = |path: &str| {
        let slash = if cfg!(windows) { "\\" } else { "/" };
        format!("{ROOT}/Games/Sony Playstation/{path}").to_uppercase().replace(['\\', '/'], slash)
    };
    let file = |path: &str| match cfg!(windows) {
        true => file(path),
        false => format!("{ROOT}/Games/Sony Playstation/{path}"),
    };
    let list = list_of(&[
        (ID, "Voyage", &file("Voyage.chd"), ""),
        ("b2", "Voyage Hack", &file("x/../Hacks/Voyage.chd"), ""),
    ]);
    let files = there(&[(LIST, &list), ("Data/Platforms.xml", PLATFORMS)]);
    let games = [
        game("Voyage.chd", &[(Field::Title, "Voyage")]),
        game("Hacks/Voyage.chd", &[(Field::Title, "Voyage Hack")]),
    ];
    assert_eq!(codes(&export(&files, &games)), [""; 0]);
    assert_eq!(after(&files, &games), files);
}

#[test]
fn discs_that_the_person_has_as_games_stay_beside_the_playlist() {
    let disc = |number: u8| format!(r"Games\Sony Playstation\Voyage (Disc {number}).cue");
    let list =
        list_of(&[(ID, "Voyage (Disc 1)", &disc(1), ""), ("b2", "Voyage (Disc 2)", &disc(2), "")]);
    let files = there(&[(LIST, &list), ("Data/Platforms.xml", PLATFORMS)]);
    let games = [game("Voyage.m3u", &[(Field::Title, "Voyage")])];
    assert_eq!(codes(&export(&files, &games)), ["same-file-name", "no-emulator"]);
    let written = after(&files, &games);
    assert!(written[LIST].starts_with(list.strip_suffix("</LaunchBox>").unwrap()));
    assert_eq!(count(&written[LIST]), 3);
}

/// LaunchBox escapes `&` twice in some names.
#[test]
fn a_platform_with_an_escaped_name_gets_no_second_row() {
    let rows = |name: &str, more| {
        let row = row(name, "<ScrapeAs>Sony Playstation</ScrapeAs>");
        format!("<LaunchBox>{row}{more}</LaunchBox>")
    };
    let platforms = rows("Ones &amp;amp; Twos", "");
    let files = there(&[
        ("Data/Platforms.xml", &platforms),
        (
            "Data/Emulators.xml",
            "<LaunchBox><EmulatorPlatform><Emulator>e1</Emulator><Platform>Ones &amp; Twos\
             </Platform></EmulatorPlatform></LaunchBox>",
        ),
    ]);
    let written = after(&files, &[game("Orbit.chd", &[])]);
    assert_eq!(written["Data/Platforms.xml"], platforms);
    let list = &written["Data/Platforms/Ones & Twos.xml"];
    assert!(list.contains("<Platform>Ones &amp;amp; Twos</Platform>"), "{list}");
    assert!(list.contains("<Emulator>e1</Emulator>"), "{list}");
}

#[test]
fn a_parent_that_an_earlier_export_could_not_add_comes_later() {
    let files = there(&[("Data/Parents.xml", "<LaunchBox><Parent>")]);
    let games = [game("Orbit.chd", &[])];
    let rendered = export(&files, &games);
    assert_eq!(rendered.unreadable, ["Data/Parents.xml"]);
    let texts = rendered.files.into_iter().map(|(p, b)| (p, String::from_utf8(b).unwrap()));
    let written = after(&texts.collect(), &games);
    assert!(written["Data/Parents.xml"].contains("<PlatformName>Sony Playstation<"));
}

#[test]
fn a_day_or_hour_that_never_was_is_left_out() {
    let files = there(&[("Data/Platforms.xml", PLATFORMS)]);
    let written = |date: &str, played: &str| {
        let fields = [(Field::ReleaseDate, date), (Field::LastPlayed, played)];
        let list = after(&files, &[game("Orbit.chd", &fields)]).remove(LIST).unwrap();
        (list.contains("ReleaseDate"), list.contains("LastPlayedDate"))
    };
    assert_eq!(written("2000-02-29", "2024-06-09T23:59:59"), (true, true));
    for date in ["1998-02-31", "1900-02-29", "1998-13-01", "1998-00-10", "0000-01-01"] {
        assert_eq!(written(date, &format!("{date}T10:00:00")), (false, false), "{date}");
    }
    assert_eq!(written("1998-3-05", "2024-06-09T25:61:61"), (false, false));
}

#[test]
fn letters_that_xml_cannot_have_are_left_out() {
    let files = there(&[("Data/Platforms.xml", PLATFORMS)]);
    let text = "a\u{ffff}b\u{fffe}c\u{1}d]]>e";
    let list = after(&files, &[game("Orbit.chd", &[(Field::Description, text)])]);
    assert!(list[LIST].contains("<Notes>abcd]]&gt;e</Notes>"), "{}", list[LIST]);
}

#[test]
fn a_file_that_says_another_encoding_stays_as_it_is() {
    let first = "<?xml version=\"1.0\"";
    let games = [game("Voyage.chd", &[(Field::Developer, "Moss")])];
    for (encoding, is_read) in [("windows-1252", false), ("utf-8", true)] {
        let list = EDITED.replace(first, &format!("{first} encoding='{encoding}'"));
        let files = there(&[(LIST, &list), ("Data/Platforms.xml", PLATFORMS)]);
        let rendered = export(&files, &games);
        assert_eq!(rendered.unreadable.is_empty(), is_read, "{encoding}");
        assert_eq!(rendered.files.iter().any(|(path, _)| path == LIST), is_read, "{encoding}");
    }
}

#[test]
fn several_emulators_without_a_default_are_named_as_such() {
    let emulator = |id| {
        format!(
            "<EmulatorPlatform><Emulator>{id}</Emulator><Platform>Sony Playstation</Platform>\
             <Default>false</Default></EmulatorPlatform>"
        )
    };
    let emulators = format!("<LaunchBox>{}{}</LaunchBox>", emulator("e1"), emulator("e2"));
    let files = there(&[("Data/Platforms.xml", PLATFORMS), ("Data/Emulators.xml", &emulators)]);
    let rendered = export(&files, &[game("Orbit.chd", &[])]);
    assert_eq!(codes(&rendered), ["no-emulator"]);
    assert!(rendered.notes[0].text.starts_with("LaunchBox has several emulators and no default"));
}

#[test]
fn a_line_end_of_windows_in_a_description_is_no_change() {
    let kept = crate::launchbox::values::shown(Field::Description, "One.\r\nTwo.");
    assert_eq!(kept.as_deref(), Some("One.\r\nTwo."));
}

/// A game from `Digger/DIG.EXE` with its other files is a folder in the vault.
#[test]
fn a_game_that_is_a_folder_starts_with_the_program_in_it() {
    let digger = |starts: &str| ExportGame {
        starts: Some(starts.into()),
        ..on("dos", "MS-DOS", "Digger", &[(Field::Title, "Digger"), (Field::Developer, "Moss")])
    };
    let own = "<CommandLine>-x</CommandLine><RootFolder>..\\dos\\Digger</RootFolder>\
               <Developer>Moss</Developer>";
    let platforms = format!("<LaunchBox>{}</LaunchBox>", row("MS-DOS", ""));
    let path = "Data/Platforms/MS-DOS.xml";
    // The person has it already, in our folder or their own. Nothing of it changes.
    for file in [r"Games\MS-DOS\Digger\bin\DIG.EXE", r"..\dos\Digger\DIG.EXE"] {
        let list = list_of(&[(ID, "Digger", file, own)]);
        let files = there(&[(path, &list), ("Data/Platforms.xml", &platforms)]);
        assert_eq!(after(&files, &[digger("Digger/OTHER.EXE")]), files, "{file}");
    }

    let files = there(&[("Data/Platforms.xml", &platforms)]);
    let written = after(&files, &[digger("Digger/DIG.EXE")]);
    let list = &written[path];
    assert!(list.contains(r"<ApplicationPath>Games\MS-DOS\Digger\DIG.EXE</ApplicationPath>"));
    assert!(list.contains(r"<RootFolder>Games\MS-DOS\Digger</RootFolder>"), "{list}");
    // The person chooses another program there.
    let mut chosen = written.clone();
    chosen.insert(path.into(), list.replace("DIG.EXE", "DIGVGA.EXE"));
    assert_eq!(after(&chosen, &[digger("Digger/DIG.EXE")]), chosen);
    assert_eq!(codes(&export(&files, &[digger("")])), ["not-started", "no-emulator"]);
}

#[test]
fn the_program_of_a_folder_is_known_by_its_name_or_alone() {
    let start = |files: &[&'static str]| crate::write::start_of("x/Tide", files.iter().copied());
    assert_eq!(
        start(&["x/Tide/a.dat", "x/Tide/SETUP.EXE", "x/Tide/tide.exe"]),
        Some("x/Tide/tide.exe")
    );
    assert_eq!(start(&["x/Tide/GO.BAT", "x/Tide/dosbox/DOSBox.exe"]), Some("x/Tide/GO.BAT"));
    assert_eq!(start(&["x/Tide/ONE.EXE", "x/Tide/TWO.EXE"]), None);
    let eboot = "x/Tide/PS3_GAME/USRDIR/EBOOT.BIN";
    assert_eq!(start(&["x/Tide/PS3_GAME/ICON0.PNG", eboot]), Some(eboot));
    assert_eq!(start(&["x/Tide/code/orbit.rpx"]), Some("x/Tide/code/orbit.rpx"));
}
