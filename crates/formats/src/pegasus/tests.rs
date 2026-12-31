use super::*;
use crate::model::ExportGame;
use crate::rules;

/// The sample of the research card.
const SAMPLE: &str = "collection: Super Nintendo
shortname: snes
extensions: sfc, smc, zip
launch: retroarch -L snes9x_libretro \"{file.path}\"

game: Star Otter
file: Star Otter (USA).sfc
sort-by: Star Otter 01
developer: Example Works
genre: Platform
genre: Action
players: 1-2
release: 1994-06
rating: 80%
summary: An otter goes to space.
description:
  First paragraph.
  .
  Second paragraph.
assets.boxFront: media/Star Otter (USA)/boxFront.png
assets.video: media/Star Otter (USA)/video.mp4
x-vault-id: 01JABCDEF
";

fn field(text: &str, field: Field) -> Option<String> {
    value(field, &parse(text).entries)
}

fn game(entry: &str, fields: &[(Field, &str)]) -> ExportGame {
    ExportGame {
        system: "snes".into(),
        folder: "snes".into(),
        entry: entry.into(),
        fields: fields.iter().map(|(field, value)| (*field, value.to_string())).collect(),
        ..ExportGame::default()
    }
}

fn merged(old: &str, games: &[ExportGame]) -> String {
    let games: Vec<&ExportGame> = games.iter().collect();
    let target = rules::get("pegasus").unwrap();
    let write = |old: &str| {
        let new = render(target, "roms/snes", "collection: New\n", &games, Some(old.as_bytes()));
        String::from_utf8(new.unwrap().bytes).unwrap()
    };
    let new = write(old);
    assert_eq!(write(&new), new, "the second time");
    new
}

#[test]
fn pegasus_keys_and_values_follow_the_rules_of_its_parser() {
    let file = parse(
        "# a comment\n\
         Collection : Orbit Console\n\
         game: Lamp: Quest\n\
         \x20 # no comment\n\
         files:\n\tone.zip\n# between\n  two.zip\n\
         empty:\n\
         X-Shelf: Left\r\n\
         no colon here\n\
         : no key\n",
    );
    let entries: Vec<_> = file
        .entries
        .iter()
        .map(|e| (e.key.as_str(), e.values.join("|"), e.lines.clone()))
        .collect();
    assert_eq!(
        entries,
        [
            ("collection", "Orbit Console".into(), 1..2),
            ("game", "Lamp: Quest|# no comment".into(), 2..4),
            ("files", "one.zip|two.zip".into(), 4..8),
            ("x-shelf", "Left".into(), 9..10),
        ]
    );
    let skipped: Vec<_> = file.skipped.iter().map(|(n, text)| (*n, text.as_str())).collect();
    assert_eq!(skipped, [(8, "empty:"), (10, "no colon here"), (11, ": no key")]);
}

#[test]
fn pegasus_text_after_an_empty_line_is_skipped() {
    let file = parse("game: Orbit\ndescription:\n  One.\n\n  Two.\n   \n  Three.\n");
    assert_eq!(value(Field::Description, &file.entries[1..]).as_deref(), Some("One."));
    assert_eq!(file.skipped, [(4, "Two.".into()), (6, "Three.".into())]);
}

#[test]
fn a_pegasus_description_joins_its_lines_and_takes_a_dot_for_an_empty_one() {
    let read = |text| field(text, Field::Description);
    assert_eq!(read("description: One\n  two\n  .\n  three\n").unwrap(), "One two\n\nthree");
    assert_eq!(read("description: One\\ntwo, C:\\\\new\n").unwrap(), "One\ntwo, C:\\new");
    // Only a continuation line can be an empty line.
    assert_eq!(read("description: .\n").unwrap(), ".");
}

