//! The expected lines come from the research cards of each launcher, not from the app's output.

use super::*;
use crate::model::Field;
use crate::rules;
use std::collections::BTreeMap;

fn target(id: &str) -> &'static Target {
    rules::get(id).unwrap_or_else(|| panic!("no rule file for {id}"))
}

/// A game in the folder that the target has for its console.
fn game(id: &str, system: &str, entry: &str, title: &str) -> ExportGame {
    let row = systems::folders(&target(id).folders).unwrap().for_system(system);
    ExportGame {
        system: system.into(),
        folder: row.unwrap_or_else(|| panic!("{id} has no {system}")).name.into(),
        entry: entry.into(),
        fields: [(Field::Title, title.to_string())].into(),
        ..ExportGame::default()
    }
}

fn weekend(id: &str) -> GameList {
    let games = vec![
        game(id, "psx", "Sea/Voyage.chd", "Voyage"),
        game(id, "snes", "Star Otter (USA).sfc", "Star Otter"),
    ];
    GameList { name: "Weekend".into(), games }
}

/// The one file of the list, as text.
fn rendered(id: &str, root: Option<&str>, list: GameList) -> (String, String) {
    let files = render_game_lists(target(id), root, &[list]).unwrap();
    assert_eq!(files.len(), 1, "{id}");
    let (path, bytes) = files.into_iter().next().unwrap();
    (path, String::from_utf8(bytes).unwrap())
}

#[test]
fn game_lists_write_es_de_collections_with_rompath() {
    for id in ["es-de-linux", "es-de-macos", "es-de-windows", "es-de-android"] {
        let (path, text) = rendered(id, None, weekend(id));
        assert_eq!(path, "ES-DE/collections/custom-Weekend.cfg", "{id}");
        assert_eq!(text, "%ROMPATH%/psx/Sea/Voyage.chd\n%ROMPATH%/snes/Star Otter (USA).sfc\n");
    }
    let (path, text) = rendered("retrodeck", None, weekend("retrodeck"));
    assert_eq!(path, "retrodeck/ES-DE/collections/custom-Weekend.cfg");
    assert!(text.starts_with("%ROMPATH%/psx/Sea/Voyage.chd\n"), "{text}");
}

#[test]
fn game_lists_write_es_de_names_the_folder_that_stands_for_a_game() {
    let orbit = game("es-de-linux", "psx", "Orbit.m3u/Orbit.m3u", "Orbit");
    let list = GameList { name: "Discs".into(), games: vec![orbit] };
    assert_eq!(rendered("es-de-linux", None, list).1, "%ROMPATH%/psx/Orbit.m3u\n");
}

#[test]
fn game_lists_write_retropie_needs_the_home_folder_on_the_device() {
    let error = render_game_lists(target("retropie"), None, &[weekend("retropie")]).unwrap_err();
    assert!(matches!(error, WriteError::DeviceRoot { .. }), "{error:?}");
    let (path, text) = rendered("retropie", Some("/home/pi/"), weekend("retropie"));
    assert_eq!(path, ".emulationstation/collections/custom-Weekend.cfg");
    assert_eq!(text.lines().next(), Some("/home/pi/RetroPie/roms/psx/Sea/Voyage.chd"));
    // Without a list nothing is asked.
    assert_eq!(render_game_lists(target("retropie"), None, &[]), Ok(Vec::new()));
}

#[test]
fn game_lists_write_batocera_family_from_the_root() {
    for (id, path) in [
        ("batocera", "system/configs/emulationstation/collections/custom-Weekend.cfg"),
        ("knulli", "system/configs/emulationstation/collections/custom-Weekend.cfg"),
        ("retrobat", "emulationstation/.emulationstation/collections/custom-Weekend.cfg"),
    ] {
        let list = weekend(id);
        let folder = &list.games[0].folder;
        let (written, text) = rendered(id, None, list.clone());
        assert_eq!(written, path);
        assert_eq!(text.lines().next(), Some(format!("./roms/{folder}/Sea/Voyage.chd").as_str()));
    }
}

#[test]
fn game_lists_write_retroarch_playlists_in_the_list_order() {
    for id in [
        "retroarch-linux",
        "retroarch-flatpak",
        "retroarch-macos",
        "retroarch-windows",
        "retroarch-android",
        "lakka",
    ] {
        let root = match id {
            "retroarch-windows" => r"D:\Games",
            "retroarch-android" => "/storage/1A2B-3C4D",
            _ => "/home/ada",
        };
        let error = render_game_lists(target(id), None, &[weekend(id)]);
        assert!(id == "lakka" || error.is_err(), "{id} has no fixed root");
        let (path, text) = rendered(id, Some(root), weekend(id));
        assert!(path.ends_with("playlists/Weekend.lpl"), "{path}");
        let playlist: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(playlist["sort_mode"], 2, "{id}");
        let items = playlist["items"].as_array().unwrap();
        let labels: Vec<&str> = items.iter().map(|item| item["label"].as_str().unwrap()).collect();
        assert_eq!(labels, ["Voyage", "Star Otter"]);
        assert_eq!(items[0]["db_name"], "Sony - PlayStation.lpl");
        assert_eq!(items[1]["db_name"], "Nintendo - Super Nintendo Entertainment System.lpl");
        assert_eq!(items[0]["core_path"], "DETECT");
        let path = items[1]["path"].as_str().unwrap();
        assert!(path.ends_with("Star Otter (USA).sfc"), "{path}");
    }
}

