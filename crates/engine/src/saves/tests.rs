use super::*;

fn names(games: &[(i64, &str, &str)]) -> Names {
    let mut names = Names::default();
    for &(release, system, name) in games {
        names.add(GameName {
            release,
            system: system.into(),
            name: name.into(),
            hints: vec![system.into()],
            current: true,
        });
    }
    names
}

fn linked(names: &Names, below: &str) -> Option<i64> {
    match names.link(below) {
        Fit::Game(game, _) => Some(game.release),
        _ => None,
    }
}

/// RetroArch sorts saves into folders with the names of its cores, and some of them are the name
/// of one console that the core plays.
#[test]
fn a_core_that_plays_several_consoles_is_no_other_console() {
    let names = names(&[
        (1, "gb", "Orbit.gb"),
        (2, "neogeo", "kite.zip"),
        (3, "satellaview", "Tide.bs"),
        (4, "naomi", "voyage.zip"),
    ]);
    assert_eq!(linked(&names, "saves/mGBA/Orbit.srm"), Some(1));
    assert_eq!(linked(&names, "saves/FinalBurn Neo/kite.fs"), Some(2));
    assert_eq!(linked(&names, "saves/Snes9x/Tide.srm"), Some(3));
    assert_eq!(linked(&names, "saves/Flycast/voyage.nvmem"), Some(4));
    // A console's own folder, and a core that doesn't play Game Boy.
    assert_eq!(linked(&names, "saves/gba/Orbit.srm"), None);
    assert_eq!(linked(&names, "saves/mame/kite.nv"), None);
    assert_eq!(linked(&names, "saves/Snes9x/Orbit.srm"), None);
    // The core's folder says nothing about the console of a save without a game.
    assert_eq!(names.system_of("saves/mGBA/Stranger.srm"), "unknown");
    assert_eq!(names.system_of("saves/gba/Stranger.srm"), "gba");
}

#[test]
fn each_core_has_a_save_of_its_own_also_when_it_is_named_like_a_console() {
    let names = names(&[(1, "gb", "Orbit.gb")]);
    let core = |below: &str| match names.link(below) {
        Fit::Game(game, _) => core_of(below, game),
        _ => panic!("{below}"),
    };
    assert_eq!(core("saves/mGBA/Orbit.srm"), "mgba");
    assert_eq!(core("saves/Gambatte/Orbit.srm"), "gambatte");
    assert_eq!(core("saves/gb/Orbit.srm"), "");
}

#[test]
fn a_dot_in_a_title_ends_no_name() {
    let names = names(&[(1, "nes", "Kite Bros.nes"), (2, "nes", "Orbit Vol. 2")]);
    assert_eq!(linked(&names, "saves/Kite Bros. 3.srm"), None);
    assert_eq!(linked(&names, "saves/Kite Bros.srm"), Some(1));
    // A game that is a folder has no file type.
    assert_eq!(linked(&names, "saves/Orbit Vol.srm"), None);
    assert_eq!(linked(&names, "saves/Orbit Vol. 2.srm"), Some(2));
}

/// `.userdata/shared/<TAG>-<core>`, from the card of MinUI.
#[test]
fn the_folder_of_minuis_save_states_tells_the_console() {
    let games = names(&[(1, "gb", "Orbit.zip")]);
    assert_eq!(linked(&games, ".userdata/shared/GB-gambatte/Orbit.zip.st0"), Some(1));
    assert_eq!(linked(&games, ".userdata/shared/SFC-snes9x/Orbit.zip.st0"), None);
    let games = names(&[(1, "gb", "Orbit.zip"), (2, "gba", "Orbit.zip")]);
    assert_eq!(linked(&games, ".userdata/shared/GBA-gpsp/Orbit.zip.st0"), Some(2));
    assert!(matches!(games.link("saves/Orbit.srm"), Fit::Several));
}

#[test]
fn files_of_saves_that_look_like_settings_and_pictures_come_along() {
    let dir = tempfile::tempdir().unwrap();
    let files = [
        "pico8/cdata/orbit.p8d.txt",
        "psp/SAVEDATA/ABCD12345DATA00/DATA.BIN",
        "psp/SAVEDATA/ABCD12345DATA00/ICON0.PNG",
        "gba/Orbit.state1.png",
        "gba/retroarch.log",
        "gba/._Orbit.srm",
        "gba/Thumbs.db",
    ];
    for file in files {
        fixtures::write(dir.path(), file, b"x");
    }
    let looked = files_in(dir.path(), "saves", &()).unwrap();
    let found: Vec<&str> = looked.saves.iter().map(|save| save.below.as_str()).collect();
    assert_eq!(
        found,
        [
            "saves/pico8/cdata/orbit.p8d.txt",
            "saves/psp/SAVEDATA/ABCD12345DATA00/DATA.BIN",
            "saves/psp/SAVEDATA/ABCD12345DATA00/ICON0.PNG",
        ]
    );
    assert!(looked.unreadable.is_empty() && looked.links.is_empty());
}

#[test]
fn a_folder_that_cant_be_read_is_named_and_one_that_isnt_there_is_not() {
    let dir = tempfile::tempdir().unwrap();
    // A damaged card can show a folder as a file.
    fixtures::write(dir.path(), "saves", b"damaged");
    let looked = files_in(&dir.path().join("saves"), "saves", &()).unwrap();
    assert_eq!(Vec::from_iter(looked.unreadable), ["saves"]);
    let looked = files_in(&dir.path().join("states"), "states", &()).unwrap();
    assert!(looked.unreadable.is_empty());
}

/// EmuDeck on Linux links to the folders of its emulators, outside the card.
#[test]
fn a_link_in_a_folder_of_saves_is_named_and_not_followed() {
    let dir = tempfile::tempdir().unwrap();
    fixtures::write(dir.path(), "emulator/Orbit.srm", b"orbit");
    fixtures::write(dir.path(), "saves/real/Kite.srm", b"kite");
    link(&dir.path().join("emulator"), &dir.path().join("saves/retroarch"));
    let looked = files_in(&dir.path().join("saves"), "saves", &()).unwrap();
    assert_eq!(looked.saves.len(), 1);
    assert_eq!(Vec::from_iter(looked.links), ["saves/retroarch"]);
}

#[cfg(unix)]
fn link(folder: &Path, place: &Path) {
    std::os::unix::fs::symlink(folder, place).unwrap();
}

/// A junction, because only administrators can make symbolic links.
#[cfg(windows)]
fn link(folder: &Path, place: &Path) {
    use std::os::windows::process::CommandExt;
    // `mklink` takes no `/` in a path.
    let [place, folder] = [place, folder].map(|path| path.components().collect::<PathBuf>());
    let line = format!("/C mklink /J \"{}\" \"{}\"", place.display(), folder.display());
    let made = std::process::Command::new("cmd").raw_arg(line).output().unwrap();
    assert!(made.status.success(), "{made:?}");
}