#[test]
fn a_description_is_the_same_after_pegasus_wrote_and_read_it() {
    for text in [
        "One line.",
        "First paragraph.\n\nSecond paragraph.",
        "One\ntwo\n\n\nthree\n\n\n\nfour\n\n\n\n\nfive",
        "# no comment\n\n#either\n\n- a: b\n  - c",
        "A dot\n\n.\n\nalone",
        ".",
        "A path C:\\new and C:\\\\new\\\nnext",
        "game: not a game\n\ncollection: neither",
    ] {
        let written = lines("description", Field::Description, text).unwrap();
        let file = parse(&format!("{written}game: Next\n"));
        assert_eq!(file.skipped, [], "{written}");
        assert_eq!(file.entries.len(), 2, "{written}");
        let read = value(Field::Description, &file.entries[..1]).unwrap();
        // One space keeps a backslash and a line break apart.
        assert_eq!(read, text.replace("\\\n", "\\ \n"), "{written}");
    }
    assert_eq!(
        lines("description", Field::Description, "One.\r\n\r\nTwo.").unwrap(),
        "description:\n  One.\n  .\n  Two.\n"
    );
}

#[test]
fn pegasus_details_have_the_form_of_the_vault() {
    let read = |line: &str| {
        let (key, _) = line.split_once(':').unwrap();
        let (field, _) = KEYS.into_iter().find(|(_, keys)| keys.contains(&key)).unwrap();
        super::value(field, &parse(line).entries)
    };
    for (line, expected) in [
        ("rating: 86%", Some("0.86")),
        ("rating: 0.86", Some("0.86")),
        ("rating: 7%", Some("0.07")),
        ("rating: 100%", Some("1")),
        ("rating: 1.0", Some("1")),
        ("rating: 0%", Some("0")),
        ("rating: 4/5", None),
        ("rating: 101%", None),
        ("rating: nan", None),
        ("release: 1994", Some("1994")),
        ("release: 1994-6", Some("1994-06")),
        ("release: 1994-06-30", Some("1994-06-30")),
        ("release: 1994-13", None),
        ("release: June 1994", None),
        ("players: 1-4", Some("1-4")),
        ("players: 2", Some("2")),
        ("players: many", None),
        ("genres:\n  Puzzle, Action\n  Racing", Some("Puzzle, Action; Racing")),
        ("sort_title: Orbit 2", Some("Orbit 2")),
    ] {
        assert_eq!(read(line).as_deref(), expected, "{line}");
    }
}

#[test]
fn a_rating_is_written_in_percent_or_as_it_is() {
    for (vault, line) in [
        ("0.86", "rating: 86%\n"),
        ("0.29", "rating: 29%\n"),
        ("1", "rating: 100%\n"),
        ("0", "rating: 0%\n"),
        ("0.875", "rating: 0.875\n"),
    ] {
        assert_eq!(lines("rating", Field::Rating, vault).as_deref(), Some(line));
        assert_eq!(field(line, Field::Rating).as_deref(), Some(vault));
    }
    assert_eq!(lines("rating", Field::Rating, "1.2"), None);
}

/// Every name of `PegasusAssets.cpp`.
#[test]
fn pegasus_artwork_is_known_by_each_of_its_names_and_by_their_start() {
    use MediaType::*;
    for (names, kind) in [
        ("boxfront boxFront box_front boxart2D boxart2d", Cover),
        ("boxback boxBack box_back", BackCover),
        ("boxspine boxSpine box_spine boxside boxSide box_side", Other),
        ("boxfull boxFull box_full box", Other),
        ("cartridge disc cart", PhysicalMedia),
        ("logo wheel", Logo),
        ("marquee", Marquee),
        ("bezel screenmarquee border", Bezel),
        ("panel cabinetleft cabinetLeft cabinet_left cabinetright cabinetRight", Other),
        ("tile banner steam steamgrid grid poster flyer", Other),
        ("background", Fanart),
        ("screenshot screenshots screenshot01 screenshot_menu", Screenshot),
        ("titlescreen", TitleScreen),
        ("video videos", Video),
    ] {
        for name in names.split(' ') {
            assert_eq!(asset(name).map(|(_, kind)| kind), Some(kind), "{name}");
        }
    }
    assert_eq!(asset("music"), None);
}

