//! OpenEmu and Lutris from databases that SQLite wrote. What their rows mean is tested in
//! `formats`, in the module of the same name.

use super::*;
use crate::testing::vault;
use fixtures::{Snapshot, bytes, jpeg, rom, tree};
use formats::model::{Field, MediaType};
use rusqlite::Connection;
use std::fs;
use std::path::PathBuf;
use tempfile::tempdir;

const LIBRARY: &str = "Library/Application Support/OpenEmu/Game Library";

const OPENEMU: &str = "
    CREATE TABLE ZSYSTEM (Z_PK INTEGER PRIMARY KEY, ZSYSTEMIDENTIFIER VARCHAR, ZICON BLOB);
    CREATE TABLE ZIMAGE (Z_PK INTEGER PRIMARY KEY, ZRELATIVEPATH VARCHAR);
    CREATE TABLE ZGAME (Z_PK INTEGER PRIMARY KEY, ZNAME VARCHAR, ZGAMETITLE VARCHAR,
        ZSYSTEM INTEGER, ZBOXIMAGE INTEGER, ZRATING INTEGER);
    CREATE TABLE ZROM (Z_PK INTEGER PRIMARY KEY, ZGAME INTEGER, ZLOCATION VARCHAR,
        ZPLAYCOUNT INTEGER, ZPLAYTIME FLOAT, ZLASTPLAYED TIMESTAMP, ZFAVORITE INTEGER);
    INSERT INTO ZSYSTEM VALUES (1, 'openemu.system.nes', x'00'), (2, 'openemu.system.gb', NULL),
        (3, 'openemu.system.psx', NULL);
    INSERT INTO ZIMAGE VALUES (1, '0F8FAD5B-D9CB-469F-A165-70867728950E');
    INSERT INTO ZGAME VALUES (1, '100%', 'Hundred Percent', 1, 1, 4), (2, 'Drift', NULL, 2, NULL, 0),
        (3, 'Star Otter', NULL, 3, NULL, 0);
    INSERT INTO ZROM VALUES (1, 1, './Nintendo%20(NES)/100%25.nes', 3, 125.6, 0.5, 1),
        (2, 2, 'Game%20Boy/Drift.gbc', 0, 0, NULL, 0),
        (3, 3, 'file:///Users/ada/Downloads/Star%20Otter.m3u', 0, 0, NULL, 0);";

/// The home folder of somebody with OpenEmu, who keeps one game among the downloads.
fn openemu(home: &Path) -> PathBuf {
    let cue =
        b"FILE \"Star Otter (Track 1).bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n";
    tree(
        home,
        &[
            (&format!("{LIBRARY}/roms/Nintendo (NES)/100%.nes"), &rom::nes(1)),
            (&format!("{LIBRARY}/roms/Game Boy/Drift.gbc"), &rom::gbc(2)),
            (
                &format!("{LIBRARY}/Artwork/0F8FAD5B-D9CB-469F-A165-70867728950E"),
                &jpeg(8, 8, [200, 0, 0]),
            ),
            ("Downloads/Star Otter.m3u", b"Star Otter (Disc 1).cue\n"),
            ("Downloads/Star Otter (Disc 1).cue", cue),
            ("Downloads/Star Otter (Track 1).bin", &bytes(3, 4704)),
            ("Downloads/Moss.nes", &rom::nes(4)),
            ("Downloads/Letters/Taxes.pdf", b"private"),
        ],
    );
    home.join(LIBRARY).join("Library.storedata")
}

fn by_title<'a>(releases: &'a [Release], title: &str) -> &'a Release {
    releases.iter().find(|release| release.title() == title).unwrap()
}

#[test]
fn openemu_comes_into_the_vault_and_stays_as_it_was() {
    let home = tempdir().unwrap();
    Connection::open(openemu(home.path())).unwrap().execute_batch(OPENEMU).unwrap();
    let before = Snapshot::take(home.path());
    let source = read(home.path());
    let (_dir, vault) = vault();
    let report = import(&vault, &source);
    assert_eq!((report.games_added, &report.failed), (3, &vec![]));
    assert_eq!(before.diff(&Snapshot::take(home.path())), fixtures::Diff::default());

    let releases = releases(&vault);
    let percent = by_title(&releases, "Hundred Percent");
    assert_eq!(percent.system, "nes");
    assert_eq!(percent.parts[0].name, "100%.nes");
    assert_eq!(percent.fields[&Field::PlayCount].imported.as_deref(), Some("3"));
    let [cover] = &percent.media[..] else { panic!("{:?}", percent.media) };
    assert_eq!(cover.kind, MediaType::Cover);
    assert!(cover.file.path.ends_with(".jpg"), "the content says the type: {}", cover.file.path);
    // OpenEmu has one console for both, and the file says which.
    assert_eq!(by_title(&releases, "Drift").system, "gbc");
}

