use super::*;

/// The lines of the research card, with a line of an old version that has 15 columns.
const HEADER: &str = "#Name;Title;Emulator;CloneOf;Year;Manufacturer;Category;Players;Rotation;Control;Status;DisplayCount;DisplayType;AltRomname;AltTitle;Extra;Buttons;Series;Language;Region;Rating\n";
const OTTER: &str =
    "Star Otter (USA);Star Otter;snes;;1993;Fable Soft;Platform;2;;;;;;;;;;;en;USA;\n";
const LAMP: &str = "lampq;\"Lamp Quest; Part 2\";mame;;1988;Fable Soft;Maze;1;90;joystick (4-way);good;1;raster;;;;2;;;;\n";

fn named(text: &str) -> Name {
    Name { text: text.into(), any_case: false }
}

fn title<'a>(name: &'a str, title: &'a str) -> Game<'a> {
    Game { name, fields: vec![(1, Field::Title, title)] }
}

fn first(line: &str) -> String {
    values(line).remove(0)
}

#[test]
fn attract_columns_count_by_position_and_a_comment_is_no_game() {
    assert_eq!(values(HEADER), [""; 0]);
    assert_eq!(values("\u{feff}#Name;Title"), [""; 0]);
    assert_eq!((values(""), values(" ; ")), (vec![], vec![]));
    let otter = values(OTTER);
    assert_eq!(otter.len(), 21);
    assert_eq!((otter[0].as_str(), otter[19].as_str()), ("Star Otter (USA)", "USA"));
    let lamp = values(LAMP);
    assert_eq!((lamp[1].as_str(), lamp[2].as_str()), ("Lamp Quest; Part 2", "mame"));
    assert_eq!(COLUMNS[16], "Buttons");
    assert_eq!(lamp[16], "2");
}

#[test]
fn attract_values_with_a_semicolon_or_a_quote_are_the_same_after_writing_and_reading() {
    let all = [
        "Lamp Quest; Part 2",
        "\"Lamp\" Quest",
        "The \"Lamp\"; Quest",
        "Lamp \"Quest\"",
        "Lamp; Quest\\",
        "Lamp\\\"; Quest",
        ";",
        "Océan; 海",
    ];
    for value in all {
        let line = format!("lampq;{};mame", written(value));
        assert_eq!(values(&line), ["lampq", value, "mame"], "{line}");
    }
    // As the card has it: only what needs quotes gets them.
    assert_eq!(written("Lamp Quest; Part 2"), "\"Lamp Quest; Part 2\"");
    assert_eq!(written("The \"Lamp\"; Quest"), "\"The \\\"Lamp\\\"; Quest\"");
    assert_eq!(written("Lamp \"Quest\""), "Lamp \"Quest\"");
}

#[test]
fn attract_a_raw_title_that_starts_with_a_quote_keeps_all_of_it() {
    assert_eq!(values("a;\"Lamp\" Quest;mame")[1], "\"Lamp\" Quest");
    assert_eq!(values("a;\"Lamp Quest;mame"), ["a", "\"Lamp Quest", "mame"]);
    assert_eq!(first("  \" lampq \" ;Lamp"), "lampq");
}

#[test]
fn attract_a_new_list_has_the_header_and_every_column() {
    let fields = vec![
        (1, Field::Title, "Star Otter"),
        (4, Field::ReleaseDate, "1993-05-02"),
        (5, Field::Publisher, "Fable Soft"),
        (6, Field::Genre, "Platform"),
        (7, Field::Players, "1-2"),
        (18, Field::Language, "en"),
        (19, Field::Region, "USA"),
    ];
    let list = merge_list("", &named("snes"), &[Game { name: "Star Otter (USA)", fields }], false);
    // The mark of the export is behind the last column that any version reads.
    let ours = OTTER.replace('\n', ";;;;\n");
    assert_eq!(list, format!("{HEADER}{ours}"));
    assert_eq!(names_of_the_person(&list, &named("snes")), HashSet::new());
    let theirs = names_of_the_person(OTTER, &named("snes"));
    assert_eq!(theirs, HashSet::from(["Star Otter (USA)".to_string()]));
}

#[test]
fn attract_a_list_keeps_other_lines_and_the_columns_that_the_vault_does_not_have() {
    let old = "#Name;Title\r\nmoss;Moss;other\r\nlampq;Lamp;mame;;1988;;;2P sim;90;joystick;good;1;raster;;;x;2;;;;18;320;240;60";
    let fields = vec![
        (1, Field::Title, "Lamp Quest; Part 2"),
        (4, Field::ReleaseDate, "1988-03"),
        (7, Field::Players, "1-2"),
    ];
    let new = merge_list(
        old,
        &named("mame"),
        &[Game { name: "lampq", fields }, title("orbit", "Orbit")],
        false,
    );
    let lines: Vec<&str> = new.split("\r\n").collect();
    assert_eq!(lines[..2], ["#Name;Title", "moss;Moss;other"]);
    // `2P sim` means the same two players, and says more.
    assert_eq!(
        lines[2],
        "lampq;\"Lamp Quest; Part 2\";mame;;1988;;;2P sim;90;joystick;good;1;raster;;;x;2;;;;18;320;240;60"
    );
    assert_eq!(lines[3], format!("orbit;Orbit;mame{}", ";".repeat(22)));
    assert_eq!(lines[4..], [""]);
}

