use super::*;
use fixtures::{Snapshot, write};
use tempfile::TempDir;

/// A folder of empty files. A name ending in `/` is a folder.
fn library(paths: &[&str]) -> TempDir {
    let temp = tempfile::tempdir().unwrap();
    add(temp.path(), paths);
    temp
}

fn add(root: &Path, paths: &[&str]) {
    for path in paths {
        write(root, path, b"");
    }
}

fn first(root: &Path) -> Found {
    detect(root).remove(0)
}

fn products(found: &[Found]) -> Vec<&str> {
    found.iter().map(|f| f.product.as_str()).collect()
}

/// Every row of the detection list: what is on the card, the product, and a folder inside it.
#[rustfmt::skip]
const SIGNATURES: &[(&[&str], &str, &str)] = &[
    (&["Data/Platforms.xml", "Data/Platforms/Orbit.xml"], "launchbox", "Data"),
    (&["library/database.json", "library/games.db"], "playnite", "library"),
    (&["settings.conf", "collections/", "layouts/", "meta/"], "retrofe", "collections"),
    (&["HyperSpin.exe", "Databases/", "Media/"], "hyperspin", "Databases"),
    (&["Media/Sega Genesis/Logos - Game/"], "hyperspin-2", "Media"),
    (&["settings.conf", "collections/", "layouts/", "start.bat", "exit.bat"], "coinops", "collections"),
    (&["retrobat.ini", "RetroBat.exe", "roms/snes/", "system/version.info"], "retrobat", "roms"),
    (&["system/recalbox.conf", "roms/snes/Orbit.sfc"], "recalbox", "system"),
    (&["roms/snes/gamelist.xml", "roms/snes/gamelist-userdata.ini"], "recalbox", "roms"),
    (&["system/knulli.conf", "system/batocera.conf", "roms/gba/"], "knulli", "roms"),
    (&["system/batocera.conf", "roms/gba/"], "batocera", "roms"),
    (&["opt/retropie/VERSION", "home/pi/RetroPie/roms/"], "retropie", "opt"),
    (&["RetroPie/roms/nes/", "RetroPie/BIOS/"], "retropie", "RetroPie"),
    (&["retrodeck/ES-DE/gamelists/", "retrodeck/roms/", "retrodeck/bios/"], "retrodeck", "retrodeck"),
    (&["ES-DE/gamelists/", "roms/", "bios/", "borders/", "texture_packs/"], "retrodeck", "roms"),
    (&["Emulation/roms/", "Emulation/bios/", "Emulation/saves/", "Emulation/storage/", "Emulation/tools/launchers/"], "emudeck", "Emulation"),
    (&["roms/", "bios/", "saves/", "storage/", "tools/launchers/"], "emudeck", "roms"),
    (&[".system/tg5040/paks/", "Roms/Game Boy (GB)/"], "minui", "Roms"),
    (&["Roms/Game Boy (GB)/"], "minui", "Roms"),
    (&["Roms/Game Boy (GB)/.media/"], "nextui", "Roms"),
    (&["Roms/Game Boy (GB)/Imgs/"], "myminui", "Roms"),
    (&["Roms/Game Boy (GB)/.res/"], "pakui", "Roms"),
    (&["Config/cannoli.db", "Roms/GB/", "Art/GB/", "BIOS/"], "cannoli", "Roms"),
    (&["MUOS/info/catalogue/", "ROMS/"], "muos", "ROMS"),
    (&[".allium/config/consoles.toml", "Roms/GB/"], "allium", "Roms"),
    (&["spruce/", "App/PyUI/", "Emu/", "Roms/GB/"], "spruceos", "Roms"),
    (&["Koriki/", "Roms/GB/"], "koriki", "Roms"),
    (&[".tmp_update/onionVersion/version.txt", "Emu/", "RApp/", "App/", "Roms/GB/", "miyoo/"], "onion", "Roms"),
    (&["Emus/", "Roms/GB/", "Imgs/"], "trimui", "Roms"),
    (&["Emus/", "Roms/GB/", "Imgs/", "System/usr/trimui/scripts/"], "crossmix", "Roms"),
    (&["Emu/", "App/", "Roms/GB/", "miyoo/"], "miyoo-stock", "Roms"),
    (&["CFW/skin/settings.json", "Roms/GB/"], "garlicos", "Roms"),
    (&["Roms/GB/Imgs/", "saves_RA/"], "anbernic-stock", "Roms"),
    (&["bios/", "bezels/", "BGM/", "gba/"], "amberelec", "gba"),
    (&["roms/bios/", "roms/savestates/", "roms/gba/"], "rocknix", "roms"),
    (&["MiSTer", "menu.rbf", "games/SNES/"], "mister", "games"),
    (&["_Console/", "_Arcade/", "games/"], "mister", "games"),
    (&["Autobleem/", "Games/"], "autobleem", "Games"),
    (&["project_eris/", "games/"], "project-eris", "project_eris"),
    (&["CLV-P-ABCDE/CLV-P-ABCDE.desktop"], "hakchi", "CLV-P-ABCDE"),
    (&["tico/roms/snes/"], "tico", "tico"),
    (&["RetroPass.xml"], "retropass", ""),
    (&["Daijisho-import/gba/gamelist.xml", "ROMs/gba/"], "daijisho", "Daijisho-import"),
    (&["ES-DE/settings/es_settings.xml", "ES-DE/gamelists/"], "es-de", "ES-DE"),
    (&[".emulationstation/settings/es_settings.xml", ".emulationstation/gamelists/"], "es-de", ".emulationstation"),
    (&["systems.txt", "snes/systeminfo.txt", "nes/systeminfo.txt"], "es-de-roms", "snes"),
    (&["snes/metadata.pegasus.txt", "nes/metadata.pegasus.txt"], "pegasus", "snes"),
    (&["attract.cfg", "romlists/snes.txt", "emulators/snes.cfg"], "attract-mode", "romlists"),
    (&["config/attract.cfg", "romlists/snes.txt", "emulators/snes.cfg"], "attract-mode", "emulators"),
    (&["game_dirs.txt", "settings.txt"], "pegasus", ""),
    (&["retroarch.cfg", "playlists/Orbit.lpl"], "retroarch", "playlists"),
    (&["userData/userConfigurations.json"], "steam-rom-manager", "userData"),
    (&["config/loginusers.vdf"], "steam", "config"),
    (&["Library/Application Support/OpenEmu/Game Library/Library.storedata"], "openemu", "Library"),
    (&["Game Library/Library.storedata"], "openemu", "Game Library"),
    (&["Library.storedata", "roms/"], "openemu", "roms"),
    (&[".local/share/lutris/pga.db"], "lutris", ".local"),
    (&[".var/app/net.lutris.Lutris/data/lutris/pga.db"], "lutris", ".var"),
    (&["pga.db", "coverart/"], "lutris", ""),
    (&[".local/share/ludo/playlists/"], "ludo", ".local/share"),
    (&["snes/gamelist.xml", "nes/gamelist.xml"], "gamelists", "snes"),
    (&[".emulationstation/es_systems.cfg", "roms/snes/"], "emulationstation", "roms"),
];

