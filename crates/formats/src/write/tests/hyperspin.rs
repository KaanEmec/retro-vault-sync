//! What an export to HyperSpin 1 says about games that the launcher won't start or tell apart.

use super::*;

const MD: &str = "Sega Genesis";

fn notes(files: &[(&str, &str)], games: &[ExportGame]) -> Vec<(String, String)> {
    let rendered = Card::with(files).update("hyperspin", None, games);
    rendered.notes.into_iter().map(|note| (note.code, note.text)).collect()
}

#[test]
fn two_hyperspin_games_of_one_name_are_named_because_they_share_an_entry() {
    let games = [
        game("hyperspin", "megadrive", "Orbit.bin", &[]),
        game("hyperspin", "megadrive", "Tide.md", &[]),
        game("hyperspin", "megadrive", "orbit.md", &[]),
    ];
    let notes = notes(&[], &games);
    let [(code, text)] = &notes[..] else { panic!("{notes:?}") };
    assert_eq!(code, "shared-name");
    assert!(text.contains("shares an entry with Orbit.bin"), "{text}");
}

#[test]
fn hyperspin_settings_with_another_games_folder_are_named() {
    let games = [game("hyperspin", "megadrive", "Orbit.md", &[])];
    let own = format!("Settings/{MD}.ini");
    let rocket_launcher = format!("RocketLauncher/Settings/{MD}/Emulators.ini");
    let ini = |place: &str| format!("[exe info]\r\nrompath={place}\r\n");
    for same in
        ["Roms\\Sega Genesis\\", ".\\roms\\sega genesis", "C:\\HyperSpin\\Roms\\Sega Genesis", ""]
    {
        assert_eq!(notes(&[(&own, &ini(same))], &games), [], "{same}");
    }
    for other in ["D:\\Sets\\MD\\", "Roms", "Old Roms\\Sega Genesis"] {
        let notes = notes(&[(&own, &ini(other))], &games);
        let [(code, text)] = &notes[..] else { panic!("{other}: {notes:?}") };
        assert_eq!(code, "other-folder");
        assert!(text.contains(other) && text.contains("go to Roms/Sega Genesis"), "{text}");
    }
    // RocketLauncher's folders count when it has some.
    let elsewhere = ini("D:\\Sets\\MD");
    let theirs = "[ROMS]\nRom_Path=E:\\More|..\\Roms\\Sega Genesis\n";
    assert_eq!(notes(&[(&own, &elsewhere), (&rocket_launcher, theirs)], &games), []);
    let theirs = "[ROMS]\nRom_Path=E:\\More\n";
    let notes = notes(&[(&own, &ini("")), (&rocket_launcher, theirs)], &games);
    assert!(notes[0].1.contains("E:\\More"), "{notes:?}");
}
