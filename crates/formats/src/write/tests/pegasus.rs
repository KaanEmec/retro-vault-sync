use super::*;

const LIST: &str = "roms/snes/metadata.pegasus.txt";

fn titled(entry: &str, title: &str) -> ExportGame {
    super::titled("pegasus", "snes", entry, title)
}

/// The text is the sample of the research card without its launch line, which is the person's.
#[test]
fn pegasus_gets_one_file_per_console_with_relative_paths() {
    let otter = game(
        "pegasus",
        "snes",
        "Star Otter (USA).sfc",
        &[
            (Field::Title, "Star Otter"),
            (Field::SortTitle, "Star Otter 01"),
            (Field::Developer, "Example Works"),
            (Field::Genre, "Platform; Action"),
            (Field::Players, "1-2"),
            (Field::ReleaseDate, "1994-06"),
            (Field::Rating, "0.86"),
            (Field::Description, "First paragraph.\n\nSecond paragraph."),
        ],
    );
    let otter = with_media("pegasus", otter, MediaType::Cover, "png");
    let otter = with_media("pegasus", otter, MediaType::Video, "mp4");
    let lamp = titled("sub/Lamp Quest.zip", "Lamp: Quest");
    let lamp = with_media("pegasus", lamp, MediaType::Screenshot, "png");
    let orbit = super::titled("pegasus", "gba", "Orbit.gba", "Orbit");
    let mut card = Card::default();
    let rendered = card.update("pegasus", None, &[lamp, otter, orbit]);
    assert_eq!(paths(&rendered), ["roms/gba/metadata.pegasus.txt", LIST]);
    assert_eq!(rendered.notes, []);
    assert_eq!(
        card.text(LIST),
        "collection: Super Nintendo
shortname: snes

game: Star Otter
file: Star Otter (USA).sfc
sort-by: Star Otter 01
developer: Example Works
genre: Platform
genre: Action
players: 1-2
release: 1994-06
rating: 86%
description:
  First paragraph.
  .
  Second paragraph.
assets.boxFront: media/Star Otter (USA)/boxFront.png
assets.video: media/Star Otter (USA)/video.mp4

game: Lamp: Quest
file: sub/Lamp Quest.zip
assets.screenshot: media/sub/Lamp Quest/screenshot.png
"
    );
}

#[test]
fn a_metadata_txt_beside_ours_stays_and_its_collection_starts_our_games() {
    let theirs = "collection: SNES Games\nextensions: sfc\nlaunch: emulator {file.path}\n\n\
                  game: Mine\nfile: ./Tide.sfc\n";
    let mut card = Card::with(&[("roms/snes/metadata.txt", theirs)]);
    let rendered =
        card.update("pegasus", None, &[titled("Orbit.sfc", "Orbit"), titled("Tide.sfc", "Tide")]);
    assert_eq!(paths(&rendered), [LIST]);
    assert_eq!(card.text("roms/snes/metadata.txt"), theirs);
    assert!(
        card.text(LIST).starts_with("collection: SNES Games\nshortname: snes\n\ngame: Orbit\n")
    );
    assert_eq!(codes(&rendered), ["other-list"]);
    assert_eq!(
        rendered.notes[0].path.as_deref().unwrap(),
        std::path::Path::new("roms/snes/Tide.sfc")
    );
    assert!(rendered.notes[0].text.contains("metadata.txt"));
}

#[test]
fn a_new_game_below_another_collection_too_is_named() {
    let theirs = "collection: Best ones\n\ncollection: Super Nintendo\nlaunch: go\n";
    let mut card = Card::with(&[(LIST, theirs)]);
    let rendered = card.update("pegasus", None, &[titled("Orbit.sfc", "Orbit")]);
    assert_eq!(card.text(LIST), format!("{theirs}\ngame: Orbit\nfile: Orbit.sfc\n"));
    assert_eq!(codes(&rendered), ["other-collection"]);
    assert!(rendered.notes[0].text.contains("collection Best ones,"), "{:?}", rendered.notes);
    // None is known to be about the console, so the first one takes them.
    let theirs = "collection: Best ones\n\ncollection: Kids\n";
    let mut card = Card::with(&[(LIST, theirs)]);
    let rendered = card.update("pegasus", None, &[titled("Orbit.sfc", "Orbit")]);
    assert_eq!(codes(&rendered), ["other-collection"]);
    assert!(rendered.notes[0].text.contains("collection Best ones,"), "{:?}", rendered.notes);
    // The usual case has nothing to say.
    let mut card = Card::with(&[(LIST, "collection: Super Nintendo\n")]);
    let rendered = card.update("pegasus", None, &[titled("Orbit.sfc", "Orbit")]);
    assert_eq!(codes(&rendered), [""; 0]);
}