#[test]
fn a_pegasus_game_belongs_to_the_collections_above_it() {
    let file = parse("game: Zero\ncollection: A\ngame: One\nfile: 1\ncollection: B\ngame: Two\n");
    let games: Vec<_> = file.games().map(|game| (game.title(), game.collections)).collect();
    assert_eq!(games, [("Zero", 0), ("One", 1), ("Two", 2)]);
}

#[test]
fn metadata_files_have_two_names_and_their_endings() {
    for (name, is_it) in [
        ("metadata.pegasus.txt", true),
        ("metadata.txt", true),
        ("snes.metadata.txt", true),
        ("snes.metadata.pegasus.txt", true),
        ("mymetadata.txt", false),
        ("metadata.txt.bak", false),
    ] {
        assert_eq!(is_metadata_file(name), is_it, "{name}");
    }
}

#[test]
fn a_pegasus_file_that_says_the_same_stays_byte_for_byte() {
    let same = [
        (Field::Title, "Star Otter"),
        (Field::SortTitle, "Star Otter 01"),
        (Field::Developer, "Example Works"),
        (Field::Genre, "Platform; Action"),
        (Field::Players, "1-2"),
        (Field::ReleaseDate, "1994-06"),
        (Field::Rating, "0.8"),
        (Field::Description, "First paragraph.\n\nSecond paragraph."),
    ];
    let mut otter = game("Star Otter (USA).sfc", &same);
    let cover = "roms/snes/media/Star Otter (USA)/boxFront.png";
    otter.media.push((MediaType::Cover, cover.into()));
    assert_eq!(merged(SAMPLE, std::slice::from_ref(&otter)), SAMPLE);
    let windows = SAMPLE.replace('\n', "\r\n");
    assert_eq!(merged(windows.trim_end(), &[otter]), windows.trim_end());
}

#[test]
fn only_what_changed_in_the_vault_changes_in_a_pegasus_file() {
    let old = "# mine\ncollection: Super Nintendo\nlaunch: mine\n\n\
               game: Orbit\nFile: ./Orbit.sfc\ngenre: Racing\n# a comment\ngenres: Puzzle\n\
               release: soon\nrating: 50%\nlaunch: only this\nx-shelf: left\n\n\
               game: Tide\nfile: Tide.sfc\nrating: 10%\n";
    let fields = [
        (Field::Title, "Orbit: Two"),
        (Field::Genre, "Racing"),
        (Field::Rating, ""),
        (Field::ReleaseDate, "1998"),
        (Field::Developer, "Moss"),
    ];
    let new = "# mine\ncollection: Super Nintendo\nlaunch: mine\n\n\
               game: Orbit: Two\nFile: ./Orbit.sfc\ngenre: Racing\n# a comment\n\
               release: 1998\nlaunch: only this\nx-shelf: left\ndeveloper: Moss\n\n\
               game: Tide\nfile: Tide.sfc\nrating: 10%\n";
    assert_eq!(merged(old, &[game("Orbit.sfc", &fields)]), new);
    let windows = |text: &str| text.replace('\n', "\r\n");
    assert_eq!(merged(&windows(old), &[game("Orbit.sfc", &fields)]), windows(new));
}

#[test]
fn a_comment_inside_a_value_that_changes_stays() {
    let old =
        "collection: A\ngame: Orbit\nfile: Orbit.sfc\ndescription:\n  Old\n# keep me\n  text\n";
    let new = merged(old, &[game("Orbit.sfc", &[(Field::Description, "New")])]);
    assert_eq!(new, "collection: A\ngame: Orbit\nfile: Orbit.sfc\n# keep me\ndescription: New\n");
}

