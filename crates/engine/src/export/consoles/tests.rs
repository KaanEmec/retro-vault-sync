use super::*;
use formats::rules;

/// Where the games and pictures of a console go, and what the person hears about it.
fn followed(target: &str, config: &str) -> (Settings, Vec<Notice>) {
    let target = rules::get(target).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = target.options["console-config"].replace("{folder}", "PS");
    fixtures::write(dir.path(), &path, config.as_bytes());
    let game = ExportGame { system: "psx".into(), folder: "PS".into(), ..Default::default() };
    let mut notices = Vec::new();
    let found = settings(dir.path(), target, &game, &[FileSystem::Fat32], &mut notices);
    (found, notices)
}

#[test]
fn settings_on_the_card_move_the_games_and_pictures() {
    let config = r#"{"rompath":"../../Games/PSX","imgpath":"/mnt/SDCARD/Art/PSX",}"#;
    let (games, pictures) = (Some("Games/PSX".into()), Some("Art/PSX".into()));
    let moved = Moved { games, pictures, ..Moved::default() };
    for (target, no_titles) in [("trimui", false), ("onion", true)] {
        let expected = Settings { moved: moved.clone(), no_titles, ..Settings::default() };
        assert_eq!(followed(target, config), (expected, vec![]));
    }
}

#[test]
fn settings_that_lead_nowhere_are_noticed_and_the_usual_folder_stays() {
    for config in [
        "",
        "{",
        "{}",
        r#"{"rompath":"../../../elsewhere"}"#,
        r#"{"rompath":"../.."}"#,
        r#"{"rompath":"../../Roms/A:B"}"#,
        r#"{"rompath":"../../Roms/PS","imgpath":"../../Roms/CON"}"#,
    ] {
        let (found, notices) = followed("onion", config);
        assert_eq!(found, Settings::default(), "{config}");
        let [Notice::ConsoleSettings { folder, .. }] = &notices[..] else {
            panic!("{config}: {notices:?}")
        };
        assert_eq!(folder, "PS");
        assert!(notices[0].text().contains("settings for PS can't be followed"));
    }
}

#[test]
fn titles_that_the_device_takes_from_another_file_are_noticed() {
    let config =
        |list: &str| format!(r#"{{"rompath":"../../Roms/PSX","gamelist":"../../Roms/{list}"}}"#);
    assert_eq!(followed("onion", &config("PSX/miyoogamelist.xml")).1, []);
    let list = "Roms/PS/miyoogamelist.xml".into();
    let notice = Notice::MovedList { folder: "PS".into(), list };
    assert_eq!(followed("onion", &config("PS/miyoogamelist.xml")).1, [notice]);
    assert_eq!(followed("trimui", &config("PS/miyoogamelist.xml")).1, []);
}

#[test]
fn carts_that_are_their_own_pictures_get_no_cover_beside_them() {
    let config = r#"{"rompath":"../../Roms/PICO","imgpath":"../../Roms/PICO"}"#;
    let found = followed("onion", config).0;
    assert_eq!((found.moved.pictures, found.own_pictures), (None, true));
}
