use super::*;

fn entry(file: &str, title: &str) -> MapEntry {
    MapEntry { file: file.into(), title: Some(title.into()), ..MapEntry::default() }
}

fn text(map: &MapFile) -> &str {
    std::str::from_utf8(&map.bytes).unwrap()
}

#[test]
fn the_card_fixture_round_trips() {
    let map = b"Drift.gba\tDrift: Night Run\n";
    let read = parse_map(Launcher::Minui, map);
    assert_eq!(read, [MapLine { file: "Drift.gba".into(), title: "Drift: Night Run".into() }]);
    let out = render_map(Launcher::Minui, map, &[entry("Drift.gba", &read[0].title)]);
    assert_eq!(out.bytes, map);
    assert!(out.shortened.is_empty());
}

#[test]
fn a_title_the_launcher_shows_anyway_gets_no_line() {
    let out = render_map(Launcher::Minui, b"", &[entry("Orbit (World) (Rev 1).gba", "Orbit")]);
    assert_eq!(out, MapFile::default());
}

#[test]
fn a_hand_written_line_survives_an_update() {
    let existing = b"\xef\xbb\xbfmine.gba\tMy Game\r\nodd line\r\nDrift.gba\tOld\r\n";
    let out = render_map(
        Launcher::Minui,
        existing,
        &[entry("Drift.gba", "New"), entry("Orbit.gba", "Moon")],
    );
    assert_eq!(text(&out), "mine.gba\tMy Game\nodd line\nDrift.gba\tNew\nOrbit.gba\tMoon\n");
}

#[test]
fn no_opinion_keeps_the_line_and_a_cleared_title_removes_it() {
    let existing = b"Drift.gba\tMine\n";
    let silent = MapEntry { file: "Drift.gba".into(), ..Default::default() };
    assert_eq!(render_map(Launcher::Minui, existing, &[silent]).bytes, existing);
    assert!(render_map(Launcher::Minui, existing, &[entry("Drift.gba", "Drift")]).bytes.is_empty());
}

#[test]
fn a_hidden_game_gets_a_title_that_starts_with_a_dot() {
    let hidden = MapEntry { file: "Orbit.gba".into(), hidden: true, ..MapEntry::default() };
    let out = render_map(Launcher::Minui, b"", std::slice::from_ref(&hidden));
    assert_eq!(text(&out), "Orbit.gba\t.Orbit\n");
    assert!(parse_map(Launcher::Minui, &out.bytes)[0].hidden());
    let kept = render_map(Launcher::Minui, b"Orbit.gba\tMy Orbit\n", &[hidden]);
    assert_eq!(text(&kept), "Orbit.gba\t.My Orbit\n");
}

#[test]
fn a_long_japanese_title_is_cut_at_a_whole_character_to_fit_the_line() {
    let out = render_map(Launcher::Minui, b"", &[entry("Orbit.gba", &"星".repeat(100))]);
    let line = text(&out).trim_end_matches('\n');
    assert!(line.len() <= 254 && line.len() > 250);
    assert!(line.ends_with('星'));
    assert_eq!(out.shortened, ["Orbit.gba"]);
}

#[test]
fn a_file_name_that_leaves_no_room_gets_no_line_and_is_reported() {
    let file = format!("{}.gba", "o".repeat(260));
    let out = render_map(Launcher::Minui, b"", &[entry(&file, "Moon")]);
    assert!(out.bytes.is_empty());
    assert_eq!(out.shortened, [file]);
}

#[test]
fn tabs_and_line_breaks_never_reach_the_file() {
    let out = render_map(
        Launcher::Minui,
        b"",
        &[entry("Orbit.gba", "Moon\tRun\nTwo"), entry("Blank.gba", " ")],
    );
    assert_eq!(text(&out), "Orbit.gba\tMoon Run Two\n");
}

#[test]
fn the_automatic_name_drops_types_brackets_and_sorting_numbers() {
    assert_eq!(display_name("Orbit (World) (Rev 1).gba"), "Orbit");
    assert_eq!(display_name("001) Drift [!].p8.png"), "Drift");
    assert_eq!(display_name("Dr. Orbit (USA).zip"), "Dr. Orbit");
    assert_eq!(display_name("(Proto).gba"), "(Proto)");
    assert_eq!(display_name("1942.gba"), "1942");
}

#[test]
fn the_tag_is_the_text_in_the_last_brackets() {
    assert_eq!(folder_tag("Game Boy Advance (MGBA)"), ("Game Boy Advance", "MGBA"));
    assert_eq!(folder_tag("Ports (New) (PORTS)"), ("Ports (New)", "PORTS"));
    assert_eq!(folder_tag("GBA"), ("GBA", "GBA"));
    assert!(is_hidden_name("map.txt") && is_hidden_name("Old.disabled"));
    assert!(!is_hidden_name("Orbit.gba"));
}