#[test]
fn a_game_outside_the_openemu_library_comes_with_its_discs_and_nothing_else() {
    let home = tempdir().unwrap();
    Connection::open(openemu(home.path())).unwrap().execute_batch(OPENEMU).unwrap();
    let source = read(home.path());
    let otter = source.games.iter().find(|game| game.name.contains("Otter")).unwrap();
    let mut parts: Vec<&str> = otter.files().map(|(part, _)| &*part.name).collect();
    parts.sort_unstable();
    let expected = ["Star Otter (Disc 1).cue", "Star Otter (Track 1).bin", "Star Otter.m3u"];
    assert_eq!(parts, expected);
    assert_eq!(source.games.len(), 3);
    let told = format!("{:?} {:?} {:?}", source.notes, source.loose, source.saves);
    assert!(!told.contains("Moss") && !told.contains("Taxes"), "{told}");
}

/// The newest changes of a program that is still open are in the file beside its database.
#[test]
fn openemu_changes_that_are_not_in_the_database_yet_are_read() {
    let home = tempdir().unwrap();
    let path = openemu(home.path());
    let open = Connection::open(&path).unwrap();
    open.execute_batch("PRAGMA journal_mode = WAL; PRAGMA wal_autocheckpoint = 0;").unwrap();
    open.execute_batch(OPENEMU).unwrap();
    assert!(home.path().join(LIBRARY).join("Library.storedata-wal").is_file());
    let copy = tempdir().unwrap();
    // Windows can't read the index beside a database that is open, so work on what a backup
    // of the library holds.
    for file in ["Library.storedata", "Library.storedata-wal"] {
        let to = copy.path().join(LIBRARY).join(file);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::copy(home.path().join(LIBRARY).join(file), to).unwrap();
    }
    openemu(copy.path());
    let before = Snapshot::take(copy.path());
    assert_eq!(read(copy.path()).games.len(), 3);
    assert_eq!(before.diff(&Snapshot::take(copy.path())), fixtures::Diff::default());
    assert_eq!(read(home.path()).games.len(), 3, "while the program is open");
}

#[test]
fn a_file_that_is_no_database_is_refused_by_name() {
    let home = tempdir().unwrap();
    fs::write(openemu(home.path()), bytes(9, 5000)).unwrap();
    let request =
        Request { chosen: home.path().into(), found: detect(home.path()).remove(0), media: None };
    let reference = Reference::none();
    let read = Source::read(request, Lists { reference: &reference, arcade: &[] }, &());
    let error = read.err().unwrap().to_string();
    assert!(error.contains("Library.storedata"), "{error}");
}

#[test]
fn lutris_comes_into_the_vault_and_stays_as_it_was() {
    let home = tempdir().unwrap();
    let yml = |file: &str| format!("game:\n  main_file: /home/ada/{file}\n").into_bytes();
    tree(
        home.path(),
        &[
            (".config/lutris/games/orbit-1.yml", &yml("Games/Orbit.sfc")),
            (".config/lutris/games/drift-2.yml", &yml("Games/Drift.gbc")),
            (".config/lutris/games/gone-3.yml", &yml("Games/Gone.sfc")),
            (".local/share/lutris/coverart/orbit.jpg", &jpeg(8, 8, [0, 0, 200])),
            ("Games/Orbit.sfc", &rom::snes(1, false)),
            ("Games/Drift.gbc", &rom::gbc(2)),
            ("Games/Moss.sfc", &rom::snes(3, false)),
        ],
    );
    let path = home.path().join(".local/share/lutris/pga.db");
    let database = "
        CREATE TABLE games (id INTEGER PRIMARY KEY, name TEXT, sortname TEXT, slug TEXT,
            platform TEXT, runner TEXT, directory TEXT, lastplayed INTEGER, installed INTEGER,
            year INTEGER, configpath TEXT, playtime REAL);
        CREATE TABLE categories (id INTEGER PRIMARY KEY, name TEXT);
        CREATE TABLE games_categories (game_id INTEGER, category_id INTEGER);
        INSERT INTO games VALUES
            (1, 'Orbit', NULL, 'orbit', 'Nintendo SNES', 'snes9x', '', 0, 1, 1993, 'orbit-1', 1.5),
            (2, 'Drift', NULL, 'drift', 'Nintendo Game Boy (Color)', 'mednafen', '', 0, 1, NULL,
                'drift-2', 0),
            (3, 'Gone', NULL, 'gone', 'Nintendo SNES', 'snes9x', '', 0, 1, NULL, 'gone-3', 0),
            (4, 'Fern', NULL, 'fern', 'Windows', 'wine', '/home/ada/Games/fern', 0, 1, NULL,
                'fern-4', 0);
        INSERT INTO categories VALUES (1, 'favorite');
        INSERT INTO games_categories VALUES (1, 1);";
    Connection::open(path).unwrap().execute_batch(database).unwrap();
    let before = Snapshot::take(home.path());
    let source = read(home.path());
    let (_dir, vault) = vault();
    let report = import(&vault, &source);
    assert_eq!((report.games_added, &report.failed), (2, &vec![]));
    assert_eq!(before.diff(&Snapshot::take(home.path())), fixtures::Diff::default());

    let releases = releases(&vault);
    let orbit = by_title(&releases, "Orbit");
    assert_eq!((&*orbit.system, orbit.media.len()), ("snes", 1));
    assert_eq!(orbit.fields[&Field::Favorite].imported.as_deref(), Some("true"));
    assert_eq!(orbit.fields[&Field::PlayTime].imported.as_deref(), Some("5400"));
    assert_eq!(by_title(&releases, "Drift").system, "gbc");
}
