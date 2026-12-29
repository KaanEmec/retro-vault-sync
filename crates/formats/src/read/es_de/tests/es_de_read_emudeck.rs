//! ES-DE as EmuDeck sets it up, on a card, on Linux and on Windows.

use super::*;

const DEFAULT_EMULATOR: &str =
    "<alternativeEmulator><label>DuckStation (Standalone)</label></alternativeEmulator>";

fn list_of_emudeck() -> String {
    list(&game("./Voyage.chd", "Voyage")) + DEFAULT_EMULATOR
}

fn deck() -> Files {
    let files = Files::new(&[
        ("deck/ES-DE/gamelists/psx/gamelist.xml", &list_of_emudeck()),
        ("card/Emulation/roms/psx/Voyage.chd", ""),
        ("card/Emulation/roms/desktop/start.sh", ""),
        ("card/Emulation/roms/nes/systeminfo.txt", ""),
        ("card/Emulation/roms/wiiu/mlc01/title.bin", ""),
        ("card/Emulation/bios/", ""),
        ("card/Emulation/storage/", ""),
        ("card/Emulation/tools/launchers/", ""),
        ("card/Emulation/tools/downloaded_media/psx/covers/Voyage.png", ""),
        ("card/Emulation/saves/duckstation/", ""),
        ("deck/.local/share/duckstation/memcards/Voyage.mcd", ""),
    ]);
    let card = files.text("card/Emulation");
    let media = format!("{card}/tools/downloaded_media");
    files.add("deck/ES-DE/settings/es_settings.xml", &settings(&format!("{card}/roms"), &media));
    let shell = format!(
        "#!/bin/bash\nromsPath=\"{card}/roms\"\nsavesPath=\"{card}/saves\"\nrcloneToken=\"invented\"\n"
    );
    files.add("deck/.config/EmuDeck/settings.sh", &shell);
    files
}

#[test]
fn the_card_fixture_is_one_library_with_one_cover() {
    let files = deck();
    let found = files.found("deck");
    assert_eq!(found.product, "emudeck");
    assert_eq!(found.inside.as_ref().unwrap().product, "es-de");
    let library = files.read("deck");
    assert_eq!(keys(&library), ["psx/Voyage.chd"]);
    assert_eq!(library.entries[0].media.len(), 1);
    assert_eq!(library.system_paths, [files.at("card/Emulation/bios")]);
    let folders: Vec<_> = library.systems.iter().map(|s| s.folder.as_str()).collect();
    assert_eq!(folders, ["psx", "wiiu"], "launch scripts and empty folders are left out");
    assert_eq!(codes(&library), ["system-emulator", "not-games"]);
    assert!(!serde_json::to_string(&library).unwrap().contains("invented"));
}

#[cfg(unix)]
#[test]
fn the_card_alone_leads_to_the_lists_through_its_link() {
    use std::os::unix::fs::symlink;
    let files = deck();
    files.add("card/Emulation/storage/es-de/", "");
    let link = |to: &str, from: &str| symlink(files.at(to), files.at(from)).unwrap();
    link("deck/ES-DE/gamelists", "card/Emulation/storage/es-de/gamelists");
    link("card/Emulation/tools/downloaded_media", "card/Emulation/storage/downloaded_media");
    link("deck/.local/share/duckstation/memcards", "card/Emulation/saves/duckstation/saves");
    let library = files.read("card");
    assert_eq!(library.entries[0].fields[&Field::Title], "Voyage");
    assert_eq!(library.entries[0].media.len(), 1);
    let found = codes(&library);
    assert!(found.contains(&"assumed-folders") && found.contains(&"linked-saves"));

    std::fs::rename(files.at("deck"), files.at("elsewhere")).unwrap();
    let library = files.read("card");
    assert!(library.entries[0].fields.is_empty(), "the artwork still leads to the game");
    assert!(codes(&library).contains(&"lists-elsewhere"));
}

#[test]
fn windows_keeps_lists_and_artwork_in_storage() {
    let files = Files::new(&[
        ("Emulation/roms/psx/Voyage.chd", ""),
        ("Emulation/bios/", ""),
        ("Emulation/saves/", ""),
        ("Emulation/tools/launchers/", ""),
        ("Emulation/storage/es-de/gamelists/psx/gamelist.xml", &list_of_emudeck()),
        ("Emulation/storage/downloaded_media/psx/covers/Voyage.png", ""),
    ]);
    let library = files.read("");
    assert_eq!(library.entries[0].fields[&Field::Title], "Voyage");
    assert_eq!(library.entries[0].media.len(), 1);
}

#[cfg(unix)]
#[test]
fn two_names_for_one_console_folder_are_one_console() {
    let files = Files::new(&[
        ("ES-DE/gamelists/genesis/gamelist.xml", &list(&game("./Tide.md", "Tide"))),
        ("ES-DE/downloaded_media/megadrive/covers/Tide.png", ""),
        ("ROMs/megadrive/Tide.md", ""),
    ]);
    std::os::unix::fs::symlink("megadrive", files.at("ROMs/genesis")).unwrap();
    let library = files.read("");
    assert_eq!(library.systems.len(), 1);
    assert_eq!(keys(&library), ["megadrive/Tide.md"]);
    assert_eq!(library.entries[0].media.len(), 1);
}