#[test]
fn a_summary_that_became_the_description_is_not_written_twice() {
    let old = "collection: A\n\ngame: Orbit\nfile: Orbit.sfc\nsummary: Short.\n";
    let with = |text| merged(old, &[game("Orbit.sfc", &[(Field::Description, text)])]);
    assert_eq!(with("Short."), old);
    assert_eq!(with("Long."), format!("{old}description: Long.\n"));
}

/// A game joins every collection above it, so at the end it would also be a hack.
#[test]
fn a_new_game_goes_below_the_first_collection_only() {
    let old = "collection: Super Nintendo\n\ngame: Orbit\nfile: Orbit.sfc\n\ncollection: Hacks\n\n\
               game: Drift\nfile: Drift.sfc";
    let new = "collection: Super Nintendo\n\ngame: Orbit\nfile: Orbit.sfc\n\ngame: Tide\n\
               file: Tide.sfc\n\ncollection: Hacks\n\ngame: Drift\nfile: Drift.sfc\n";
    assert_eq!(merged(old, &[game("Tide.sfc", &[])]), new);
}

#[test]
fn a_file_without_a_collection_gets_one_below_what_it_has() {
    assert_eq!(
        merged("# only a note", &[game("Tide.sfc", &[])]),
        "# only a note\n\ncollection: New\n\ngame: Tide\nfile: Tide.sfc\n"
    );
}

#[test]
fn our_picture_goes_before_the_others_and_replaces_an_older_one_of_ours() {
    let old = "collection: A\ngame: Orbit\nfile: Orbit.sfc\nassets.box_front:\n  mine.png\n  \
               media/Orbit/boxFront.jpg\nassets.logo: media/Orbit/logo.jpg\nassets.poster: p.png\n";
    let mut orbit = game("Orbit.sfc", &[]);
    for (kind, name) in [(MediaType::Cover, "boxFront.png"), (MediaType::Logo, "logo.png")] {
        orbit.media.push((kind, format!("roms/snes/media/Orbit/{name}")));
    }
    assert_eq!(
        merged(old, &[orbit]),
        "collection: A\ngame: Orbit\nfile: Orbit.sfc\n\
         assets.boxFront: media/Orbit/boxFront.png\nassets.box_front: mine.png\n\
         assets.logo: media/Orbit/logo.png\nassets.poster: p.png\n"
    );
}

#[test]
fn two_games_that_are_one_in_the_file_stay_one() {
    let old = b"collection: A\ngame: Orbit\nfiles:\n  Orbit 1.sfc\n  Orbit 2.sfc\n";
    let games = [
        game("Orbit 1.sfc", &[(Field::Title, "First")]),
        game("Orbit 2.sfc", &[(Field::Title, "Second")]),
    ];
    let target = rules::get("pegasus").unwrap();
    let games: Vec<&ExportGame> = games.iter().collect();
    let new = render(target, "roms/snes", "", &games, Some(old)).unwrap();
    assert!(String::from_utf8(new.bytes).unwrap().contains("game: First\nfiles:\n  Orbit 1.sfc\n"));
    assert_eq!(new.joined, [(1, "Orbit".to_string())]);
}

#[test]
fn a_pegasus_file_in_another_encoding_is_refused() {
    let target = rules::get("pegasus").unwrap();
    assert_eq!(render(target, "roms/snes", "", &[], Some(b"game: Oc\xe9an")), Err(NotText));
}

/// A name in a rule file that the reader doesn't know would be lost.
#[test]
fn the_pegasus_rules_use_names_that_are_read_again() {
    for target in rules::all().iter().filter(|target| target.product == "pegasus") {
        for (field, rule) in &target.fields {
            let keys = KEYS.iter().find(|(known, _)| known == field).map(|(_, keys)| *keys);
            assert!(keys.unwrap_or(&["game"]).contains(&rule.name.as_str()), "{field}");
        }
        for slot in &target.media {
            assert_eq!(asset(&slot.name).map(|(_, kind)| kind), Some(slot.from[0]));
        }
    }
}
