//! Libraries of OpenEmu and Lutris from the rows of their databases. The engine's test of the
//! same name reads real databases.

use super::database::{Database, Row, databases, read_tables};
use super::{ReadError, picture_type};
use crate::detect::{Found, detect};
use crate::model::{Field, MediaType, SourceEntry, SourceLibrary};
use fixtures::{jpeg, tree, write};
use std::path::{Path, PathBuf};
use tempfile::{TempDir, tempdir};

/// `row("Z_PK=1 ZNAME=Star_Otter")`, with `_` for a space in a value.
fn row(cells: &str) -> Row {
    let cells = cells.split(' ').filter_map(|cell| cell.split_once('='));
    cells.map(|(name, value)| (name.into(), value.replace('_', " "))).collect()
}

fn database(path: PathBuf, tables: &[(&str, &[&str])]) -> Database {
    let rows = |rows: &[&str]| rows.iter().map(|cells| row(cells)).collect();
    let tables = tables.iter().map(|(name, cells)| (name.to_string(), rows(cells)));
    Database { path, tables: tables.collect() }
}

fn found(chosen: &Path, product: &str) -> Found {
    let found = detect(chosen).remove(0);
    assert_eq!((&*found.product, found.can_read), (product, true));
    found
}

fn entry<'a>(library: &'a SourceLibrary, key: &str) -> &'a SourceEntry {
    let keys: Vec<&str> = library.entries.iter().map(|entry| &*entry.key).collect();
    let entry = library.entries.iter().find(|entry| entry.key == key);
    entry.unwrap_or_else(|| panic!("{key} is not among {keys:?}"))
}

fn field(entry: &SourceEntry, field: Field) -> Option<&str> {
    entry.fields.get(&field).map(String::as_str)
}

fn notes<'a>(library: &'a SourceLibrary, code: &str) -> Vec<&'a str> {
    library.notes.iter().filter(|note| note.code == code).map(|note| &*note.text).collect()
}

const LIBRARY: &str = "Library/Application Support/OpenEmu/Game Library";
const UUID: &str = "0F8FAD5B-D9CB-469F-A165-70867728950E";

/// The lines for OpenEmu in the fixture of the card: one relative and one full address, and a
/// cover without a file type.
fn openemu(home: &Path, rows: &[(&str, &[&str])]) -> SourceLibrary {
    tree(
        home,
        &[
            (&format!("{LIBRARY}/Library.storedata"), b"read by the engine"),
            (&format!("{LIBRARY}/roms/Nintendo (NES)/100%.nes"), b"a"),
            (&format!("{LIBRARY}/roms/Game Boy/Drift.gbc"), b"b"),
            (&format!("{LIBRARY}/Artwork/{UUID}"), &jpeg(8, 8, [200, 0, 0])),
            ("Downloads/Star Otter (USA).sfc", b"c"),
            ("Downloads/Taxes.pdf", b"d"),
        ],
    );
    let found = found(home, "openemu");
    let path = databases(&found).remove(0);
    read_tables(&found, &[database(path, rows)]).unwrap()
}

const SYSTEMS: (&str, &[&str]) = (
    "ZSYSTEM",
    &[
        "Z_PK=1 ZSYSTEMIDENTIFIER=openemu.system.nes",
        "Z_PK=2 ZSYSTEMIDENTIFIER=openemu.system.snes",
        "Z_PK=3 ZSYSTEMIDENTIFIER=openemu.system.gb",
    ],
);