fn signs_of(product: &str) -> &'static [&'static str] {
    SIGNATURES.iter().find(|row| row.1 == product).unwrap().0
}

#[test]
fn every_signature_gives_its_product() {
    for (paths, product, _) in SIGNATURES {
        let card = library(paths);
        let found = first(card.path());
        assert_eq!(&found.product, product, "{paths:?}");
        assert_eq!(found.root, card.path(), "{paths:?}");
        assert!(!found.evidence.is_empty(), "{paths:?}");
    }
}

#[test]
fn a_product_has_the_name_that_people_know() {
    assert_eq!(product_name("es-de"), Some("ES-DE"));
    assert_eq!(product_name("nothing"), None);
}

#[test]
fn whatever_can_be_read_has_a_reader_that_accepts_its_root() {
    for (paths, product, _) in SIGNATURES {
        let card = library(paths);
        let found = first(card.path());
        match read::read(&found) {
            Err(read::ReadError::NotYet { .. }) => assert!(!found.can_read, "{product}"),
            Ok(_) | Err(read::ReadError::FolderMissing { .. }) => assert!(found.can_read),
            Err(error) => panic!("{product}: {error}"),
        }
    }
}

#[test]
fn choosing_the_parent_or_a_child_finds_the_same_library() {
    for (paths, product, child) in SIGNATURES {
        let parent = tempfile::tempdir().unwrap();
        let root = parent.path().join("card");
        add(&root, paths);
        for chosen in [parent.path(), &root.join(child)] {
            if *product == "hyperspin-2" && chosen != parent.path() {
                continue;
            }
            let found = first(chosen);
            assert_eq!((&*found.product, &*found.root), (*product, &*root), "{chosen:?}");
        }
    }
}

