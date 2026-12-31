//! OpenEmu and Lutris from databases that SQLite wrote. What their rows mean is tested in
//! `formats`, in the module of the same name.

use super::super::tables;
use super::*;
use crate::testing::vault;
use fixtures::{Snapshot, bytes, disc, jpeg, rom, tree, write, zip};
use formats::model::{Field, MediaType};
use rusqlite::Connection;
use std::collections::HashSet;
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
            // It has the name of a listed game, but is one of its own.
            ("Downloads/Star Otter.nes", &rom::nes(5)),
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
    assert!(!told.contains("Taxes"), "{told}");
    let left_out: Vec<_> = source.notes.iter().filter(|note| note.code == "not-listed").collect();
    assert!(left_out[0].text.starts_with("Files here that the launcher doesn't list: 2"));
}

/// OpenEmu's own folder of saves is private, and Downloads holds other people's as well.
#[test]
fn only_the_save_of_a_listed_game_comes_from_a_folder_outside_the_openemu_library() {
    let home = tempdir().unwrap();
    Connection::open(openemu(home.path())).unwrap().execute_batch(OPENEMU).unwrap();
    let private = "Library/Application Support/OpenEmu/Nestopia/Battery Saves/100%.sav";
    for path in [
        "Downloads/Star Otter.srm",
        "Downloads/Moss.srm",
        "Downloads/saves/Moss.srm",
        "Downloads/Letters/Taxes.sav",
        private,
    ] {
        write(home.path(), path, path.as_bytes());
    }
    let source = read(home.path());
    assert_eq!(source.saves, [home.path().join("Downloads/Star Otter.srm")]);
    let (_dir, vault) = vault();
    let saves = import(&vault, &source).saves.unwrap();
    assert_eq!((saves.files, saves.in_vault), (1, 1));
    assert_eq!(saves.left_out, ["the emulators used with OpenEmu"]);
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

/// Games of Lutris as `name, runner, platform, directory, main_file`.
fn lutris(home: &Path, games: &[[&str; 5]], files: &[(&str, &[u8])]) {
    tree(home, files);
    fs::create_dir_all(home.join(".local/share/lutris")).unwrap();
    let db = Connection::open(home.join(".local/share/lutris/pga.db")).unwrap();
    let table = "CREATE TABLE games (id INTEGER PRIMARY KEY, name TEXT, platform TEXT,
        runner TEXT, directory TEXT, configpath TEXT)";
    db.execute_batch(table).unwrap();
    for [name, runner, platform, directory, file] in games {
        let row = "INSERT INTO games (name, platform, runner, directory, configpath)
            VALUES (?1, ?2, ?3, ?4, ?1)";
        db.execute(row, (name, platform, runner, directory)).unwrap();
        let settings = format!("game:\n  main_file: {file}\n");
        write(home, &format!(".config/lutris/games/{name}.yml"), settings.as_bytes());
    }
}

/// The console and the parts of each game, by its key.
fn found(source: &Source) -> Vec<(&str, Option<&str>, Vec<&str>)> {
    let games = source.games.iter();
    let about = games.map(|game| {
        let parts = game.parts.iter().map(|part| &*part.name).collect();
        (game.key(), source.groups[game.group].system.as_deref(), parts)
    });
    about.collect()
}