#[test]
fn game_lists_write_minui_family_from_the_card_root() {
    for id in ["minui", "nextui", "myminui", "pakui"] {
        let list = weekend(id);
        let folder = list.games[0].folder.clone();
        let (path, text) = rendered(id, None, list);
        assert_eq!(path, "Collections/Weekend.txt");
        assert_eq!(text.lines().next(), Some(format!("/Roms/{folder}/Sea/Voyage.chd").as_str()));
    }
    // A game in its own folder is listed by its playlist, as in the card's fixture.
    let voyage = game("minui", "psx", "Voyage/Voyage.m3u", "Voyage");
    let list = GameList { name: "Best Of".into(), games: vec![voyage] };
    let (_, text) = rendered("minui", None, list);
    assert!(text.ends_with("/Voyage/Voyage.m3u\n"), "{text}");
}

#[test]
fn game_lists_write_nothing_for_a_name_of_the_launchers_own_files() {
    assert_eq!(list_place(target("minui"), "map"), None);
    assert_eq!(list_place(target("minui"), "Map"), None);
    assert_eq!(list_place(target("retroarch-linux"), "Sony - PlayStation"), None);
    assert_eq!(list_place(target("es-de-linux"), "a/b"), None);
    assert_eq!(list_place(target("onion"), "Weekend"), None);
    let list = GameList { name: "map".into(), games: weekend("minui").games };
    assert_eq!(render_game_lists(target("minui"), None, &[list]), Ok(Vec::new()));
}

#[test]
fn game_lists_write_every_target_marked_yes_or_says_why_not() {
    // The targets whose collections are "yes" in files/retro-gaming/targets.md, and how.
    let yes = [
        "es-de-linux",
        "es-de-macos",
        "es-de-windows",
        "es-de-android",
        "retrodeck",
        "retropie",
        "batocera",
        "knulli",
        "retrobat",
        "retroarch-linux",
        "retroarch-flatpak",
        "retroarch-macos",
        "retroarch-windows",
        "retroarch-android",
        "lakka",
        "minui",
        "nextui",
        "myminui",
        "pakui",
    ];
    for target in rules::all() {
        let lists = &target.game_lists;
        assert_eq!(lists.path.is_some(), yes.contains(&target.id.as_str()), "{}", target.id);
        if let Some(why) = &lists.none {
            assert!(why.ends_with('.') && why.len() > 20, "{}: {why}", target.id);
        }
    }
    // A "yes" in the table that the app can't reach the way it exports there.
    for id in ["steam-rom-manager", "spruceos", "muos"] {
        assert!(target(id).game_lists.none.is_some(), "{id}");
    }
}

/// ES-DE's settings file as the fixture of its card has it, without an element around the rest.
const SETTINGS: &str = "<?xml version=\"1.0\"?>\n\
    <string name=\"ROMDirectory\" value=\"/data/ROMs\" />\n\
    <string name=\"CollectionSystemsCustom\" value=\"Harbour\" />\n\
    <bool name=\"ParseGamelistOnly\" value=\"false\" />\n";

fn destination(files: &BTreeMap<&str, &str>) -> Vec<String> {
    let read = |path: &str| files.get(path).map(|text| text.as_bytes().to_vec());
    let names = |_: &str| Vec::new();
    let target = target("es-de-linux");
    switched_on(target, &Destination { read: &read, files: &names }).unwrap_or_default()
}

#[test]
fn game_lists_write_switches_on_beside_the_others_and_changes_nothing_else() {
    let path = "ES-DE/settings/es_settings.xml";
    assert_eq!(destination(&[(path, SETTINGS)].into()), ["Harbour"]);
    let changed = String::from_utf8(switch_on(SETTINGS.as_bytes(), &["Weekend"])).unwrap();
    assert_eq!(changed, SETTINGS.replace("\"Harbour\"", "\"Harbour,Weekend\""));
    assert_eq!(destination(&[(path, changed.as_str())].into()), ["Harbour", "Weekend"]);
    // Once more changes nothing.
    assert_eq!(switch_on(changed.as_bytes(), &["Weekend", "Harbour"]), changed.as_bytes());
}

#[test]
fn game_lists_write_adds_the_setting_when_the_file_has_none() {
    let without =
        SETTINGS.replace("<string name=\"CollectionSystemsCustom\" value=\"Harbour\" />\n", "");
    let changed =
        String::from_utf8(switch_on(without.as_bytes(), &["Fish & Chips", "A,B"])).unwrap();
    let line = "<string name=\"CollectionSystemsCustom\" value=\"Fish &amp; Chips\" />\n";
    assert_eq!(changed, format!("{without}{line}"));
    let path = "ES-DE/settings/es_settings.xml";
    assert_eq!(destination(&[(path, changed.as_str())].into()), ["Fish & Chips"]);
    // Before ES-DE's first start there is no file, and nothing to switch on in.
    assert!(destination(&BTreeMap::new()).is_empty());
    let read = |_: &str| None;
    let none = |_: &str| Vec::new();
    let empty = Destination { read: &read, files: &none };
    assert_eq!(switched_on(target("es-de-linux"), &empty), None);
    assert_eq!(switched_on(target("batocera"), &empty), None);
}
