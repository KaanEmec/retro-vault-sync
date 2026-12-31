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
}

#[test]
fn a_game_of_the_same_name_in_another_folder_keeps_its_line() {
    let line = "<game name=\"Orbit\"><description>Theirs</description></game>";
    let list = format!("<menu>{line}</menu>");
    let title = [(Field::Title, "Ours"), (Field::Favorite, "true")];
    for (target, settings, text, path, favorites) in [
        (
            "hyperspin",
            format!("Settings/{MD}.ini"),
            "[exe info]\nrompath=",
            format!("Databases/{MD}/{MD}.xml"),
            format!("Databases/{MD}/favorites.txt"),
        ),
        (
            "retrofe",
            format!("collections/{MD}/settings.conf"),
            "list.extensions = md\nlist.path = ",
            format!("meta/hyperlist/{MD}.xml"),
            format!("collections/{MD}/playlists/favorites.txt"),
        ),
    ] {
        let games = [game(target, "megadrive", "Orbit.md", &title)];
        let elsewhere = format!("{text}D:\\Sets\\MD\n");
        let mut card = Card::with(&[(&settings, &elsewhere), (&path, &list)]);
        let rendered = card.update(target, None, &games);
        let codes: Vec<&str> = rendered.notes.iter().map(|note| note.code.as_str()).collect();
        assert!(codes.contains(&"other-game") && codes.contains(&"other-folder"), "{codes:?}");
        assert_eq!(card.text(&path), list, "{target}");
        assert!(rendered.files.iter().all(|file| file.0 != favorites), "{target}");

        // The same folder means the same game.
        let mut card = Card::with(&[(&path, &list)]);
        assert!(card.update(target, None, &games).notes.is_empty(), "{target}");
        assert!(card.text(&path).contains("<description>Ours</description>"), "{target}");
    }
}

#[test]
fn an_absolute_games_folder_is_ours_below_the_name_of_the_root() {
    let ours = "Roms/Sega Genesis";
    let is_ours = |written: &str, root: &str| {
        super::super::hyperspin::leads_to(written, Path::new(""), Path::new(root), ours)
    };
    assert!(is_ours("D:\\hyperspin\\Roms\\Sega Genesis\\", "C:/HyperSpin"));
    assert!(!is_ours("D:\\Roms\\Sega Genesis", "C:/HyperSpin"));
    assert!(!is_ours("D:\\Old HyperSpin\\Roms\\Sega Genesis", "C:/HyperSpin"));
    if cfg!(windows) {
        assert!(is_ours("D:\\Roms\\Sega Genesis", "E:\\"));
        assert!(!is_ours("D:\\HyperSpin\\Roms\\Sega Genesis", "E:\\"));
    }
}