#[test]
fn a_shared_folder_of_lutris_brings_only_the_file_of_the_game() {
    let home = tempdir().unwrap();
    lutris(
        home.path(),
        &[
            ["Moss", "dosbox", "MS-DOS", "/home/ada/Games", "/home/ada/Games/MOSS.EXE"],
            ["Tide", "xenia", "Microsoft Xbox 360", "", "/home/ada/Downloads/default.xex"],
            ["Fern", "snes9x", "Nintendo SNES", "", "/home/ada/Games/Fern.sfc"],
        ],
        &[
            ("Games/MOSS.EXE", b"moss"),
            ("Games/Fern.sfc", &rom::snes(1, false)),
            ("Games/Taxes.pdf", b"private"),
            ("Games/Other/Letter.txt", b"private"),
            ("Downloads/default.xex", b"tide"),
            ("Downloads/Taxes.pdf", b"private"),
            ("Downloads/Letters/a.txt", b"private"),
        ],
    );
    let source = read(home.path());
    let (_dir, vault) = vault();
    let report = import(&vault, &source);
    assert_eq!((report.games_added, &report.failed), (3, &vec![]));
    let mut files: Vec<String> = releases(&vault)
        .iter()
        .flat_map(|release| &release.parts)
        .map(|part| part.name.rsplit('/').next().unwrap().to_string())
        .collect();
    files.sort_unstable();
    assert_eq!(files, ["Fern.sfc", "MOSS.EXE", "default.xex"]);
    let told = format!("{:?} {:?} {:?}", source.unknown, source.loose, source.saves);
    assert!(!told.contains("Taxes") && !told.contains("etter"), "{told}");
}

/// The archives say nothing, so only OpenEmu knows the console.
#[test]
fn two_folders_with_one_name_keep_their_consoles_and_their_games() {
    let home = tempdir().unwrap();
    tree(
        home.path(),
        &[
            (&format!("{LIBRARY}/roms/Games/Orbit.zip"), &zip(&[("a.bin", b"aa")])),
            ("Games/Orbit.zip", &zip(&[("b.bin", b"bb")])),
        ],
    );
    let db = Connection::open(home.path().join(LIBRARY).join("Library.storedata")).unwrap();
    db.execute_batch(
        "CREATE TABLE ZSYSTEM (Z_PK, ZSYSTEMIDENTIFIER); CREATE TABLE ZIMAGE (Z_PK);
        CREATE TABLE ZGAME (Z_PK, ZNAME, ZSYSTEM); CREATE TABLE ZROM (Z_PK, ZGAME, ZLOCATION);
        INSERT INTO ZSYSTEM VALUES (1, 'openemu.system.nes'), (2, 'openemu.system.snes');
        INSERT INTO ZGAME VALUES (1, 'Inside', 1), (2, 'Outside', 2);
        INSERT INTO ZROM VALUES (1, 1, 'Games/Orbit.zip'),
            (2, 2, 'file:///Users/ada/Games/Orbit.zip');",
    )
    .unwrap();
    drop(db);
    let source = read(home.path());
    let one = [source.games[0].key().to_string()].into_iter().collect();
    let choices = Choices { picked: Some(one), ..Choices::default() };
    let (_dir, picked) = vault();
    assert_eq!(start(&picked, &source, &choices, &()).unwrap().games_added, 1);

    let (_dir, vault) = vault();
    import(&vault, &source);
    let releases = releases(&vault);
    assert_eq!(by_title(&releases, "Inside").system, "nes");
    assert_eq!(by_title(&releases, "Outside").system, "snes");
}

/// `Games` has games of two consoles, and its folder `snes` one for a third.
#[test]
fn the_games_of_a_console_in_a_folder_are_not_those_of_the_folder_with_its_name() {
    let home = tempdir().unwrap();
    let archive = |name: &str| zip(&[(name, name.as_bytes())]);
    lutris(
        home.path(),
        &[
            ["A", "snes9x", "Nintendo SNES", "", "/home/ada/Games/A.zip"],
            ["B", "mednafen", "Nintendo NES", "", "/home/ada/Games/B.zip"],
            ["C", "mgba", "Nintendo Game Boy Advance", "", "/home/ada/Games/snes/C.zip"],
        ],
        &[
            ("Games/A.zip", &archive("a.bin")),
            ("Games/B.zip", &archive("b.bin")),
            ("Games/snes/C.zip", &archive("c.bin")),
        ],
    );
    let source = read(home.path());
    let expected = [
        ("Games/A.zip", Some("snes"), vec!["A.zip"]),
        ("Games/B.zip", Some("nes"), vec!["B.zip"]),
        ("Games/snes/C.zip", Some("gba"), vec!["C.zip"]),
    ];
    assert_eq!(found(&source), expected);
    let ids: HashSet<&String> = source.groups.iter().map(|group| &group.id).collect();
    assert_eq!(ids.len(), 3, "a choice for one is none for another");
}