fn fixture() -> (TempDir, SourceLibrary) {
    let home = tempdir().unwrap();
    let image = format!("Z_PK=7 ZRELATIVEPATH={UUID}");
    let library = openemu(
        home.path(),
        &[
            SYSTEMS,
            ("ZIMAGE", &[&image]),
            (
                "ZGAME",
                &[
                    "Z_PK=1 ZNAME=100% ZGAMETITLE=Hundred_Percent ZSYSTEM=1 ZRATING=0",
                    "Z_PK=2 ZNAME=My_Otter ZGAMETITLE=Star_Otter ZGAMEDESCRIPTION=An_otter. \
                     ZSYSTEM=2 ZRATING=4 ZBOXIMAGE=7",
                    "Z_PK=3 ZNAME=Drift ZSYSTEM=3",
                ],
            ),
            (
                "ZROM",
                &[
                    "Z_PK=1 ZGAME=1 ZLOCATION=./Nintendo%20(NES)/100%25.nes ZPLAYCOUNT=0 \
                     ZPLAYTIME=0",
                    "Z_PK=2 ZGAME=2 ZLOCATION=file:///Users/ada/Downloads/Star%20Otter%20(USA).sfc \
                     ZFAVORITE=1 ZPLAYCOUNT=3 ZPLAYTIME=125.6 ZLASTPLAYED=0.5 ZMD5=abc",
                    "Z_PK=3 ZGAME=3 ZLOCATION=Game%20Boy/Drift.gbc",
                    "Z_PK=4 ZGAME=3 ZLOCATION=Game%20Boy/Gone.gb",
                    "Z_PK=5 ZFILENAME=Lost.gb",
                ],
            ),
            ("ZABSTRACTCOLLECTION", &["Z_PK=1 ZNAME=Water", "Z_PK=2 ZNAME=Empty"]),
            ("Z_1GAMES", &["Z_1COLLECTIONS=1 Z_5GAMES=2"]),
        ],
    );
    (home, library)
}

#[test]
fn openemu_games_are_found_by_their_addresses() {
    let (home, library) = fixture();
    let roms = home.path().join(LIBRARY).join("roms");
    let percent = entry(&library, "Nintendo (NES)/100%.nes");
    assert_eq!(percent.path, roms.join("Nintendo (NES)/100%.nes"));
    assert_eq!(percent.system.as_deref(), Some("nes"));
    // The home folder of the address is that of another computer.
    let otter = entry(&library, "Downloads/Star Otter (USA).sfc");
    assert_eq!(otter.path, home.path().join("Downloads/Star Otter (USA).sfc"));
    assert_eq!(otter.system.as_deref(), Some("snes"));
    // OpenEmu has one console for both kinds of Game Boy, so the file has to say which.
    assert_eq!(entry(&library, "Game Boy/Drift.gbc").system, None);
    assert_eq!(library.entries.len(), 3);

    assert_eq!(library.unfiled.len(), 1);
    assert_eq!(library.unfiled[0].path, roms.join("Game Boy/Gone.gb"));
    let missing = notes(&library, "entry-without-file");
    assert_eq!(missing.len(), 2);
    assert!(missing[1].starts_with("Lost.gb: "), "{missing:?}");
}

#[test]
fn openemu_details_and_the_cover_come_along() {
    let (home, library) = fixture();
    let percent = entry(&library, "Nintendo (NES)/100%.nes");
    // `name` is still the file name, so what OpenEmu looked up says more.
    assert_eq!(percent.fields.len(), 1, "0 means unrated and never played: {:?}", percent.fields);
    assert_eq!(field(percent, Field::Title), Some("Hundred Percent"));

    let otter = entry(&library, "Downloads/Star Otter (USA).sfc");
    for (name, value) in [
        (Field::Title, "My Otter"),
        (Field::Description, "An otter."),
        (Field::Rating, "0.8"),
        (Field::Favorite, "true"),
        (Field::PlayCount, "3"),
        (Field::PlayTime, "126"),
        (Field::LastPlayed, "2001-01-01T00:00:00"),
    ] {
        assert_eq!(field(otter, name), Some(value), "{name}");
    }
    let extra = [("gameTitle", "Star Otter"), ("md5", "abc")];
    assert_eq!(otter.extra, extra.map(|(name, value)| (name.to_string(), value.to_string())));
    let [cover] = &otter.media[..] else { panic!("{:?}", otter.media) };
    assert_eq!(cover.kind, MediaType::Cover);
    assert_eq!(cover.path, home.path().join(LIBRARY).join("Artwork").join(UUID));
    assert_eq!(picture_type(&cover.path), Some("jpg"));

    let [collection] = &library.collections[..] else { panic!("{:?}", library.collections) };
    assert_eq!((&*collection.name, &collection.entries), ("Water", &vec![otter.key.clone()]));
}

#[test]
fn a_folder_outside_the_openemu_library_gives_only_its_listed_games() {
    let (home, library) = fixture();
    let systems: Vec<(&str, Option<&str>)> =
        library.systems.iter().map(|s| (&*s.folder, s.system.as_deref())).collect();
    let expected =
        [("Downloads", Some("snes")), ("Game Boy", None), ("Nintendo (NES)", Some("nes"))];
    assert_eq!(systems, expected);
    assert_eq!(library.listed_only, [home.path().join("Downloads")]);
}

