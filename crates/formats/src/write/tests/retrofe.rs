//! RetroFE collections, as `CollectionInfoBuilder.cpp` and `MetadataDatabase.cpp` read them.

use super::*;

const PSX: &str = "Sony PlayStation";

fn psx(entry: &str, fields: &[(Field, &str)]) -> ExportGame {
    game("retrofe", "psx", entry, fields)
}

#[test]
fn a_new_retrofe_collection_has_settings_a_place_in_the_menu_and_its_lists() {
    let mut card = Card::with(&[("collections/Main/menu.txt", "Arcade\r\n")]);
    let games = [
        psx("Orbit.chd", &[(Field::Title, "Orbit & Moon"), (Field::Favorite, "true")]),
        psx("Tide.PBP", &[(Field::Hidden, "true"), (Field::Description, "High\nwater.")]),
    ];
    let rendered = card.update("retrofe", None, &games);
    assert_eq!(codes(&rendered), [""; 0]);
    let expected = [
        "collections/Main/menu.txt",
        "collections/Sony PlayStation/exclude.txt",
        "collections/Sony PlayStation/medium_artwork/story/Tide.txt",
        "collections/Sony PlayStation/playlists/favorites.txt",
        "collections/Sony PlayStation/settings.conf",
        "meta/hyperlist/Sony PlayStation.xml",
    ];
    assert_eq!(paths(&rendered), expected);
    let texts = expected.map(|path| card.text(path));
    assert_eq!(
        texts[..4],
        ["Arcade\r\nSony PlayStation\r\n", "Tide\n", "High\nwater.\n", "Orbit\n"]
    );
    // RetroFE compares file types in upper and lower case.
    let settings = "list.path = collections/Sony PlayStation/roms\nlist.extensions = PBP,chd\n\
                    list.includeMissingItems = false\nlist.menuSort = yes\n\
                    launcher = Sony PlayStation\n\
                    media.artwork_front = collections/Sony PlayStation/medium_artwork/artwork_front\n";
    assert!(texts[4].starts_with(settings), "{}", texts[4]);
    assert!(texts[5].contains("<description>Orbit &amp; Moon</description>"), "{}", texts[5]);
}

#[test]
fn a_retrofe_collection_of_the_person_keeps_its_settings_and_gets_only_what_is_missing() {
    let settings = format!("collections/{PSX}/settings.conf");
    let include = format!("collections/{PSX}/include.txt");
    let mine = "# mine\r\nlist.extensions = chd # discs\r\nlauncher = duckstation\r\n";
    let mut card = Card::with(&[(&settings, mine), (&include, "Moss\r\n")]);
    let games = [psx("Orbit.chd", &[]), psx("Tide.m3u", &[])];
    let rendered = card.update("retrofe", None, &games);
    let with = mine.replace("= chd", "= chd,m3u");
    assert_eq!(card.text(&settings), with);
    assert_eq!(card.text(&include), "Moss\r\nOrbit\r\nTide\r\n");
    // Whoever made the collection knows where it is in the menu.
    assert!(!card.0.contains_key("collections/Main/menu.txt"));
    assert_eq!(codes(&rendered), [""; 0]);

    let none = "launcher = duckstation";
    let mut card = Card::with(&[(&settings, none)]);
    card.update("retrofe", None, &games);
    assert_eq!(card.text(&settings), format!("{none}\nlist.extensions = chd,m3u\n"));
}

#[test]
fn a_retrofe_collection_that_looks_elsewhere_says_so() {
    let settings = format!("collections/{PSX}/settings.conf");
    let text = "list.path = D:\\Discs\nlist.extensions = chd\nmetadata.type = PSX\n";
    let global = "baseMediaPath = E:/media\n";
    let mut card = Card::with(&[(&settings, text), ("settings.conf", global)]);
    let rendered = card.update("retrofe", None, &[psx("Orbit.chd", &[])]);
    let texts: Vec<&str> = rendered.notes.iter().map(|note| note.text.as_str()).collect();
    let [games, pictures, list] = texts.as_slice() else { panic!("{texts:?}") };
    assert!(games.contains("its games from D:\\Discs"), "{games}");
    let logo = "its pictures from E:/media/Sony PlayStation/medium_artwork/artwork_front";
    assert!(pictures.contains(logo), "{pictures}");
    assert!(list.contains("its titles and details from the list PSX"), "{list}");

    // The usual folder, written out.
    let text = "list.path = .\\collections\\%ITEM_COLLECTION_NAME%\\roms\\;D:/Discs\n";
    let mut card = Card::with(&[(&settings, text)]);
    assert!(card.update("retrofe", None, &[psx("Orbit.chd", &[])]).notes.is_empty());
}