#[test]
fn of_two_lutris_games_with_one_file_the_first_leads() {
    let home = tempdir().unwrap();
    lutris(
        home.path(),
        &[
            ["First", "snes9x", "Nintendo SNES", "", "/home/ada/Games/Same.zip"],
            ["Second", "mednafen", "Nintendo NES", "", "/home/ada/Games/Same.zip"],
        ],
        &[("Games/Same.zip", &zip(&[("a.bin", b"aa")]))],
    );
    let source = read(home.path());
    assert_eq!(found(&source), [("Games/Same.zip", Some("snes"), vec!["Same.zip"])]);
    let (_dir, vault) = vault();
    import(&vault, &source);
    assert_eq!(releases(&vault)[0].title(), "First");
}

#[test]
fn discs_of_two_consoles_with_one_name_stay_two_games() {
    let home = tempdir().unwrap();
    lutris(
        home.path(),
        &[
            ["Kelp", "mednafen", "Sega Saturn", "", "/home/ada/Games/Kelp (Disc 1).chd"],
            ["Kelp2", "duckstation", "Sony PlayStation", "", "/home/ada/Games/Kelp (Disc 2).chd"],
        ],
        &[
            ("Games/Kelp (Disc 1).chd", &disc::chd(1, b"CHT2", None)),
            ("Games/Kelp (Disc 2).chd", &disc::chd(2, b"CHT2", None)),
        ],
    );
    let source = read(home.path());
    let expected = [
        ("Games/Kelp (Disc 1).chd", Some("saturn"), vec!["Kelp (Disc 1).chd"]),
        ("Games/Kelp (Disc 2).chd", Some("psx"), vec!["Kelp (Disc 2).chd"]),
    ];
    assert_eq!(found(&source), expected);
}

/// Their names say nothing, but Lutris lists them as the disks of one game.
#[test]
fn the_disks_of_one_lutris_game_are_one_game() {
    let home = tempdir().unwrap();
    let files: [(&str, &[u8]); 2] = [("Games/front.st", b"a"), ("Games/back.st", b"b")];
    lutris(home.path(), &[["Kelp", "hatari", "Atari ST", "", ""]], &files);
    let settings = b"game:\n  disk-a: ~/Games/front.st\n  disk-b: ~/Games/back.st\n";
    write(home.path(), ".config/lutris/games/Kelp.yml", settings);
    let source = read(home.path());
    let expected = [("Games/front.st", Some("atarist"), vec!["front.st", "back.st"])];
    assert_eq!(found(&source), expected);
}

/// The sets that an arcade game doesn't start without lie beside it, but Lutris names only one.
#[test]
fn an_arcade_game_of_lutris_brings_the_sets_that_it_needs() {
    let home = tempdir().unwrap();
    super::arcade_import::library(&home.path().join("Games"), true);
    let file = "/home/ada/Games/arcade/orbitkj.zip";
    // The folder of two consoles is that of none.
    let fern = "/home/ada/Games/arcade/Fern.sfc";
    let games =
        [["Kite", "mame", "Arcade", "", file], ["Fern", "snes9x", "Nintendo SNES", "", fern]];
    lutris(home.path(), &games, &[("Games/arcade/Fern.sfc", b"fern")]);
    let source = read_with(home.path(), None, &[super::arcade_import::sets("1")]);
    let mut names: Vec<&str> = source
        .games
        .iter()
        .flat_map(|game| game.files())
        .map(|(_, file)| file.path.file_name().unwrap().to_str().unwrap())
        .collect();
    names.sort_unstable();
    names.dedup();
    let expected =
        ["Fern.sfc", "orbbios.zip", "orbitk.chd", "orbitk.zip", "orbitkj.zip", "orbsnd.zip"];
    assert_eq!(names, expected, "and not mystery.zip");
}