#[test]
fn a_collection_keeps_its_order_and_its_missing_paths() {
    let file = b"/Roms/Sony PlayStation (PS)/Voyage/Voyage.m3u\r\n\
/Roms/Game Boy Advance (GBA)/Drift.gba\n\n/Roms/Game Boy Advance (GBA)/Gone.gba\n";
    assert_eq!(
        parse_collection(file),
        [
            "/Roms/Sony PlayStation (PS)/Voyage/Voyage.m3u",
            "/Roms/Game Boy Advance (GBA)/Drift.gba",
            "/Roms/Game Boy Advance (GBA)/Gone.gba"
        ]
    );
}

/// other-android.md, "Fixture": the title is what Cannoli shows without a line too, but there it
/// adds `(Europe)` for a second game with that title.
#[test]
fn cannoli_gets_a_line_for_every_title_that_is_not_the_file_name() {
    let map = |file: &str, title: &str| {
        let out = render_map(Launcher::Cannoli, b"", &[entry(file, title)]);
        text(&out).to_string()
    };
    assert_eq!(map("Moss Kart (Europe).gba", "Moss Kart"), "Moss Kart (Europe).gba\tMoss Kart\n");
    assert_eq!(map("Orbit.gba", "Orbit"), "");
    assert_eq!(map("Orbit.p8.png", "Orbit"), "");
    // Dots neither hide a game nor go away, and a line can have any length.
    assert_eq!(map("Orbit.gba", "...Orbit"), "Orbit.gba\t...Orbit\n");
    let long = "星".repeat(200);
    assert_eq!(map("Orbit.gba", &long), format!("Orbit.gba\t{long}\n"));
}

/// `RomNaming.kt` and `ArtworkLookup.kt` of Cannoli at 7755e37.
#[test]
fn the_automatic_name_of_cannoli_drops_brackets_anywhere_but_no_numbers() {
    let name = |file| Launcher::Cannoli.display_name(file);
    assert_eq!(name("Orbit (World) (Rev 1).gba"), "Orbit");
    assert_eq!(name("Orbit (Proto) Two [!].gba"), "Orbit Two");
    assert_eq!(name("001) Drift.gba"), "001) Drift");
    assert_eq!(name("(Proto).gba"), "(Proto)");
    assert_eq!(name("Orbit (World.gba"), "Orbit (World");
    assert_eq!(name("Océan 海 (Fr).P8.PNG"), "Océan 海");
    assert_eq!(Launcher::Cannoli.stem("Orbit.p8.png"), "Orbit");
    assert_eq!(Launcher::Minui.stem("Orbit.p8.png"), "Orbit.p8");
}

/// `ArcadeTitleLookup.kt` of Cannoli at 7755e37: `readLines` ends a line at `\r` too, and both
/// parts are trimmed. MinUI reads up to `\n` and compares the exact file name.
#[test]
fn hand_written_lines_with_other_line_ends_survive_in_cannoli() {
    let map = b"Orbit.gba\tOld\rMine.gba\tHand\rOther.gba \t Too\r";
    let files = |launcher| {
        let lines = parse_map(launcher, map).into_iter();
        lines.map(|line| (line.file, line.title)).collect::<Vec<_>>()
    };
    let expected = [("Orbit.gba", "Old"), ("Mine.gba", "Hand"), ("Other.gba", "Too")];
    assert_eq!(files(Launcher::Cannoli), expected.map(|(a, b)| (a.into(), b.into())));
    assert_eq!(files(Launcher::Minui).len(), 1);
    let out = render_map(Launcher::Cannoli, map, &[entry("Orbit.gba", "New")]);
    assert_eq!(text(&out), "Orbit.gba\tNew\nMine.gba\tHand\nOther.gba \t Too\n");
}

/// Without a match the old line stayed, and Cannoli went on showing its title.
#[test]
fn a_line_that_cannoli_matches_despite_spaces_goes_when_the_title_is_the_file_name() {
    let out = |map: &[u8]| render_map(Launcher::Cannoli, map, &[entry("Orbit.gba", "Orbit")]);
    assert_eq!(out(b"Orbit.gba \tOld\n").bytes, b"");
    // Cannoli shows an empty title as nothing.
    assert_eq!(out(b"Orbit.gba\t\n").bytes, b"");
    let minui = render_map(Launcher::Minui, b"Orbit.gba \tOld\n", &[entry("Orbit.gba", "Orbit")]);
    assert_eq!(text(&minui), "Orbit.gba \tOld\n");
}
