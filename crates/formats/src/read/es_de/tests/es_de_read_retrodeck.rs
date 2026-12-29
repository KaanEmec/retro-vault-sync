//! ES-DE inside RetroDECK, with folders that were moved one by one.

use super::*;

const CONFIG: &str = "deck/.var/app/net.retrodeck.retrodeck/config";

fn deck() -> Files {
    let files = Files::new(&[
        ("card/retrodeck/roms/psx/Voyage.chd", ""),
        ("deck/retrodeck/ES-DE/gamelists/psx/gamelist.xml", &list(&game("./Voyage.chd", "Voyage"))),
        ("deck/retrodeck/ES-DE/downloaded_media/psx/covers/Voyage.png", ""),
        ("deck/retrodeck/bios/pcsx2/", ""),
        ("deck/retrodeck/roms/psx/Old.chd", ""),
    ]);
    let json = serde_json::json!({ "version": "0.10.10b", "paths": {
        "rd_home_path": files.at("deck/retrodeck"),
        "roms_path": files.at("card/retrodeck/roms"),
        "bios_path": files.at("deck/retrodeck/bios"),
        "downloaded_media_path": files.at("deck/retrodeck/ES-DE/downloaded_media"),
    }});
    files.add(&format!("{CONFIG}/retrodeck/retrodeck.json"), &json.to_string());
    files
}

#[test]
fn the_card_fixture_reads_the_games_folder_in_use() {
    let files = deck();
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        files.at("deck/retrodeck/bios"),
        files.at("deck/retrodeck/bios/pcsx2/bios"),
    )
    .unwrap();
    let library = files.read("deck");
    assert_eq!(
        (library.product.as_str(), library.version.as_deref()),
        ("retrodeck", Some("0.10.10b"))
    );
    assert_eq!(keys(&library), ["psx/Voyage.chd"]);
    assert_eq!(library.entries[0].media.len(), 1);
    assert_eq!(library.systems[0].path, files.at("card/retrodeck/roms/psx"));
    assert_eq!(library.system_paths, [files.at("deck/retrodeck/bios")]);
    assert_eq!(codes(&library), ["outside-games-folder"]);
    assert_eq!(library.notes[0].path, Some(files.at("deck/retrodeck/roms/psx")));
}

#[test]
fn a_copied_home_folder_needs_one_answer() {
    let files = deck();
    let paths = serde_json::json!({ "paths": {
        "rd_home_path": "/home/gone/retrodeck",
        "roms_path": "/home/gone/retrodeck/roms",
        "downloaded_media_path": "/home/gone/retrodeck/ES-DE/downloaded_media",
    }});
    files.add(&format!("{CONFIG}/retrodeck/retrodeck.json"), &paths.to_string());
    let mut found = files.found("deck");
    let error = crate::read::read(&found).unwrap_err();
    let ReadError::FolderMissing { configured, suggestion, .. } = error else { panic!("{error}") };
    assert_eq!(suggestion, Some(files.at("deck/retrodeck/roms")));
    found.moved.insert(configured, suggestion.unwrap());
    let library = crate::read::read(&found).unwrap();
    assert_eq!(keys(&library), Vec::<&str>::new(), "the old game has no entry");
    assert_eq!(library.systems[0].path, files.at("deck/retrodeck/roms/psx"));
}

#[test]
fn the_older_settings_file_is_read_too() {
    let files = deck();
    std::fs::remove_file(files.at(&format!("{CONFIG}/retrodeck/retrodeck.json"))).unwrap();
    let cfg = format!(
        "version=0.9.4b\n[paths]\nrdhome={}\nroms_folder={}\n",
        files.text("deck/retrodeck"),
        files.text("card/retrodeck/roms")
    );
    files.add(&format!("{CONFIG}/retrodeck/retrodeck.cfg"), &cfg);
    assert_eq!(keys(&files.read("deck")), ["psx/Voyage.chd"]);
}

#[test]
fn a_card_without_the_home_folder_says_that_it_assumes() {
    let files = Files::new(&[
        ("retrodeck/ES-DE/gamelists/psx/gamelist.xml", &list(&game("./Voyage.chd", "Voyage"))),
        ("retrodeck/roms/psx/Voyage.chd", ""),
        ("retrodeck/bios/", ""),
    ]);
    let library = files.read("");
    assert_eq!(keys(&library), ["psx/Voyage.chd"]);
    assert_eq!(codes(&library), ["assumed-folders"]);
}