#[test]
fn an_openemu_picture_of_an_unknown_type_is_noted() {
    let home = tempdir().unwrap();
    write(home.path(), &format!("{LIBRARY}/Artwork/TIFF"), b"II*\0 a type the app can't show");
    let library = openemu(
        home.path(),
        &[
            SYSTEMS,
            ("ZIMAGE", &["Z_PK=1 ZRELATIVEPATH=TIFF"]),
            ("ZGAME", &["Z_PK=3 ZNAME=Drift ZSYSTEM=3 ZBOXIMAGE=1"]),
            ("ZROM", &["ZGAME=3 ZLOCATION=Game%20Boy/Drift.gbc"]),
        ],
    );
    assert!(library.entries[0].media.is_empty());
    assert_eq!(notes(&library, "unknown-picture").len(), 1);
}

#[test]
fn openemu_names_with_accents_are_found_however_they_are_written() {
    let home = tempdir().unwrap();
    let composed = format!("{LIBRARY}/roms/Nintendo (NES)/Oc\u{e9}an.nes");
    write(home.path(), &composed, b"x");
    let library = openemu(
        home.path(),
        &[
            SYSTEMS,
            ("ZIMAGE", &[]),
            ("ZGAME", &["Z_PK=1 ZSYSTEM=1"]),
            // `e` and an accent of its own.
            ("ZROM", &["ZGAME=1 ZLOCATION=Nintendo%20(NES)/Oce%CC%81an.nes"]),
        ],
    );
    assert_eq!(library.entries[0].path, home.path().join(composed));
}

#[test]
fn openemu_asks_for_games_that_are_no_longer_beside_the_library() {
    let folder = tempdir().unwrap();
    tree(
        folder.path(),
        &[("Library.storedata", b""), ("Artwork/", b""), ("Elsewhere/NES/Orbit.nes", b"x")],
    );
    let mut found = found(folder.path(), "openemu");
    let tables = [
        SYSTEMS,
        ("ZIMAGE", &[]),
        ("ZGAME", &["Z_PK=1 ZSYSTEM=1"]),
        ("ZROM", &["ZGAME=1 ZLOCATION=NES/Orbit.nes"]),
    ];
    let database = database(databases(&found).remove(0), &tables);
    let Err(ReadError::FolderMissing { configured, .. }) = super::read(&found) else { panic!() };
    found.moved.insert(configured, folder.path().join("Elsewhere"));
    let library = read_tables(&found, &[database]).unwrap();
    assert_eq!(library.entries[0].path, folder.path().join("Elsewhere/NES/Orbit.nes"));
}

#[test]
fn another_database_with_the_name_of_openemu_is_refused() {
    let home = tempdir().unwrap();
    openemu(home.path(), &[SYSTEMS, ("ZIMAGE", &[]), ("ZGAME", &[]), ("ZROM", &[])]);
    let found = found(home.path(), "openemu");
    let error = read_tables(&found, &[database(databases(&found).remove(0), &[])]).unwrap_err();
    assert!(error.to_string().ends_with("the database has no table ZGAME"), "{error}");
}

const LUTRIS: &str = ".local/share/lutris";

/// The settings of a game as Lutris writes them.
fn yml(file: &str) -> Vec<u8> {
    format!("game:\n  core: snes9x\n  main_file: {file}\nsystem: {{}}\n").into_bytes()
}