#[test]
fn attract_a_list_with_the_same_details_keeps_its_bytes() {
    let old = "lampq; Lamp Quest ;mame;;1988\n";
    assert_eq!(merge_list(old, &named("mame"), &[title("lampq", "Lamp Quest")], false), old);
    // The same name of another emulator is another game.
    assert_eq!(
        merge_list(old, &named("fbneo"), &[title("lampq", "Lamp")], false).lines().count(),
        2
    );
}

#[test]
fn attract_a_cleared_title_becomes_the_file_name_and_a_line_break_a_space() {
    let list = merge_list("lampq;Lamp;mame\n", &named("mame"), &[title("lampq", "")], false);
    assert_eq!(list, "lampq;lampq;mame\n");
    let list =
        merge_list("lampq;Lamp;mame\n", &named("mame"), &[title("lampq", "Lamp\nQuest")], false);
    assert_eq!(list, "lampq;Lamp Quest;mame\n");
}

#[test]
fn attract_players_are_the_most_that_can_play() {
    let read = |text| read_value(Field::Players, text);
    assert_eq!(read("1").as_deref(), Some("1"));
    assert_eq!(read("2P sim").as_deref(), Some("1-2"));
    assert_eq!(read("4P alt / 2P sim").as_deref(), Some("1-4"));
    assert_eq!((read("0"), read("many")), (None, None));
    assert_eq!(shown_value(Field::Players, "1-4"), "4");
    assert_eq!(read_value(Field::ReleaseDate, "198?"), None);
    assert_eq!(read_value(Field::ReleaseDate, "1988").as_deref(), Some("1988"));
}

#[test]
fn attract_a_tag_file_keeps_its_lines_whichever_version_wrote_them() {
    let both = "lampq\norbit;mame\n";
    assert_eq!(merge_tags(both, &named("mame"), &[("lampq", true), ("orbit", true)], false), both);
    assert_eq!(
        merge_tags(both, &named("mame"), &[("moss", true)], false),
        "lampq\norbit;mame\nmoss;mame\n"
    );
    let old = "lampq\norbit;mame\norbit;fbneo\n";
    let cleared = [("lampq", false), ("orbit", false)];
    assert_eq!(merge_tags(old, &named("mame"), &cleared, false), "orbit;fbneo\n");
    // The tag of another emulator's game.
    assert_eq!(
        merge_tags("orbit;fbneo", &named("mame"), &[("orbit", true)], false),
        "orbit;fbneo\norbit;mame\n"
    );
}

fn emulator() -> Emulator<'static> {
    Emulator {
        root: "/home/ada/.attract",
        system: "Super Nintendo Entertainment System",
        games: "/home/ada/.attract/roms/snes".into(),
        types: vec![".sfc".into(), ".zip".into()],
        artwork: vec![
            ("snap", "/home/ada/.attract/artwork/snes/snap".into()),
            ("wheel", "/home/ada/.attract/artwork/snes/wheel".into()),
        ],
    }
}

#[test]
fn attract_an_emulator_file_of_the_person_keeps_its_command_and_gets_our_folders_behind() {
    let old = "# mine\nexecutable           snes9x\nargs                 \"[romfilename]\"\n\
               rompath              ../games/snes\nromext               .SFC;.smc\n\
               artwork    snap            ../snaps\nartwork    \"wheel\"           /home/ada/.attract/artwork/snes/wheel/\n";
    let new = merge_emulator(old, &emulator());
    assert_eq!(
        new,
        "# mine\nexecutable           snes9x\nargs                 \"[romfilename]\"\n\
         rompath              ../games/snes;/home/ada/.attract/roms/snes\nromext               .SFC;.smc;.zip\n\
         artwork    snap            ../snaps\nartwork    \"wheel\"           /home/ada/.attract/artwork/snes/wheel/\n\
         artwork    snap            /home/ada/.attract/artwork/snes/snap\n"
    );
    assert_eq!(merge_emulator(&new, &emulator()), new);
}

const SETTINGS: &str = "# Generated by Attract-Mode v2.7.0\n#\ndisplay\tArcade\n\tlayout               Moss\n\tromlist              mame\n\tin_cycle             yes\n\tin_menu              yes\n\nsound\n\tsound_volume         100\n";