fn numbers(path: &Path) -> Connection {
    let db = Connection::open(path).unwrap();
    let rows = "CREATE TABLE games (id INTEGER PRIMARY KEY, name TEXT);
        WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM n WHERE x < 5000)
        INSERT INTO games SELECT x, 'Game number ' || x || ' with a long name' FROM n;";
    db.execute_batch(rows).unwrap();
    db
}

fn games(database: &formats::read::database::Database) -> usize {
    database.tables["games"].len()
}

/// SQLite itself reads such a file without an error, and gives wrong rows.
#[test]
fn a_database_that_was_cut_short_is_refused_by_name() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("pga.db");
    drop(numbers(&path));
    let good = fs::read(&path).unwrap();
    for cut in [100, 3000, 4000] {
        fs::write(&path, &good[..good.len() - cut]).unwrap();
        let error =
            tables::read(&path).err().unwrap_or_else(|| panic!("{cut} bytes less")).to_string();
        assert!(error.contains("pga.db"), "{error}");
    }
}

#[test]
fn a_database_that_changes_while_it_is_copied_is_refused() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("pga.db");
    let db = numbers(&path);
    assert_eq!(games(&tables::read_while(&path, || ()).unwrap()), 5000);
    let write = || db.execute_batch("INSERT INTO games VALUES (9000, 'New')").unwrap();
    let error = tables::read_while(&path, write).unwrap_err().to_string();
    assert!(error.contains("pga.db changed while it was read"), "{error}");
}

/// A program that was cut off in the middle of a change leaves the old pages in a journal.
#[test]
fn a_change_that_was_never_finished_is_taken_back() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("pga.db");
    let db = numbers(&path);
    db.execute_batch(
        "PRAGMA cache_size = 5; PRAGMA cache_spill = 5; BEGIN;
        UPDATE games SET name = 'x' || name; DELETE FROM games WHERE id > 100;",
    )
    .unwrap();
    // What is on the drive at this moment.
    let copy = tempdir().unwrap();
    for file in ["pga.db", "pga.db-journal"] {
        fs::copy(dir.path().join(file), copy.path().join(file)).unwrap();
    }
    let read = tables::read(&copy.path().join("pga.db")).unwrap();
    assert_eq!(games(&read), 5000);
    assert_eq!(read.tables["games"][0]["name"], "Game number 1 with a long name");
}

#[test]
fn a_table_that_only_its_program_can_read_is_skipped() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("pga.db");
    let odd = "PRAGMA writable_schema = ON; INSERT INTO sqlite_master
        VALUES ('table', 'odd', 'odd', 0, 'CREATE VIRTUAL TABLE odd USING nothere(x)');";
    numbers(&path).execute_batch(odd).unwrap();
    assert_eq!(games(&tables::read(&path).unwrap()), 5000);
}

#[test]
fn a_database_on_a_read_only_drive_is_read() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("pga.db");
    let db = numbers(&path);
    // A new row that waits beside the database makes SQLite write into the copy.
    db.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA wal_autocheckpoint = 0;
        INSERT INTO games VALUES (9000, 'New');",
    )
    .unwrap();
    let copy = tempdir().unwrap();
    let files = ["pga.db", "pga.db-wal"].map(|file| copy.path().join(file));
    let set = |read_only: bool| {
        for file in &files {
            let mut permissions = fs::metadata(file).unwrap().permissions();
            permissions.set_readonly(read_only);
            fs::set_permissions(file, permissions).unwrap();
        }
    };
    for file in &files {
        fs::copy(dir.path().join(file.file_name().unwrap()), file).unwrap();
    }
    set(true);
    let read = tables::read(&files[0]);
    // Windows can't delete a file that is read-only.
    set(false);
    assert_eq!(games(&read.unwrap()), 5001);
}