fn lutris(home: &Path) -> SourceLibrary {
    let cover = jpeg(8, 8, [0, 0, 200]);
    // PyYAML breaks long lines and writes letters beyond ASCII as codes.
    let long = "/home/ada/Games/roms/A long name with many words\n    (World) (Rev 1).gba";
    let accent = r#""/home/ada/Games/roms/Oc\xE9an.gbc""#;
    tree(
        home,
        &[
            (&format!("{LUTRIS}/pga.db"), b"read by the engine"),
            (&format!("{LUTRIS}/coverart/star-otter.jpg"), &cover),
            (&format!("{LUTRIS}/banners/star-otter.png"), &cover),
            (".local/share/icons/hicolor/128x128/apps/lutris_star-otter.png", &cover),
            (".config/lutris/games/star-otter-1.yml", &yml("/home/ada/Games/roms/Star Otter.sfc")),
            (".config/lutris/games/long-2.yml", &yml(long)),
            // Written before Lutris had a settings folder.
            (&format!("{LUTRIS}/games/accent-3.yml"), &yml(accent)),
            (".config/lutris/games/gone-4.yml", &yml("/home/ada/Games/roms/Gone.sfc")),
            (".config/lutris/games/broken-5.yml", b"game: [\n"),
            (
                ".config/lutris/games/disks-6.yml",
                b"game:\n  main_file: /home/ada/Games/Reef (Disk 1).adf\n  disks:\n  \
                  - /home/ada/Games/Reef (Disk 1).adf\n  - /home/ada/Games/Reef (Disk 2).adf\n",
            ),
            (
                ".config/lutris/games/disc-7.yml",
                &yml("/home/ada/Games/PS3/Tide/PS3_GAME/USRDIR/EBOOT.BIN"),
            ),
            (".config/lutris/games/dos-8.yml", &yml("/home/ada/Games/Moss/GAME/MOSS.EXE")),
            (".config/lutris/games/dos-9.yml", &yml("/home/ada/Downloads/FERN.EXE")),
            (".config/lutris/games/none-10.yml", b"game: {}\n"),
            ("Games/roms/Star Otter.sfc", b"a"),
            ("Games/roms/A long name with many words (World) (Rev 1).gba", b"b"),
            ("Games/roms/Oc\u{e9}an.gbc", b"c"),
            ("Games/Reef (Disk 1).adf", b"d"),
            ("Games/Reef (Disk 2).adf", b"e"),
            ("Games/PS3/Tide/PS3_GAME/USRDIR/EBOOT.BIN", b"f"),
            ("Games/Moss/GAME/MOSS.EXE", b"g"),
            ("Downloads/FERN.EXE", b"h"),
        ],
    );
    let found = found(home, "lutris");
    let games: &[&str] = &[
        "id=1 name=Star_Otter sortname=Otter slug=star-otter runner=libretro year=1993 \
         platform=Nintendo_SNES lastplayed=1798740300 playtime=1.5 configpath=star-otter-1 \
         notes=Beat_it",
        "id=2 name=Long slug=long runner=mgba platform=Nintendo_Game_Boy_Advance playtime=0.0 \
         configpath=long-2",
        "id=3 name=Accent slug=accent runner=mednafen platform=Nintendo_Game_Boy_(Color) \
         configpath=accent-3",
        "id=4 name=Gone runner=snes9x platform=Nintendo_SNES configpath=gone-4",
        "id=5 name=Broken runner=snes9x platform=Nintendo_SNES configpath=broken-5",
        "id=6 name=Reef runner=fsuae platform=Amiga_500 configpath=disks-6",
        "id=7 name=Tide runner=rpcs3 platform=Sony_PlayStation_3 configpath=disc-7",
        "id=8 name=Moss runner=dosbox platform=MS-DOS configpath=dos-8 \
         directory=/home/ada/Games/Moss",
        "id=9 name=Fern runner=dosbox platform=MS-DOS configpath=dos-9",
        "id=10 name=Nothing runner=scummvm platform=Linux configpath=none-10",
        "id=11 name=Store_Game runner=steam platform=Linux configpath=store-11",
        "id=12 name=Setup runner=wine platform=Windows configpath=setup-12",
        "id=13 name=Not_installed",
    ];
    let tables: &[(&str, &[&str])] = &[
        ("games", games),
        ("categories", &["id=1 name=favorite", "id=2 name=.hidden", "id=3 name=Water"]),
        (
            "games_categories",
            &[
                "game_id=1 category_id=1",
                "game_id=1 category_id=3",
                "game_id=2 category_id=2",
                "game_id=11 category_id=3",
            ],
        ),
    ];
    read_tables(&found, &[database(databases(&found).remove(0), tables)]).unwrap()
}