#[test]
fn attract_a_display_is_added_once_and_nothing_else_in_the_settings_changes() {
    let Displays::Added(new) = add_display(SETTINGS, "Super Nintendo", &named("snes")) else {
        panic!("no display")
    };
    let ours = new.strip_prefix(SETTINGS).expect("the settings stay as they are");
    assert_eq!(
        ours,
        "display\tSuper Nintendo\n\tlayout               Moss\n\tromlist              snes\n\
         \tin_cycle             yes\n\tin_menu              yes\n\tfilter               All\n\
         \tfilter               Favourites\n\t\trule                 Favourite equals 1\n"
    );
    assert_eq!(add_display(&new, "Super Nintendo", &named("snes")), Displays::Same);
    assert_eq!(add_display(SETTINGS, "Arcade machines", &named("mame")), Displays::Same);
}

#[test]
fn attract_a_display_never_takes_the_name_of_another_and_needs_a_layout() {
    let Displays::Added(new) = add_display(SETTINGS, "arcade", &named("fbneo")) else {
        panic!("no display")
    };
    assert!(new.contains("\ndisplay\tarcade (2)\n"));
    let without = "general\n\tlanguage             en\n";
    assert_eq!(add_display(without, "Arcade", &named("mame")), Displays::NoLayout);
}

#[test]
fn attract_names_in_other_case_are_the_same_only_where_the_disk_says_so() {
    let list = "ORBIT;Orbit;MAME\n";
    let any = Name { text: "mame".into(), any_case: true };
    let games = [title("orbit", "Orbit")];
    assert_eq!(merge_list(list, &any, &games, true), list);
    assert_eq!(merge_list(list, &any, &games, false).lines().count(), 2);
    assert_eq!(merge_list(list, &named("mame"), &games, true).lines().count(), 2);
    // A line with the very name goes first.
    let both = "ORBIT;Orbit;mame\norbit;Old;mame\n";
    let new = merge_list(both, &any, &games, true);
    assert_eq!(new, "ORBIT;Orbit;mame\norbit;Orbit;mame\n");

    let tags = "ORBIT;MAME\n";
    assert_eq!(merge_tags(tags, &any, &[("orbit", true)], true), tags);
    assert_eq!(merge_tags(tags, &any, &[("orbit", false)], true), "");
    assert_eq!(merge_tags(tags, &any, &[("orbit", false)], false), tags);
    let settings = SETTINGS.replace("mame", "MAME");
    assert_eq!(add_display(&settings, "Arcade", &any), Displays::Same);
    assert_ne!(add_display(&settings, "Arcade", &named("mame")), Displays::Same);
}

#[test]
fn attract_the_program_takes_away_only_its_own_kinds_of_space() {
    let list = merge_list("", &named("mame"), &[title("Orbit\u{a0}", "Orbit")], false);
    assert_eq!(first(list.lines().nth(1).unwrap()), "Orbit\u{a0}");
    assert_eq!(merge_list(&list, &named("mame"), &[title("Orbit\u{a0}", "Orbit")], false), list);
}

#[test]
fn attract_the_last_line_with_the_folders_of_the_games_counts() {
    let old = "rompath roms/old\nrompath roms/new\nromext .sfc;.zip\n";
    let new = merge_emulator(old, &emulator());
    assert!(new.starts_with("rompath roms/old\nrompath roms/new;/home/ada/.attract/roms/snes\n"));
}

#[test]
fn attract_a_folder_of_the_library_is_known_however_it_is_written() {
    let merged = |root: &'static str, games: &str, old: &str| {
        let ours = Emulator { root, games: games.into(), artwork: vec![], ..emulator() };
        let old = format!("{old}\nromext .sfc;.zip\n");
        merge_emulator(&old, &ours) == old
    };
    let (windows, games) = (r"D:\Attract", r"D:\Attract\roms\snes");
    for old in ["$PROGDIR/roms/snes", r"$PROGDIR\roms\snes\", "roms/snes", r".\ROMS\snes"] {
        assert!(merged(windows, games, &format!("rompath {old}")), "{old}");
    }
    let elsewhere = "workdir C:/games\nrompath roms/snes";
    assert!(!merged(windows, games, elsewhere));
    let (home, games) = ("/home/ada/.attract", "/home/ada/.attract/roms/snes");
    for old in ["~/.attract/roms/snes", "$HOME/.attract/roms/snes/"] {
        assert!(merged(home, games, &format!("rompath {old}")), "{old}");
    }
    // There the program is in another folder than the library.
    assert!(!merged(home, games, "rompath $PROGDIR/roms/snes"));
    assert!(!merged(home, games, "rompath roms/snes"));
}
