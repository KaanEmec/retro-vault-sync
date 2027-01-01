//! What Steam ROM Manager reads, checked against its source at commit a026089. The real preview
//! of Steam ROM Manager was not run.

use super::*;
use crate::model::{MediaType, Rendered};
use crate::rules::{self, Target};
use crate::write::{Destination, WriteError, media_place, render};
use std::collections::BTreeMap;
use std::path::Path;

const LIST: &str = "Emulation/steam-rom-manager/manifests/retro-vault-sync.json";
const RETROARCH: &str = "Emulation/tools/launchers/retroarch.sh";

fn target() -> &'static Target {
    rules::get("steam-rom-manager").unwrap()
}

fn game(system: &str, entry: &str, title: &str) -> ExportGame {
    let row = systems::folders(&target().folders).unwrap().for_system(system).unwrap();
    ExportGame {
        system: system.into(),
        folder: row.name.into(),
        entry: entry.into(),
        fields: [(Field::Title, title.to_string())].into(),
        ..ExportGame::default()
    }
}

fn export(
    files: &BTreeMap<String, Vec<u8>>,
    root: &str,
    command: Option<&str>,
    games: &[ExportGame],
) -> Result<Rendered, WriteError> {
    let read = |path: &str| files.get(path).cloned();
    let names = |folder: &str| {
        let below = |path: &String| path.strip_prefix(folder)?.strip_prefix('/').map(String::from);
        files.keys().filter_map(below).filter(|name| !name.contains('/')).collect()
    };
    let consoles = Default::default();
    render(
        target(),
        Some(root),
        command,
        games,
        &consoles,
        &Destination {
            root: Path::new(""),
            read: &read,
            files: &names,
            same: &|_, _| false,
            is_ours: &|_| false,
        },
    )
}

/// The list's entries, without the keys that only the app reads.
fn entries(rendered: &Rendered) -> Vec<Value> {
    let (_, bytes) = rendered.files.iter().find(|(path, _)| path == LIST).expect("a list");
    let items = read(bytes).unwrap().into_iter().map(|mut item| {
        item.remove(FILE);
        item.remove(WRITTEN);
        Value::Object(item)
    });
    items.collect()
}

fn emudeck() -> BTreeMap<String, Vec<u8>> {
    [(RETROARCH.to_string(), b"#!/usr/bin/env bash\n".to_vec())].into()
}

#[test]
fn steam_srm_list_has_the_keys_of_the_manual_parser() {
    let out = export(&emudeck(), "/home/deck", None, &[game("snes", "Otter.sfc", "Star Otter")]);
    // manual.parser.ts lines 45-52 read these five keys of each entry.
    let expected = json!([{
        "title": "Star Otter",
        "target": "/home/deck/Emulation/tools/launchers/retroarch.sh",
        "startIn": "",
        "launchOptions": "-L snes9x '/home/deck/Emulation/roms/snes/Otter.sfc'",
        "appendArgsToExecutable": false,
    }]);
    assert_eq!(Value::Array(entries(&out.unwrap())), expected);
}

#[test]
fn steam_srm_titles_with_quotes_and_spaces_start_the_right_file() {
    let games = [
        game("snes", "Drift & Run \"2\" (USA).sfc", "Drift & Run \"2\""),
        game("snes", "Otter's Day $HOME `x`.sfc", "Otter's Day"),
        game("psx", "Sea/Voyage  Two.m3u", "Voyage: Two"),
    ];
    // Steam runs the command through sh outside Windows (srm-launch.sh line 83), so the path is
    // one word in single quotes, and a single quote in it is closed, escaped and opened again.
    let out = export(&emudeck(), "/run/media/deck/SD Card", None, &games).unwrap();
    let options: Vec<Value> = entries(&out).iter().map(|e| e["launchOptions"].clone()).collect();
    let roms = "/run/media/deck/SD Card/Emulation/roms";
    assert_eq!(
        options,
        [
            format!("-L mednafen_psx '{roms}/psx/Sea/Voyage  Two.m3u'"),
            format!("-L snes9x '{roms}/snes/Drift & Run \"2\" (USA).sfc'"),
            format!(r"-L snes9x '{roms}/snes/Otter'\''s Day $HOME `x`.sfc'"),
        ]
    );
    let titles: Vec<Value> = entries(&out).iter().map(|e| e["title"].clone()).collect();
    assert_eq!(titles, ["Voyage - Two", "Drift & Run '2'", "Otter's Day"]);

    // Windows names can't hold `"`, so double quotes are enough, and the program gets its own.
    let command = r#""C:\Program Files\RetroArch\retroarch.exe" -L {core} "{file}""#;
    let games = [game("snes", "Otter's Day (USA).sfc", "Otter's Day")];
    let out = export(&BTreeMap::new(), r"D:\Games", Some(command), &games).unwrap();
    let entry = &entries(&out)[0];
    assert_eq!(entry["target"], r"C:\Program Files\RetroArch\retroarch.exe");
    assert_eq!(
        entry["launchOptions"],
        r#"-L snes9x "D:\Games\Emulation\roms\snes\Otter's Day (USA).sfc""#
    );
}