#[test]
fn a_retrofe_menu_is_the_one_in_use() {
    let menu = |files: &[(&str, &str)]| {
        let mut card = Card::with(files);
        let rendered = card.update("retrofe", None, &[psx("Orbit.chd", &[])]);
        let is_menu = |path: &&String| path.to_lowercase().contains("menu");
        let written: Vec<String> =
            rendered.files.iter().map(|(path, _)| path).filter(is_menu).cloned().collect();
        (written, codes(&rendered).join(","))
    };
    let new = ("collections/Main/menu.txt".to_string(), "");
    assert_eq!(menu(&[]), (vec![new.0], new.1.into()));
    let first = ("settings.conf", "firstCollection = Start # here");
    assert_eq!(menu(&[first]).0, ["collections/Start/menu.txt"]);
    let one_each = "collections/Main/menu/Sony PlayStation.txt";
    assert_eq!(menu(&[("collections/Main/menu/Arcade.txt", "")]).0, [one_each]);
    let old = ("collections/Main/menu.xml", "<menu><item collection=\"Arcade\"/></menu>");
    assert_eq!(menu(&[old]), (vec![], "own-menu".into()));
}

#[test]
fn a_retrofe_collection_has_no_dot_in_its_name_and_the_report_says_so() {
    let mut card = Card::default();
    let rendered = card.update("retrofe", None, &[titled("retrofe", "vsmile", "Moss.bin", "Moss")]);
    assert_eq!(codes(&rendered), ["renamed-console"]);
    let text = &rendered.notes[0].text;
    assert!(text.contains("VTech V.Smile is called VTech VSmile"), "{text}");
    assert!(card.text("collections/Main/menu.txt").contains("VTech VSmile\n"));
    for row in systems::folders("retrofe").unwrap().iter() {
        assert!(!row.name.contains('.'), "{}", row.name);
    }
}

#[test]
fn a_retrofe_game_that_is_no_longer_hidden_leaves_the_list_of_hidden_ones() {
    let exclude = "collections/Sony PlayStation/exclude.txt";
    let mut card = Card::with(&[(exclude, "Moss\r\ntide # no\r\nOrbit\r\n")]);
    card.update(
        "retrofe",
        None,
        &[psx("Tide.chd", &[(Field::Hidden, "false")]), psx("Orbit.chd", &[])],
    );
    // Only the person can have put Orbit there, and the vault doesn't say anything about it.
    assert_eq!(card.text(exclude), "Moss\r\nOrbit\r\n");
}

#[test]
fn retrofe_text_lists_have_no_name_that_means_something_else() {
    let mut card = Card::default();
    let games = [
        psx("Moss #1.chd", &[(Field::Favorite, "true")]),
        psx("_Tide.chd", &[(Field::Favorite, "true")]),
    ];
    let rendered = card.update("retrofe", None, &games);
    assert_eq!(codes(&rendered), ["unlisted-name"]);
    let favorites = card.text("collections/Sony PlayStation/playlists/favorites.txt");
    assert_eq!(favorites, "_Sony PlayStation:_Tide\n");

    let include = "collections/Sony PlayStation/include.txt";
    let mut card = Card::with(&[(include, "Moss\n")]);
    let rendered = card.update("retrofe", None, &[psx("Moss #1.chd", &[]), psx("Tide.chd", &[])]);
    assert_eq!((codes(&rendered), card.text(include)), (vec!["unlisted-name"], "Moss\nTide\n"));
}

#[test]
fn a_first_collection_that_leads_out_of_the_folder_is_not_followed() {
    let settings = "firstCollection = ../../Private\n";
    let mut card = Card::with(&[("settings.conf", settings)]);
    let rendered = card.update("retrofe", None, &[psx("Orbit.chd", &[])]);
    let codes: Vec<&str> = rendered.notes.iter().map(|note| note.code.as_str()).collect();
    assert_eq!(codes, ["own-menu"]);
    assert!(rendered.files.iter().all(|file| !file.0.contains("..")));
}