/// An export to HyperSpin 2 can go to the top of a drive, and a CoinOPS pack can lie there.
#[test]
fn an_ordinary_folder_below_the_signs_of_another_product_stays_its_own() {
    let drive = library(signs_of("hyperspin-2"));
    add(drive.path(), &["Roms/gba/Orbit.gba"]);
    for chosen in ["Roms", "Roms/gba"] {
        let chosen = drive.path().join(chosen);
        let found = first(&chosen);
        assert_eq!((&*found.product, &*found.root), ("folders", &*chosen));
    }

    let pack = ["coinops"].map(str::to_string);
    for signs in
        [signs_of("coinops"), &["settings.conf", "collections/", "layouts/", "CoinOPS.txt"]]
    {
        let drive = library(signs);
        add(drive.path(), &["My Games/gba/Orbit.gba", "collections/gba/roms/Orbit.gba"]);
        let ordinary = drive.path().join("My Games");
        assert_eq!(first(&ordinary).product, "folders");
        assert!(!lies_in(&ordinary, &pack));
        for inside in ["", "collections", "collections/gba/roms", "meta"] {
            assert!(lies_in(&drive.path().join(inside), &pack), "{inside}");
        }
        assert_eq!(first(&drive.path().join("collections")).product, "coinops");
    }
}

/// The app takes the first result. ES-DE keeps more details than the others, and nobody can read
/// HyperSpin 2.
#[test]
fn of_two_launchers_in_one_folder_the_one_that_says_more_is_first() {
    for (better, other) in [
        ("es-de", "hyperspin"),
        ("es-de", "retrofe"),
        ("es-de", "hyperspin-2"),
        ("retrofe", "hyperspin-2"),
        ("hyperspin", "hyperspin-2"),
    ] {
        let folder = library(signs_of(other));
        assert_eq!(first(folder.path()).product, other);
        add(folder.path(), signs_of(better));
        let found = detect(folder.path());
        assert_eq!(products(&found), [better, other]);
    }
}

/// Daijisho's folders are a poorer copy of the same library: no ratings, players or dates.
#[test]
fn es_de_on_one_card_with_daijisho_is_the_library() {
    let card = library(&["Daijisho-import/gba/gamelist.xml", "ROMs/gba/Orbit.gba"]);
    for chosen in ["", "ROMs", "ROMs/gba", "Daijisho-import/gba"] {
        let found = first(&card.path().join(chosen));
        assert_eq!((&*found.product, &*found.root), ("daijisho", card.path()), "{chosen}");
        assert_eq!(readable(&card.path().join(chosen)).1, [], "{chosen}");
    }
    add(card.path(), signs_of("es-de"));
    for chosen in ["", "ROMs", "ROMs/gba"] {
        let (taken, others) = readable(&card.path().join(chosen));
        assert_eq!((&*taken.product, products(&others)), ("es-de", vec!["daijisho"]), "{chosen}");
        assert_eq!(others[0].targets, ["daijisho"], "{chosen}");
    }
    let card = library(signs_of("retroarch"));
    add(card.path(), &["Daijisho-import/gba/gamelist.xml", "ROMs/gba/Orbit.gba"]);
    for chosen in ["", "ROMs", "ROMs/gba"] {
        let (taken, others) = readable(&card.path().join(chosen));
        let expected = ("daijisho", vec!["retroarch"]);
        assert_eq!((&*taken.product, products(&others)), expected, "{chosen}");
    }
}