#[test]
fn steam_srm_a_command_is_split_as_steam_rom_manager_splits_it() {
    let parse = |text| Command::parse(text).unwrap();
    assert_eq!(
        parse("/usr/bin/retroarch -L {core}"),
        Command { program: "/usr/bin/retroarch".into(), arguments: "-L {core} {file}".into() }
    );
    assert_eq!(
        parse(r#"  "/opt/My Emu/run" --full '{file}' --x"#),
        Command { program: "/opt/My Emu/run".into(), arguments: "--full {file} --x".into() }
    );
    assert_eq!(parse("/usr/bin/mednafen").arguments, "{file}");
    assert_eq!(Command::parse("  "), Err("The command needs a program first."));
    assert_eq!(Command::parse("\"/no/end"), Err("The quote before the program isn't closed."));
}

#[test]
fn steam_srm_a_file_name_never_runs_as_part_of_the_command() {
    // The quoted file has to be a word of its own, or the shell would run what its name holds.
    for command in [
        r#"/usr/bin/x "--rom={file}""#,
        "/usr/bin/x --rom={file}",
        "/usr/bin/x '{file}.sfc'",
        r#"/usr/bin/x "-a {file}""#,
        "/usr/bin/x '-a {file}",
        r"/usr/bin/x \{file}",
    ] {
        assert!(Command::parse(command).unwrap_err().contains("{file} on its own"), "{command}");
    }
    let games = [game("snes", "a.sfc", "A")];
    let error = export(&emudeck(), "/home/deck", Some(r#"/usr/bin/x "--rom={file}""#), &games);
    assert!(matches!(error, Err(WriteError::LaunchCommand { why: Some(_), .. })), "{error:?}");

    // What the shell makes of the launch options is the file, whatever its name.
    let command = Command::parse("printf %s {file}").unwrap();
    for name in [
        "a $(touch /tmp/pwned) b.sfc",
        "a `touch /tmp/pwned` b.sfc",
        "$HOME and ${PATH}.sfc",
        "a; touch /tmp/pwned.sfc",
        "two\nlines.sfc",
        r#"a "quoted" \ name.sfc"#,
        "it's.sfc",
    ] {
        let file = format!("/home/deck/Emulation/roms/snes/{name}");
        let options = command.options(&file, None, false).unwrap();
        #[cfg(unix)]
        {
            let script = format!("{} {options}", command.program);
            let out = std::process::Command::new("sh").args(["-c", &script]).output().unwrap();
            assert_eq!(String::from_utf8(out.stdout).unwrap(), file);
        }
        assert!(options.starts_with("%s '"), "{options}");
    }
    // Windows names can't hold `"`, so a path with one is no file there.
    assert_eq!(command.options(r#"D:\a"b.sfc"#, None, true), Err(Unfit::Quote));

    // Steam ROM Manager puts the program in `"…"`, where the shell would expand these.
    for root in ["/home/$USER", "/home/`id`", r#"/home/a"b"#, r"/home/a\b"] {
        let error = export(&emudeck(), root, None, &games).unwrap_err();
        assert!(matches!(error, WriteError::DeviceRoot { why: Some(_), .. }), "{root}");
    }
}

#[test]
fn steam_srm_without_a_known_setup_the_export_asks_for_the_command() {
    let games = [game("snes", "Otter.sfc", "Otter")];
    for (root, example) in [
        ("/home/deck", "/usr/bin/retroarch -L {core} {file}"),
        (r"D:\Games", r#""C:\RetroArch-Win64\retroarch.exe" -L {core} {file}"#),
    ] {
        let error = export(&BTreeMap::new(), root, None, &games).unwrap_err();
        let name = target().name.clone();
        let expected = WriteError::LaunchCommand { target: name, example, why: None };
        assert_eq!(error, expected);
    }
    // EmuDeck's program, where the computer with Steam has it.
    let out = export(&emudeck(), "/run/media/mmcblk0p1", None, &games).unwrap();
    let program = "/run/media/mmcblk0p1/Emulation/tools/launchers/retroarch.sh";
    assert_eq!(entries(&out)[0]["target"], program);
    // The person's command wins over the setup.
    let out = export(&emudeck(), "/home/deck", Some("/usr/bin/retroarch -L {core}"), &games);
    assert_eq!(entries(&out.unwrap())[0]["target"], "/usr/bin/retroarch");
    // A path that isn't whole means nothing to Steam.
    let error = export(&emudeck(), "Games", None, &games).unwrap_err();
    assert!(matches!(error, WriteError::DeviceRoot { .. }), "{error}");
}

#[test]
fn steam_srm_games_that_share_a_title_get_the_mark_of_their_console() {
    let mut games = [
        game("snes", "Otter (USA).sfc", "Star Otter"),
        game("gba", "Otter.gba", "Star Otter"),
        game("snes", "Otter (Europe).sfc", "star otter"),
        game("snes", "Lamp.sfc", "Lamp Quest"),
    ];
    let mut all: Vec<&mut ExportGame> = games.iter_mut().collect();
    let changed = unique_titles(&mut all, |_| None);
    let titles: Vec<&str> = games.iter().map(|game| game.fields[&Field::Title].as_str()).collect();
    assert_eq!(
        titles,
        ["Star Otter (SNES) (2)", "Star Otter (GBA)", "star otter (SNES)", "Lamp Quest"]
    );
    assert_eq!(changed.len(), 3);
    // Titles that are unique stay, so a second time changes nothing.
    let mut all: Vec<&mut ExportGame> = games.iter_mut().collect();
    assert!(unique_titles(&mut all, |_| None).is_empty());

    // The order of the games doesn't matter.
    let mut reversed = [
        game("snes", "Otter (Europe).sfc", "star otter"),
        game("gba", "Otter.gba", "Star Otter"),
        game("snes", "Otter (USA).sfc", "Star Otter"),
    ];
    let mut all: Vec<&mut ExportGame> = reversed.iter_mut().collect();
    unique_titles(&mut all, |_| None);
    assert_eq!(reversed[2].fields[&Field::Title], "Star Otter (SNES) (2)");
}

/// A new title would make a new shortcut, without what Steam keeps of the old one.
#[test]
fn steam_srm_a_title_in_the_list_stays_when_its_version_comes_or_goes() {
    let plain = |entry: &str, version: &str| {
        let mut game = game("snes", entry, "Star Otter");
        game.fields.insert(Field::Revision, version.into());
        game
    };
    let longer = |entry: &str, version: &str| {
        let mut game = plain(entry, version);
        game.fields.insert(Field::Title, format!("Star Otter ({version})"));
        game.plain_title = Some("Star Otter".into());
        game
    };
    let listed = |game: &ExportGame| match game.entry.as_str() {
        "a.sfc" => Some("Star Otter"),
        "b.sfc" => Some("Star Otter (SNES)"),
        "c.sfc" => Some("Star Otter (hack)"),
        _ => None,
    };
    let mut games = [
        longer("a.sfc", "World"),
        longer("b.sfc", "Beta"),
        plain("c.sfc", "hack"),
        longer("d.sfc", "Rev 1"),
    ];
    for _ in 0..2 {
        unique_titles(&mut games.iter_mut().collect::<Vec<_>>(), listed);
        let titles: Vec<&str> = games.iter().map(|g| g.fields[&Field::Title].as_str()).collect();
        let expected =
            ["Star Otter", "Star Otter (SNES)", "Star Otter (hack)", "Star Otter (Rev 1)"];
        assert_eq!(titles, expected);
        let told_apart = games.iter().filter(|game| game.plain_title.is_some()).count();
        assert_eq!(told_apart, 1);
    }
}

#[test]
fn steam_srm_titles_in_the_list_stay_when_other_games_come_along() {
    fn titles(files: &mut BTreeMap<String, Vec<u8>>, games: &[ExportGame]) -> Vec<String> {
        let out = export(files, "/home/deck", None, games).unwrap();
        files.extend(out.files.clone());
        let mut titles: Vec<String> =
            entries(&out).iter().map(|entry| entry["title"].as_str().unwrap().into()).collect();
        titles.sort();
        titles
    }
    let mut files = emudeck();
    let usa = game("snes", "Otter (USA).sfc", "Star Otter");
    assert_eq!(titles(&mut files, std::slice::from_ref(&usa)), ["Star Otter"]);
    // A new game with the same title gets the mark, and the one in the list keeps its title.
    let gba = game("gba", "Otter.gba", "Star Otter");
    let world = game("snes", "Otter (World).sfc", "Star Otter");
    assert_eq!(
        titles(&mut files, &[usa.clone(), gba.clone(), world.clone()]),
        ["Star Otter", "Star Otter (GBA)", "Star Otter (SNES)"]
    );
    // One that sorts first doesn't take the title of another.
    let europe = game("snes", "Otter (Europe).sfc", "Star Otter");
    assert_eq!(
        titles(&mut files, &[europe.clone(), usa.clone(), gba.clone(), world.clone()]),
        ["Star Otter", "Star Otter (GBA)", "Star Otter (SNES)", "Star Otter (SNES) (2)"]
    );
    let list = read(&files[LIST]).unwrap();
    let title_of = |file: &str| {
        let item = list.iter().find(|item| item[FILE].as_str().unwrap().ends_with(file));
        item.unwrap()["title"].as_str().unwrap().to_string()
    };
    assert_eq!(title_of("(USA).sfc"), "Star Otter");
    assert_eq!(title_of("(World).sfc"), "Star Otter (SNES)");
    assert_eq!(title_of("(Europe).sfc"), "Star Otter (SNES) (2)");
    // A title changed in the vault replaces the one in the list.
    let renamed = game("snes", "Otter (USA).sfc", "Star Otter Deluxe");
    let all = [renamed, gba, world, europe];
    assert!(titles(&mut files, &all).contains(&"Star Otter Deluxe".into()));
}

#[test]
fn steam_srm_finds_each_picture_by_the_title_in_the_list() {
    let mut otter = game("snes", "Otter.sfc", "Star Otter: \"Return\" <Night> / Day?");
    for kind in [MediaType::Cover, MediaType::Screenshot, MediaType::Fanart, MediaType::Logo] {
        let slot = target().media.iter().find(|slot| slot.from.contains(&kind)).unwrap();
        otter.media.push((kind, media_place(target(), slot, &otter, "png", false)));
    }
    let out = export(&emudeck(), "/home/deck", None, std::slice::from_ref(&otter)).unwrap();
    let title = entries(&out)[0]["title"].as_str().unwrap().to_string();
    assert_eq!(title, "Star Otter - 'Return' Night - Day");
    // The parser's glob `<folder>/tall/${title}.@(png|jpg)` names these files (file-parser.ts
    // lines 1373-1392): the title escaped for glob matches the very same name.
    let folders = ["tall", "long", "hero", "logo"];
    let expected: Vec<String> = folders
        .iter()
        .map(|folder| format!("Emulation/steam-rom-manager/{folder}/{title}.png"))
        .collect();
    let paths: Vec<&String> = otter.media.iter().map(|(_, path)| path).collect();
    assert_eq!(paths, expected.iter().collect::<Vec<_>>());
    assert!(out.files.iter().all(|(path, _)| path == LIST), "only the list is rendered");
}

#[test]
fn steam_srm_titles_hold_only_what_a_file_name_and_the_glob_keep() {
    assert_eq!(title("Voyage: Two"), "Voyage - Two");
    assert_eq!(title("A:B/C\\D|E"), "A-B-C-D-E");
    assert_eq!(title("Who? <*>"), "Who");
    assert_eq!(title("Dr. Moss\tand\nmore."), "Dr. Moss and more");
    assert_eq!(title("[b] (USA) {x} & !"), "[b] (USA) {x} & !");
    // Names that Windows reserves, and names too long for a picture.
    assert_eq!(title("Con"), "Con_");
    assert_eq!(title("aux.Moss"), "aux_.Moss");
    assert_eq!(title("COM1"), "COM1_");
    assert_eq!(title("Conquest"), "Conquest");
    assert_eq!(title(&"é".repeat(150)), "é".repeat(100));
    let nameless = game("snes", "Sea/Tide [b].sfc", "");
    assert_eq!(title_of(&nameless), "Tide [b]");
}

#[test]
fn steam_srm_entries_only_the_list_has_stay_and_a_second_export_changes_nothing() {
    let mine = r#"[{"title": "Mine", "target": "/mine", "launchOptions": "", "x": 1}]"#;
    let mut files = emudeck();
    files.insert(LIST.into(), mine.into());
    let games = [game("snes", "Otter.sfc", "Otter")];
    let first = export(&files, "/home/deck", None, &games).unwrap();
    let list = entries(&first);
    assert_eq!(list.len(), 2);
    assert_eq!(list[0], json!({"title": "Mine", "target": "/mine", "launchOptions": "", "x": 1}));
    files.extend(first.files.clone());
    assert_eq!(export(&files, "/home/deck", None, &games).unwrap().files, first.files);

    // A new title for the same file changes its entry, and what the person set there stays.
    let text = String::from_utf8(first.files[0].1.clone()).unwrap();
    let text = text.replace("\"startIn\": \"\"", "\"startIn\": \"/x\"");
    files.insert(LIST.into(), text.into_bytes());
    let renamed = [game("snes", "Otter.sfc", "Otter Two")];
    let list = entries(&export(&files, "/home/deck", None, &renamed).unwrap());
    assert_eq!(list.len(), 2);
    assert_eq!(
        (list[1]["title"].as_str(), list[1]["startIn"].as_str()),
        (Some("Otter Two"), Some("/x"))
    );
}

#[test]
fn steam_srm_a_list_that_cant_be_read_stays_as_it_is() {
    let mut files = emudeck();
    files.insert(LIST.into(), b"not json".to_vec());
    let out = export(&files, "/home/deck", None, &[game("snes", "Otter.sfc", "Otter")]).unwrap();
    assert!(out.files.is_empty());
    assert_eq!(out.unreadable, [LIST]);
}

#[test]
fn steam_srm_games_steam_couldnt_start_are_left_out_and_named() {
    let long = "o".repeat(230);
    let games = [
        game("snes", &format!("{long}.sfc"), "Long"),
        // EmuDeck's table names a program of its own for this console, not a core.
        game("switch", "Moss.nsp", "Moss"),
        game("snes", "Otter.sfc", "Otter"),
    ];
    let out = export(&emudeck(), "/home/deck", None, &games).unwrap();
    assert_eq!(entries(&out).len(), 1);
    let notes: Vec<(&str, String)> = out
        .notes
        .iter()
        .map(|note| (note.code.as_str(), note.path.as_ref().unwrap().display().to_string()))
        .collect();
    assert_eq!(
        notes,
        [
            ("not-started", format!("Emulation/roms/snes/{long}.sfc")),
            ("not-started", "Emulation/roms/switch/Moss.nsp".to_string()),
        ]
    );
    // A command without a core starts every console.
    let out = export(&emudeck(), "/home/deck", Some("/usr/bin/ryujinx"), &games[1..2]).unwrap();
    assert_eq!(entries(&out)[0]["launchOptions"], "'/home/deck/Emulation/roms/switch/Moss.nsp'");
}

#[test]
fn steam_srm_says_when_an_entry_already_in_the_list_has_the_same_title_and_program() {
    let codes = |program: &str| {
        let other = json!([{"title": "Otter", "target": program, "romFile": "/old"}]);
        let mut files = emudeck();
        files.insert(LIST.into(), other.to_string().into());
        let out = export(&files, "/home/deck", None, &[game("snes", "Otter.sfc", "Otter")]);
        let notes = out.unwrap().notes.into_iter().map(|note| note.code);
        notes.collect::<Vec<_>>()
    };
    assert_eq!(codes("/home/deck/Emulation/tools/launchers/retroarch.sh"), ["shared-title"]);
    // Steam ROM Manager tells them apart by their program too.
    assert!(codes("/usr/bin/mednafen").is_empty());
}

#[test]
fn steam_srm_a_new_command_reaches_untouched_entries_and_one_the_person_changed_stays() {
    let games = [game("snes", "Otter.sfc", "Otter"), game("snes", "Lamp.sfc", "Lamp")];
    let mut files = BTreeMap::new();
    let first = export(&files, "/home/deck", Some("/usr/bin/retroarch -L {core}"), &games);
    files.extend(first.unwrap().files);
    // The person changes Otter's command in the list.
    let text = String::from_utf8(files[LIST].clone()).unwrap();
    let otter = "-L snes9x '/home/deck/Emulation/roms/snes/Otter.sfc'";
    let changed = text.replacen(
        &format!("\"launchOptions\": \"{otter}\""),
        r#""launchOptions": "-L bsnes""#,
        1,
    );
    assert_ne!(changed, text);
    files.insert(LIST.into(), changed.into_bytes());

    let command = |out: &Rendered, file: &str| {
        let list = read(&out.files[0].1).unwrap();
        let item = list.iter().find(|item| item[FILE].as_str().unwrap().ends_with(file)).unwrap();
        (
            item["target"].as_str().unwrap().to_string(),
            item["launchOptions"].as_str().unwrap().to_string(),
        )
    };
    let codes = |out: &Rendered| {
        let notes = out.notes.iter().map(|note| (note.code.clone(), note.path.clone().unwrap()));
        notes.map(|(code, path)| format!("{code} {}", path.display())).collect::<Vec<_>>()
    };
    // A command typed in this export's review.
    let typed = export(&files, "/home/deck", Some("/usr/bin/mednafen"), &games).unwrap();
    let lamp =
        ("/usr/bin/mednafen".to_string(), "'/home/deck/Emulation/roms/snes/Lamp.sfc'".to_string());
    assert_eq!(command(&typed, "Lamp.sfc"), lamp);
    let kept = ("/usr/bin/retroarch".to_string(), "-L bsnes".to_string());
    assert_eq!(command(&typed, "Otter.sfc"), kept);
    assert_eq!(codes(&typed), ["own-command Emulation/roms/snes/Otter.sfc"]);
    files.extend(typed.files);

    // EmuDeck installed later.
    files.extend(emudeck());
    let emudeck = export(&files, "/home/deck", None, &games).unwrap();
    let retroarch = "/home/deck/Emulation/tools/launchers/retroarch.sh".to_string();
    let lamp = (retroarch, "-L snes9x '/home/deck/Emulation/roms/snes/Lamp.sfc'".to_string());
    assert_eq!(command(&emudeck, "Lamp.sfc"), lamp);
    assert_eq!(command(&emudeck, "Otter.sfc"), kept);
    assert_eq!(codes(&emudeck), ["own-command Emulation/roms/snes/Otter.sfc"]);
    files.extend(emudeck.files.clone());
    // And a second time changes nothing.
    assert_eq!(export(&files, "/home/deck", None, &games).unwrap().files, emudeck.files);

    // An entry without a record of what was written is the app's.
    let old = json!([{"title": "Lamp", "target": "/old", "launchOptions": "x", "romFile": "/home/deck/Emulation/roms/snes/Lamp.sfc"}]);
    files.insert(LIST.into(), old.to_string().into_bytes());
    let out = export(&files, "/home/deck", None, &games[1..]).unwrap();
    assert_eq!(command(&out, "Lamp.sfc"), lamp);
    assert!(codes(&out).is_empty());
}