#[test]
fn lutris_gives_only_games_that_an_emulator_plays() {
    let home = tempdir().unwrap();
    let library = lutris(home.path());
    let games: Vec<(&str, Option<&str>)> =
        library.entries.iter().map(|e| (&*e.key, e.system.as_deref())).collect();
    let expected = [
        ("Downloads/FERN.EXE", Some("dos")),
        ("Games/Moss", Some("dos")),
        ("Games/PS3/Tide", Some("ps3")),
        ("Games/Reef (Disk 1).adf", Some("amiga")),
        ("Games/Reef (Disk 2).adf", Some("amiga")),
        ("Games/roms/A long name with many words (World) (Rev 1).gba", Some("gba")),
        ("Games/roms/Oc\u{e9}an.gbc", None),
        ("Games/roms/Star Otter.sfc", Some("snes")),
    ];
    assert_eq!(games, expected);
    let left_out = notes(&library, "no-emulator");
    assert_eq!(left_out.len(), 1);
    assert!(left_out[0].starts_with("3 entries"), "{left_out:?}");
    let missing = notes(&library, "entry-without-file");
    let starts = ["Gone: ", "Nothing: "];
    assert!(missing.iter().zip(starts).all(|(note, start)| note.starts_with(start)), "{missing:?}");
    assert_eq!(missing.len(), 2);
    assert_eq!(notes(&library, "broken-list").len(), 1);
    assert_eq!(notes(&library, "missing-part").len(), 1, "a DOS game without a folder of its own");
}

#[test]
fn lutris_folders_hold_other_things_too() {
    let home = tempdir().unwrap();
    let library = lutris(home.path());
    let folders: Vec<&str> = library.systems.iter().map(|s| &*s.folder).collect();
    assert_eq!(folders, ["Downloads", "Games", "Games/PS3", "Games/roms"]);
    // `Games` has a DOS game and one for the Amiga.
    assert_eq!(library.systems[1].system, None);
    assert_eq!(library.systems[2].system.as_deref(), Some("ps3"));
    assert_eq!(library.listed_only.len(), 4);
}

#[test]
fn lutris_details_and_pictures_come_along() {
    let home = tempdir().unwrap();
    let library = lutris(home.path());
    let otter = entry(&library, "Games/roms/Star Otter.sfc");
    for (name, value) in [
        (Field::Title, "Star Otter"),
        (Field::SortTitle, "Otter"),
        (Field::ReleaseDate, "1993"),
        (Field::LastPlayed, "2026-12-31T18:05:00"),
        (Field::PlayTime, "5400"),
        (Field::Favorite, "true"),
    ] {
        assert_eq!(field(otter, name), Some(value), "{name}");
    }
    let extra = [
        ("runner", "libretro"),
        ("core", "snes9x"),
        ("platform", "Nintendo SNES"),
        ("notes", "Beat it"),
    ];
    assert_eq!(otter.extra, extra.map(|(name, value)| (name.to_string(), value.to_string())));
    let kinds: Vec<MediaType> = otter.media.iter().map(|media| media.kind).collect();
    assert_eq!(kinds, [MediaType::Cover, MediaType::Other, MediaType::Other]);

    let long = entry(&library, "Games/roms/A long name with many words (World) (Rev 1).gba");
    assert_eq!(field(long, Field::Hidden), Some("true"));
    assert_eq!(field(long, Field::PlayTime), None);
    let [collection] = &library.collections[..] else { panic!("{:?}", library.collections) };
    assert_eq!((&*collection.name, &collection.entries), ("Water", &vec![otter.key.clone()]));
}

#[test]
fn lutris_from_flatpak_is_read_beside_the_other() {
    let home = tempdir().unwrap();
    let flatpak = ".var/app/net.lutris.Lutris";
    tree(
        home.path(),
        &[
            (&format!("{LUTRIS}/pga.db"), b""),
            (&format!("{flatpak}/data/lutris/pga.db"), b""),
            (&format!("{flatpak}/config/lutris/games/orbit-1.yml"), &yml("/home/ada/Orbit.sfc")),
            ("Orbit.sfc", b"a"),
        ],
    );
    let found = found(home.path(), "lutris");
    let paths = databases(&found);
    assert_eq!(paths.len(), 2);
    let game = "id=1 name=Orbit runner=snes9x platform=Nintendo_SNES configpath=orbit-1";
    let read = [
        database(paths[0].clone(), &[("games", &[])]),
        database(paths[1].clone(), &[("games", &[game])]),
    ];
    let library = read_tables(&found, &read).unwrap();
    assert_eq!(library.entries.len(), 1);
    assert_eq!(library.entries[0].path, home.path().join("Orbit.sfc"));
}