#[test]
fn a_console_folder_leads_to_the_library_around_it() {
    let card = library(signs_of("emudeck"));
    add(card.path(), &["Emulation/roms/psx/Sea/Voyage.chd"]);
    let found = first(&card.path().join("Emulation/roms/psx/Sea"));
    assert_eq!((&*found.product, &*found.root), ("emudeck", card.path()));
}

/// What the export makes, and what Pegasus keeps on each system.
#[test]
fn pegasus_is_known_by_its_lists_and_its_settings() {
    for paths in [
        &["roms/snes/metadata.pegasus.txt"][..],
        &[".config/pegasus-frontend/game_dirs.txt"],
        &["AppData/Local/pegasus-frontend/game_dirs.txt"],
        &["Library/Preferences/pegasus-frontend/game_dirs.txt"],
        &["config/game_dirs.txt"],
        &["pegasus-frontend/game_dirs.txt"],
    ] {
        let card = library(paths);
        let found = first(card.path());
        assert_eq!((&*found.product, &*found.root), ("pegasus", card.path()), "{paths:?}");
    }
}

/// A metadata file can be left from anything, and an export for Pegasus makes one. Its settings
/// are there only where Pegasus is.
#[test]
fn pegasus_beside_another_launcher_is_named_only_for_its_settings() {
    let beside = |other: &str, paths: &[&str]| {
        let card = library(signs_of(other));
        add(card.path(), &["roms/snes/metadata.pegasus.txt"]);
        add(card.path(), paths);
        let (taken, others) = readable(card.path());
        (taken.product, Vec::from_iter(others.into_iter().map(|one| one.product)))
    };
    let pegasus = || vec!["pegasus".to_string()];
    for settings in [
        &["pegasus-frontend/game_dirs.txt"][..],
        &[".config/pegasus-frontend/game_dirs.txt"],
        &["AppData/Local/pegasus-frontend/game_dirs.txt"],
        &["Library/Preferences/pegasus-frontend/game_dirs.txt"],
        &["config/game_dirs.txt", "portable.txt"],
        &["config/game_dirs.txt", "pegasus-fe.exe"],
    ] {
        assert_eq!(beside("es-de", settings), ("es-de".into(), pegasus()), "{settings:?}");
        // Pegasus starts RetroArch, so its lists come first.
        let expected = ("pegasus".into(), vec!["retroarch".into()]);
        assert_eq!(beside("retroarch", settings), expected, "{settings:?}");
    }
    // Any program can have a file of this name in a folder `config`.
    for nothing in [&[][..], &["config/game_dirs.txt"]] {
        assert_eq!(beside("es-de", nothing), ("es-de".into(), vec![]), "{nothing:?}");
        assert_eq!(beside("retroarch", nothing), ("retroarch".into(), vec![]), "{nothing:?}");
    }
}

#[test]
fn the_settings_of_pegasus_in_the_home_folder_claim_nothing_else_there() {
    for settings in
        ["AppData/Local/pegasus-frontend/game_dirs.txt", ".config/pegasus-frontend/game_dirs.txt"]
    {
        for (chosen, inside, product) in [
            ("Downloads/Old", "psx/", "folders"),
            ("Desktop/snes", "Orbit.sfc", "folders"),
            ("Card", "roms/snes/gamelist.xml", "gamelists"),
            ("Batocera", "system/batocera.conf", "batocera"),
        ] {
            let home = library(&[settings, &format!("{chosen}/{inside}")]);
            let (taken, others) = readable(&home.path().join(chosen));
            assert_eq!((&*taken.product, products(&others)), (product, vec![]), "{chosen}");
        }
        // The home folder itself is still Pegasus's.
        assert_eq!(readable(library(&[settings]).path()).0.product, "pegasus");
    }
}

#[test]
fn a_drive_name_identifies_a_card() {
    for (volume, expected) in [
        ("EASYROMS", vec!["arkos", "darkos"]),
        ("GAMES", vec!["amberelec"]),
        ("EEROMS", vec!["emuelec"]),
    ] {
        let drives = tempfile::tempdir().unwrap();
        let card = drives.path().join(volume);
        add(&card, &["bios/", "psx/"]);
        assert_eq!(products(&detect(&card)), expected);
        assert_eq!(products(&detect(&card.join("psx"))), expected);
    }
    let ordinary = library(&["games/bios/", "games/psx/"]);
    assert_eq!(first(ordinary.path()).product, "folders");
}