/// A link or a mapped drive can lead to our file, which the export doesn't see.
#[test]
fn an_entry_that_only_ends_like_a_game_of_ours_gets_one_note() {
    let entry = |file: &str| format!("\ngame: Theirs\nfile: {file}\n");
    let list = |files: &[&str]| {
        let entries = files.iter().map(|file| entry(file)).collect::<String>();
        format!("collection: Super Nintendo\n{entries}")
    };
    let games = [titled("Orbit.sfc", "Orbit"), titled("Tide.sfc", "Tide")];
    let mut card = Card::with(&[(LIST, &list(&["E:/Games/snes/orbit.sfc", "/mnt/snes/Tide.sfc"]))]);
    let rendered = card.update("pegasus", None, &games);
    assert_eq!(codes(&rendered), ["other-path"]);
    let text = &rendered.notes[0].text;
    assert!(text.contains("names E:/Games/snes/orbit.sfc and 1 more,"), "{text}");
    // Ours, a game of another console, and a file of its own that is there.
    let hack = "/storage/1/roms/snes/hacks/snes/Tide.sfc";
    let theirs = list(&["/storage/1/roms/./snes/Orbit.sfc", "E:/Games/nes/Tide.sfc", hack]);
    let mut card = Card::with(&[(LIST, &theirs), ("roms/snes/hacks/snes/Tide.sfc", "")]);
    assert_eq!(codes(&card.update("pegasus", None, &games)), [""; 0]);
    assert_eq!(card.text(LIST).matches("Orbit.sfc").count(), 1);
}

/// Before the export too, because nothing starts without it.
#[test]
fn the_person_hears_about_the_launch_line_before_the_export() {
    for id in ["pegasus", "pegasus-android"] {
        let target = target(id);
        assert!(target.before.iter().any(|text| text.contains("launch line")), "{id}");
        let example = target.help.iter().find_map(|text| text.split_once(" launch: "));
        let (_, example) = example.unwrap_or_else(|| panic!("{id} has no example"));
        assert!(example.contains("{file.path}"), "{id}");
    }
}

#[test]
fn a_file_of_pegasus_in_another_encoding_is_left_alone() {
    let mut card = Card::default();
    card.0.insert(LIST.into(), b"game: Oc\xe9an\n".to_vec());
    let rendered =
        card.render(target("pegasus"), None, &[titled("Orbit.sfc", "Orbit")], &Choices::default());
    assert_eq!((paths(&rendered), &rendered.unreadable[..]), (vec![], &[LIST.to_string()][..]));
}

#[test]
fn our_folders_join_those_in_the_settings_of_pegasus() {
    let games = [titled("Orbit.sfc", "Orbit"), super::titled("pegasus", "gba", "Tide.gba", "Tide")];
    let settings = ".config/pegasus-frontend/game_dirs.txt";
    let mine = "# my folders\n/mnt/games\n/home/ada/roms/snes/";
    let mut card = Card::with(&[(settings, mine)]);
    card.update("pegasus", Some("/home/ada"), &games);
    assert_eq!(card.text(settings), format!("{mine}\n/home/ada/roms/gba\n"));

    // Windows doesn't tell capitals and both kinds of slashes apart.
    let mine = "d:\\games\\ROMS\\snes\r\n";
    let mut card = Card::with(&[("config/game_dirs.txt", mine)]);
    card.update("pegasus", Some(r"D:\Games"), &games);
    assert_eq!(card.text("config/game_dirs.txt"), format!("{mine}D:/Games/roms/gba\r\n"));

    // An editor put a byte order mark before the first folder.
    let mine = "\u{feff}/home/ada/roms/gba\n/home/ada/roms/snes\n";
    let mut card = Card::with(&[(settings, mine)]);
    card.update("pegasus", Some("/home/ada"), &games);
    assert_eq!(card.text(settings), mine);

    // Pegasus was started here, but nobody chose a folder yet.
    let mut card = Card::with(&[("pegasus-frontend/settings.txt", "")]);
    card.update("pegasus-android", Some("/storage/1A2B-3C4D"), &games[..1]);
    let list = card.text("pegasus-frontend/game_dirs.txt");
    assert_eq!(list, "/storage/1A2B-3C4D/roms/snes\n");
}

#[test]
fn pegasus_needs_the_root_only_where_its_settings_are() {
    let games = [titled("Orbit.sfc", "Orbit")];
    // Any program can have a folder `config`.
    let card = Card::with(&[("config/settings.txt", "")]);
    assert_eq!(paths(&card.render(target("pegasus"), None, &games, &Choices::default())), [LIST]);

    let read = |_: &str| None;
    let files = |folder: &str| match folder {
        ".config/pegasus-frontend" => vec!["settings.txt".to_string()],
        _ => Vec::new(),
    };
    let destination = Destination {
        root: Path::new(""),
        read: &read,
        files: &files,
        same: &|_, _| false,
        is_ours: &|_| false,
    };
    let error =
        super::render(target("pegasus"), None, None, &games, &Choices::default(), &destination);
    assert!(matches!(error, Err(WriteError::DeviceRoot { .. })), "{error:?}");
}

#[test]
fn games_that_differ_in_their_file_type_have_artwork_of_their_own() {
    let slot = &target("pegasus").media[0];
    let place = |entry, shared| {
        media_place(target("pegasus"), slot, &titled(entry, "Lantern"), "png", shared)
    };
    assert_eq!(place("a/Lantern.zip", false), "roms/snes/media/a/Lantern/boxFront.png");
    assert_eq!(place("a/Lantern.zip", true), "roms/snes/media/a/Lantern.zip/boxFront.png");
}
