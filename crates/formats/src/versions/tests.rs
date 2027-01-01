use super::*;
use crate::rules;

/// Games with a title, a version and the folder of their console.
fn told_apart(target: &str, games: &[(&str, &str, &str)]) -> Vec<String> {
    let mut games: Vec<ExportGame> = (games.iter().enumerate())
        .map(|(at, (folder, title, version))| ExportGame {
            system: "fbneo".into(),
            folder: folder.to_string(),
            entry: format!("game{at}.zip"),
            fields: [(Field::Title, title.to_string()), (Field::Revision, version.to_string())]
                .into(),
            ..ExportGame::default()
        })
        .collect();
    let before = games.clone();
    tell_apart(rules::get(target).unwrap(), &mut games.iter_mut().collect::<Vec<_>>());
    for (game, before) in games.iter().zip(before) {
        let title = before.fields[&Field::Title].clone();
        let is_longer = game.fields[&Field::Title] != title;
        assert_eq!(game.plain_title, is_longer.then_some(title));
        assert_eq!(game.entry, before.entry);
    }
    games.into_iter().map(|mut game| game.fields.remove(&Field::Title).unwrap()).collect()
}

#[test]
fn only_games_of_one_console_that_share_a_title_get_their_version() {
    let games = [
        ("arcade", "Orbit Kite", "World, set 1"),
        ("arcade", "ORBIT KITE", "bootleg"),
        ("arcade", "Orbit Kite", ""),
        ("arcade", "Tin Moon", "World"),
        ("neogeo", "Tin Moon", "set 2"),
    ];
    let expected =
        ["Orbit Kite (World, set 1)", "ORBIT KITE (bootleg)", "Orbit Kite", "Tin Moon", "Tin Moon"];
    assert_eq!(told_apart("rocknix", &games), expected);
}

#[test]
fn a_version_that_tells_nothing_apart_is_left_out() {
    let same = [("arcade", "Orbit Kite", "World"), ("arcade", "Orbit Kite", "World")];
    assert_eq!(told_apart("rocknix", &same), ["Orbit Kite"; 2]);
    let none = [("arcade", "Orbit Kite", ""), ("arcade", "Orbit Kite", "")];
    assert_eq!(told_apart("rocknix", &none), ["Orbit Kite"; 2]);
    // Two of them still differ from the third.
    let some = [same[0], same[1], ("arcade", "Orbit Kite", "hack")];
    let expected = ["Orbit Kite (World)", "Orbit Kite (World)", "Orbit Kite (hack)"];
    assert_eq!(told_apart("rocknix", &some), expected);
    // It stands there already.
    let there = [("arcade", "Orbit Kite (hack)", "hack"), ("arcade", "Orbit Kite (hack)", "v2")];
    assert_eq!(told_apart("rocknix", &there), ["Orbit Kite (hack)", "Orbit Kite (hack) (v2)"]);
}

#[test]
fn a_title_that_the_launcher_would_cut_before_the_version_stays() {
    let long = "Orbit Kite ".repeat(40);
    let games = [("FBN", long.trim(), "World"), ("FBN", long.trim(), "hack")];
    assert_eq!(told_apart("minui", &games), [long.trim(); 2]);
    let games = [("FBN", "Orbit Kite", "World"), ("FBN", "Orbit Kite", "hack")];
    assert_eq!(told_apart("minui", &games), ["Orbit Kite (World)", "Orbit Kite (hack)"]);
}

#[test]
fn a_target_without_titles_gets_none() {
    let games = [("fbneo", "Orbit Kite", "World"), ("fbneo", "Orbit Kite", "hack")];
    let without = rules::all().iter().find(|t| t.field(Field::Title).is_none()).unwrap();
    assert_eq!(told_apart(&without.id, &games), ["Orbit Kite"; 2]);
}

#[test]
fn a_title_gives_back_what_was_before_its_version() {
    assert_eq!(plain("Orbit Kite (World, set 1)", "World, set 1"), Some("Orbit Kite"));
    for (title, version) in
        [("Orbit Kite (World)", "hack"), ("Orbit Kite ()", ""), ("(hack)", "hack")]
    {
        assert_eq!(plain(title, version), None, "{title}");
    }
}