#[test]
fn romm_needs_its_own_text_in_the_settings() {
    let server = library(&["roms/snes/"]);
    write(server.path(), "config/config.yml", b"title: shelf\n");
    assert_eq!(products(&detect(server.path())), ["folders"]);
    write(server.path(), "config/config.yml", b"filesystem:\n  roms_folder: roms\n");
    assert_eq!(products(&detect(server.path())), ["romm", "folders"]);
}

#[test]
fn retropie_is_known_by_its_launch_command() {
    let card = tempfile::tempdir().unwrap();
    let config = "<command>/opt/retropie/supplementary/runcommand/runcommand.sh 0 _SYS_</command>";
    write(card.path(), "etc/emulationstation/es_systems.cfg", config.as_bytes());
    assert_eq!(first(card.path()).product, "retropie");
}

#[test]
fn the_version_comes_from_the_file_that_names_it() {
    let program: Vec<u8> = "junk ProductVersion\x00\x0013.21.0\x00more"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let retrodeck = ".var/app/net.retrodeck.retrodeck/config/retrodeck/";
    let (json, cfg) = (format!("{retrodeck}retrodeck.json"), format!("{retrodeck}retrodeck.cfg"));
    let cases: [(&[&str], &str, &[u8], &str); 10] = [
        (signs_of("launchbox"), "Core/LaunchBox.dll", &program, "13.21.0"),
        (&["library/games.db"], "library/database.json", br#"{"Version": 4}"#, "4"),
        (
            signs_of("retrobat"),
            "system/version.info",
            b"7.4.0.0-stable-win64\r\n",
            "7.4.0.0-stable-win64",
        ),
        (signs_of("knulli"), "system/data.version", b"20261005\n", "20261005"),
        (signs_of("batocera"), "system/data.version", b"42 2026/10/01\n", "42 2026/10/01"),
        (&[], "opt/retropie/VERSION", b"4.8.12\n", "4.8.12"),
        (&[], &json, br#"{"version":"0.10.10b","paths":{}}"#, "0.10.10b"),
        (&[], &cfg, b"version=0.9.4b\n[paths]\n", "0.9.4b"),
        (&[], ".tmp_update/onionVersion/version.txt", b"4.4.0-beta\n", "4.4.0-beta"),
        (&["MUOS/pickles/"], "MUOS/info/name/global.json", b"{}", "2606 or later"),
    ];
    for (paths, file, content, version) in cases {
        let card = library(paths);
        write(card.path(), file, content);
        assert_eq!(first(card.path()).version.as_deref(), Some(version), "{file}");
    }
}

#[test]
fn a_version_file_with_junk_gives_no_version() {
    let card = library(signs_of("batocera"));
    write(card.path(), "system/data.version", &fixtures::bytes(1, 5000));
    assert_eq!(first(card.path()).version, None);
}

#[test]
fn emudeck_with_es_de_is_one_library() {
    let home = library(&[
        ".config/EmuDeck/settings.sh",
        "ES-DE/settings/es_settings.xml",
        "ES-DE/gamelists/",
        ".var/app/org.libretro.RetroArch/config/retroarch/retroarch.cfg",
    ]);
    add(home.path(), signs_of("emudeck"));
    for chosen in ["", "ES-DE", "Emulation/roms"] {
        let found = detect(&home.path().join(chosen));
        assert_eq!(products(&found), ["emudeck"], "{chosen:?}");
        assert_eq!(found[0].inside.as_ref().unwrap().product, "es-de");
        assert_eq!(found[0].targets, ["emudeck", "emudeck-windows"]);
    }
}

#[test]
fn es_de_beside_retrodeck_is_a_library_of_its_own() {
    let home = library(&[
        "retrodeck/ES-DE/gamelists/",
        "retrodeck/roms/",
        "retrodeck/bios/",
        "ES-DE/settings/es_settings.xml",
        "ES-DE/gamelists/",
    ]);
    let found = detect(home.path());
    assert_eq!(products(&found), ["retrodeck", "es-de"]);
    let inside = found[0].inside.as_ref().unwrap();
    assert_eq!(inside.root, home.path().join("retrodeck"));
}

#[test]
fn the_player_of_a_firmware_is_not_a_library() {
    let card = library(&["RetroArch/playlists/", "RetroArch/thumbnails/"]);
    add(card.path(), signs_of("trimui"));
    let found = detect(card.path());
    assert_eq!(products(&found), ["trimui"]);
    assert_eq!(found[0].inside.as_ref().unwrap().product, "retroarch");
}

#[test]
fn a_copied_roms_folder_that_fits_three_systems_is_a_question() {
    let copy = library(&["amiga500/Orbit.adf", "gamecube/Voyage.iso", "sgb/Tide.gb"]);
    let found = detect(copy.path());
    assert_eq!(products(&found), ["folders"]);
    assert_eq!(found[0].targets, ["batocera", "knulli", "retrobat"]);
    assert_eq!(found[0].evidence, ["amiga500", "gamecube", "sgb"]);
}

/// A copy of Recalbox's folders names it, though it has signs of its own on a whole share.
#[test]
fn a_copied_roms_folder_can_come_from_recalbox() {
    let copy = library(&["64dd/a.ndd", "amigacdtv/b.chd", "pico/c.md"]);
    let found = detect(copy.path());
    assert_eq!(products(&found), ["folders"]);
    assert!(found[0].targets.iter().any(|id| id == "recalbox-9"), "{:?}", found[0].targets);
}

#[test]
fn a_folder_with_artwork_comes_after_the_one_with_games() {
    let copy = library(&["media/psx/covers/Voyage.png", "roms/psx/Voyage/Voyage.cue"]);
    let found = detect(copy.path());
    assert_eq!(products(&found), ["folders", "folders"]);
    assert_eq!(found[0].root, copy.path().join("roms"));
}

#[test]
fn launchbox_is_recognised_and_read_and_has_rules_for_an_export() {
    let library = library(signs_of("launchbox"));
    let game = "<LaunchBox><Game><ID>a1</ID><Title>Orbit</Title><Platform>Sega Genesis</Platform>\
                <ApplicationPath>Games\\Orbit.md</ApplicationPath></Game></LaunchBox>";
    fixtures::write(library.path(), "Data/Platforms/Orbit.xml", game.as_bytes());
    fixtures::write(library.path(), "Games/Orbit.md", b"orbit");
    let found = first(library.path());
    assert!(found.can_read && found.targets.len() == 1);
    let [orbit] = &read::read(&found).unwrap().entries[..] else { panic!("one game") };
    assert_eq!(orbit.key, "Sega Genesis/Orbit.md");
}

#[test]
fn playnite_is_recognised_but_cannot_be_read() {
    let library = library(signs_of("playnite"));
    let found = first(library.path());
    assert!(!found.can_read && found.targets.is_empty());
    let error = read::read(&found).unwrap_err();
    assert_eq!(error.to_string(), "Playnite is recognised, but the app can't read it yet");
}

#[test]
fn the_launchbox_games_database_is_not_a_library() {
    let folder = library(&["Metadata/Metadata.xml", "Metadata.xml"]);
    assert_eq!(products(&detect(folder.path())), ["folders"]);
}

#[test]
fn a_folder_beside_es_de_does_not_belong_to_it() {
    let home =
        library(&["Downloads/Old/psx/", "ES-DE/settings/es_settings.xml", "ES-DE/gamelists/"]);
    let chosen = home.path().join("Downloads/Old");
    let found = detect(&chosen);
    assert_eq!((products(&found), &found[0].root), (vec!["folders"], &chosen));
    assert_eq!(first(&home.path().join("ROMs")).product, "es-de");
}

#[test]
fn a_single_console_folder_is_a_library() {
    let games = library(&["psx/Sea/Voyage.chd", "Music/"]);
    let chosen = games.path().join("psx");
    assert_eq!(first(&chosen).root, chosen);
}

#[test]
fn unknown_folders_can_always_be_read() {
    let shelf = library(&["Shelf/Voyage.m3u"]);
    let found = detect(shelf.path());
    assert_eq!((products(&found), &*found[0].root), (vec!["folders"], shelf.path()));
    assert_eq!(first(&shelf.path().join("gone")).product, "folders");
}

#[cfg(unix)]
#[test]
fn a_link_to_itself_does_not_hang() {
    use std::os::unix::fs::symlink;
    let home = library(signs_of("retrodeck"));
    let bios = home.path().join("retrodeck/bios");
    add(&bios, &["pcsx2/"]);
    symlink(&bios, bios.join("pcsx2/bios")).unwrap();
    symlink(home.path(), home.path().join("again")).unwrap();
    for chosen in [home.path(), &bios, &bios.join("pcsx2/bios/pcsx2/bios")] {
        assert_eq!(products(&detect(chosen)), ["retrodeck"], "{chosen:?}");
    }
}

#[test]
fn looking_changes_nothing() {
    for (paths, ..) in SIGNATURES {
        let card = library(paths);
        let before = Snapshot::take(card.path());
        detect(card.path());
        assert!(before.diff(&Snapshot::take(card.path())).is_empty(), "{paths:?}");
    }
}

fn readable(root: &Path) -> (Found, Vec<Found>) {
    choose(detect(root), |found| found.can_read)
}

#[test]
fn of_two_launchers_one_is_taken_and_the_other_is_named() {
    for (other, first, second) in [
        ("minui", "minui", "es-de"),
        ("onion", "onion", "es-de"),
        ("muos", "muos", "es-de"),
        ("retroarch", "es-de", "retroarch"),
        ("ludo", "es-de", "ludo"),
    ] {
        let card = library(signs_of("es-de"));
        add(card.path(), signs_of(other));
        let (taken, others) = readable(card.path());
        assert_eq!((&*taken.product, products(&others)), (first, vec![second]));
        assert!(others[0].can_read && others[0].root == card.path());
    }
}

#[test]
fn romm_never_goes_before_another_launcher_and_is_named_beside_it() {
    for launcher in ["es-de", "emudeck", "launchbox", "onion", "steam-rom-manager"] {
        let shelf = library(signs_of(launcher));
        add(shelf.path(), &["roms/snes/Orbit.sfc"]);
        write(shelf.path(), "config/config.yml", b"filesystem:\n  roms_folder: roms\n");
        let found = detect(shelf.path());
        assert_eq!(found[0].product, launcher, "{:?}", products(&found));
        let (taken, others) = readable(shelf.path());
        assert_eq!(taken.product, launcher);
        assert!(products(&others).contains(&"romm"), "{launcher}: {:?}", products(&others));
    }
}

#[test]
fn a_launcher_that_cannot_be_read_gives_way_to_one_that_can() {
    for other in ["steam", "playnite"] {
        let card = library(signs_of("es-de"));
        add(card.path(), signs_of(other));
        let (taken, others) = readable(card.path());
        assert_eq!((&*taken.product, products(&others)), ("es-de", vec![other]));
        assert!(!others[0].can_read);
    }
}

#[test]
fn attract_mode_beside_another_launcher_is_named_and_can_be_taken() {
    for (other, first, second) in
        [("es-de", "es-de", "attract-mode"), ("retroarch", "attract-mode", "retroarch")]
    {
        let folder = library(signs_of("attract-mode"));
        add(folder.path(), signs_of(other));
        let (taken, others) = readable(folder.path());
        assert_eq!((&*taken.product, products(&others)), (first, vec![second]));
        // The person takes the other one.
        let (taken, others) = choose(detect(folder.path()), |found| found.product == second);
        assert_eq!((&*taken.product, products(&others)), (second, vec![first]));
        assert_eq!(taken.root, folder.path());
    }
}

#[test]
fn launchers_in_folders_of_their_own_are_named_too() {
    let shelf = tempfile::tempdir().unwrap();
    add(&shelf.path().join("Card"), signs_of("onion"));
    add(&shelf.path().join("Computer"), signs_of("es-de"));
    let (taken, others) = readable(shelf.path());
    assert_eq!((&*taken.product, taken.root), ("onion", shelf.path().join("Card")));
    assert_eq!(products(&others), ["es-de"]);
    assert_eq!(others[0].root, shelf.path().join("Computer"));
}

#[test]
fn a_folder_with_one_launcher_has_no_others() {
    for (paths, product, _) in SIGNATURES {
        let card = library(paths);
        let (taken, others) = readable(card.path());
        assert_eq!((&*taken.product, products(&others)), (*product, vec![]), "{paths:?}");
    }
    // The lists in the folders of Recalbox are its own.
    let card = library(&["system/recalbox.conf", "roms/snes/gamelist.xml", "roms/snes/Orbit.sfc"]);
    let (taken, others) = readable(card.path());
    assert_eq!((&*taken.product, products(&others)), ("recalbox", vec![]));
    // The settings of a firmware's own EmulationStation.
    for (firmware, settings) in [
        ("recalbox", &["system/recalbox.conf"][..]),
        ("batocera", &["system/batocera.conf"]),
        ("knulli", &["system/knulli.conf", "system/batocera.conf"]),
    ] {
        let card = library(&["system/.emulationstation/es_systems.cfg", "roms/snes/Orbit.sfc"]);
        add(card.path(), settings);
        let (taken, others) = readable(card.path());
        assert_eq!((&*taken.product, products(&others)), (firmware, vec![]));
    }
    let folders = ["thumbnails/", "savefiles/", "savestates/", "remappings/"];
    let card = library(&folders);
    add(card.path(), signs_of("retroarch"));
    let (taken, others) = readable(card.path());
    assert_eq!((&*taken.product, products(&others)), ("lakka", vec![]));
    let shelf = library(&["Shelf/Voyage.m3u"]);
    assert_eq!(readable(shelf.path()).0.product, "folders");
}

#[test]
fn settings_that_another_firmware_left_on_a_share_of_recalbox_do_not_take_it_over() {
    for left in ["system/batocera.conf", "system/knulli.conf"] {
        for proof in ["system/.share.version", "roms/snes/gamelist-userdata.ini"] {
            let share = library(&["system/recalbox.conf", "roms/snes/Orbit.sfc", left, proof]);
            assert_eq!(products(&detect(share.path())), ["recalbox"], "{left} {proof}");
            // Both launchers left a file that only they write, so the person hears of both.
            add(share.path(), &["system/data.version"]);
            assert_eq!(detect(share.path()).len(), 2, "{left} {proof}");
        }
        let share = library(&["system/recalbox.conf", "roms/snes/Orbit.sfc", left]);
        assert_eq!(detect(share.path())[1].product, "recalbox", "nothing tells them apart");
    }
}

#[test]
fn one_place_that_fits_two_names_is_not_two_launchers() {
    let drives = tempfile::tempdir().unwrap();
    let card = drives.path().join("EASYROMS");
    add(&card, &["bios/", "psx/"]);
    let (taken, others) = readable(&card);
    assert_eq!((&*taken.product, products(&others)), ("arkos", vec![]));
    // Neither when another launcher is taken.
    add(&card, signs_of("es-de"));
    let (_, others) = choose(detect(&card), |found| found.product == "es-de");
    assert_eq!(products(&others), ["arkos"]);
}

#[test]
fn es_de_comes_before_launchbox_in_one_folder() {
    let library = library(signs_of("es-de"));
    add(library.path(), signs_of("launchbox"));
    assert_eq!(products(&detect(library.path())), ["es-de", "launchbox"]);
}

#[test]
fn the_folder_of_one_of_two_installs_stands_for_its_own_target() {
    let home = library(&[
        ".config/retroarch/retroarch.cfg",
        ".var/app/org.libretro.RetroArch/config/retroarch/retroarch.cfg",
        "ROMs/snes/Orbit.sfc",
    ]);
    let targets = |chosen: &str| first(&home.path().join(chosen)).targets;
    assert_eq!(targets(".config/retroarch"), ["retroarch-linux"]);
    assert_eq!(targets(".var/app/org.libretro.RetroArch"), ["retroarch-flatpak"]);
    assert_eq!(targets("").len(), 2);
    assert_eq!(targets("ROMs").len(), 2);
}
