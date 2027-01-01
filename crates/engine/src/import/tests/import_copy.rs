use super::*;
use crate::catalog::operations::OperationState;
use crate::catalog::questions::QuestionState;
use crate::hash::sha256;
use crate::import::journal::ReportItem;
use crate::testing::vault;
use fixtures::{Snapshot, bytes, rom, tree, write};
use formats::model::{Field, MediaType, Note};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Mutex;
use tempfile::tempdir;

/// Two games, two covers and a picture nobody can place.
fn library(root: &Path) -> Source {
    fixtures::layout_a(root);
    let orphan = fixtures::png(8, 8, [1, 2, 3]);
    tree(root, &[("ROMs/gb/Orbit.gb", &rom::gb(1)), ("Alternates/Unknown Thing.png", &orphan)]);
    read_a(root)
}

/// Everything that counts in a vault: files with their bytes, and games with their parts.
fn contents(vault: &Vault) -> (BTreeMap<String, String>, Vec<String>) {
    let files = vault.catalog.files_after(0, 1000).unwrap();
    let hash = |path: &str| sha256(&vault.resolve(path).unwrap(), &()).unwrap();
    for file in &files {
        assert_eq!(file.sha256.as_deref(), Some(hash(&file.path).as_str()), "{}", file.path);
    }
    let mut games: Vec<String> = releases(vault)
        .iter()
        .map(|game| {
            let paths = |part: &crate::catalog::releases::Part| {
                (part.name.clone(), part.file.as_ref().map(|file| file.path.clone()))
            };
            let parts: Vec<_> = game.parts.iter().map(paths).collect();
            let media: Vec<_> = game.media.iter().map(|media| &media.file.path).collect();
            format!("{} {} {parts:?} {media:?}", game.system, game.title())
        })
        .collect();
    games.sort();
    (files.into_iter().map(|file| (file.path.clone(), hash(&file.path))).collect(), games)
}

/// Files below `roms` and `media`, whether the catalog knows them or not.
pub(super) fn on_disk(vault: &Vault) -> Vec<String> {
    let mut found = Vec::new();
    for folder in ["roms", "media"] {
        let scan = crate::scan::scan(&vault.root().join(folder), &()).unwrap();
        found.extend(scan.files.iter().map(|file| format!("{folder}/{}", file.path)));
    }
    found.sort();
    found
}

pub(super) fn last_operation(vault: &Vault) -> (i64, OperationState) {
    let operation = &vault.catalog.operations().unwrap()[0];
    (operation.id, operation.state)
}

pub(super) fn go_on(vault: &Vault) -> Report {
    let (id, state) = last_operation(vault);
    assert_eq!(state, OperationState::Interrupted);
    let (request, choices) = journal(vault, id).unwrap();
    let reference = Reference::none();
    let source = Source::read(request, Lists { reference: &reference, arcade: &[] }, &()).unwrap();
    run(vault, &source, &choices, &reference, id, &()).unwrap()
}

#[test]
fn a_game_arrives_with_its_folders_details_and_covers() {
    let dir = tempdir().unwrap();
    let source = library(dir.path());
    let before = Snapshot::take(dir.path());
    let (_vault_dir, vault) = vault();
    let report = import_keeping(&vault, &source);

    assert!(before.diff(&Snapshot::take(dir.path())).is_empty(), "the source is untouched");
    assert_eq!((report.games_added, report.files_written, report.questions), (2, 10, 1));
    assert_eq!(last_operation(&vault).1, OperationState::Done);
    let (files, _) = contents(&vault);
    let paths: Vec<&str> = files.keys().map(String::as_str).collect();
    let expected = [
        "media/psx/covers/Voyage (2).png",
        "media/psx/covers/Voyage.png",
        "media/unmatched/covers/Unknown Thing.png",
        "roms/gb/Orbit.gb",
        "roms/psx/Voyage/D1/Day audio.bin",
        "roms/psx/Voyage/D1/Day data.bin",
        "roms/psx/Voyage/D1/Day.cue",
        "roms/psx/Voyage/D2/Night.bin",
        "roms/psx/Voyage/D2/Night.cue",
        "roms/psx/Voyage/Voyage.m3u",
    ];
    assert_eq!(paths, expected);
    assert_eq!(on_disk(&vault), expected);

    let games = releases(&vault);
    let voyage = games.iter().find(|game| game.system == "psx").unwrap();
    assert_eq!(voyage.title(), "Voyage & Tide");
    assert_eq!(voyage.shown(Field::Rating), Some("0.8"));
    assert_eq!(voyage.entry().unwrap().name, "Voyage.m3u");
    let main = voyage.media.iter().find(|media| media.is_main).unwrap();
    assert_eq!(fs::read(vault.resolve(&main.file.path).unwrap()).unwrap(), fixtures::cover());
    let records = vault.catalog.records(voyage.id).unwrap();
    assert!(records[0].1.extra.iter().any(|(name, _)| name == "x-fixture"));
    assert_eq!(report.releases, [(games[0].id, games[1].id)]);
}

/// ES-DE shows a picture for a folder as well, whether the folder is a game or not.
#[test]
fn a_picture_with_the_name_of_a_folder_costs_no_game() {
    let dir = tempdir().unwrap();
    let cover = |name: &str| format!("ES-DE/downloaded_media/{name}.png");
    let picture = |number: u8| fixtures::png(30, 40, [number, 0, 0]);
    let disc = |number: u64| fixtures::disc::chd(number, b"CHT2", None);
    let list = b"Voyage (Disc 1).chd\nVoyage (Disc 2).chd\n";
    let files: Vec<(String, Vec<u8>)> = vec![
        ("ES-DE/settings/es_settings.xml".into(), Vec::new()),
        ("ES-DE/gamelists/gba/gamelist.xml".into(), b"<gameList />".to_vec()),
        ("ROMs/mame/orbitk.zip".into(), fixtures::zip(&[("one.bin", b"one")])),
        ("ROMs/mame/orbitk/orbitk.chd".into(), disc(3)),
        (cover("mame/covers/orbitk"), picture(1)),
        ("ROMs/psx/Voyage/Voyage.m3u".into(), list.to_vec()),
        ("ROMs/psx/Voyage/Voyage (Disc 1).chd".into(), disc(1)),
        ("ROMs/psx/Voyage/Voyage (Disc 2).chd".into(), disc(2)),
        (cover("psx/covers/Voyage"), picture(2)),
        ("ROMs/psx/Quest/data.res".into(), b"data".to_vec()),
        ("ROMs/psx/Quest/maps/one.map".into(), b"map".to_vec()),
        (cover("psx/covers/Quest"), picture(3)),
        ("ROMs/gba/Hacks/Kite.gba".into(), rom::gba(1)),
        ("ROMs/gba/Hacks/Tide.gba".into(), rom::gba(2)),
        (cover("gba/covers/Hacks"), picture(4)),
    ];
    for (path, bytes) in &files {
        write(dir.path(), path, bytes);
    }
    let source = read(dir.path());
    let (_vault_dir, vault) = vault();
    let report = import(&vault, &source);
    assert_eq!(report.failed, []);

    let mut games: Vec<(String, Vec<String>, usize)> = releases(&vault)
        .into_iter()
        .map(|game| {
            let parts = game.parts.iter().map(|part| part.name.clone()).collect();
            (game.title().to_string(), parts, game.media.len())
        })
        .collect();
    games.sort();
    let game = |title: &str, parts: &[&str], pictures| {
        (title.to_string(), parts.iter().map(|part| part.to_string()).collect(), pictures)
    };
    let expected = [
        game("Kite", &["Kite.gba"], 0),
        game("Quest", &["Quest/data.res", "Quest/maps/one.map"], 1),
        game("Tide", &["Tide.gba"], 0),
        game("Voyage", &["Voyage.m3u", "Voyage (Disc 1).chd", "Voyage (Disc 2).chd"], 1),
        game("orbitk", &["orbitk.zip", "orbitk/orbitk.chd"], 1),
    ];
    assert_eq!(games, expected);
    let noted = |note: &&Note| note.code == "ignored-entry";
    let hacks: Vec<_> = source.notes.iter().filter(noted).map(|note| note.path.clone()).collect();
    assert_eq!(hacks, [Some(dir.path().join("ROMs/gba/Hacks"))], "its picture is noted");
}

/// Version 1.1 lost the games of a folder with a picture, except those that a list names.
#[test]
fn another_import_brings_the_games_that_a_folder_picture_cost() {
    let dir = tempdir().unwrap();
    let list =
        "<gameList><game><path>./Hacks/Kite.gba</path><rating>0.8</rating></game></gameList>";
    let covers = "ES-DE/downloaded_media";
    write(dir.path(), "ES-DE/settings/es_settings.xml", b"");
    write(dir.path(), "ES-DE/gamelists/gba/gamelist.xml", list.as_bytes());
    write(dir.path(), "ROMs/gba/Hacks/Kite.gba", &rom::gba(1));
    write(dir.path(), "ROMs/gba/Hacks/Tide.gba", &rom::gba(2));
    write(dir.path(), &format!("{covers}/gba/covers/Hacks.png"), &fixtures::cover());
    write(dir.path(), "ROMs/psx/Quest/data.res", b"data");
    write(dir.path(), &format!("{covers}/psx/covers/Quest.png"), &fixtures::png(30, 40, [3, 0, 0]));
    let (_vault_dir, vault) = vault();
    let mut lossy = read(dir.path());
    lossy.games.retain(|game| game.key().contains("Kite"));
    import(&vault, &lossy);
    assert_eq!(titles(&vault), ["Kite"]);

    let source = read(dir.path());
    let choices = remembered(&source, &vault).unwrap();
    let plan = planned(&source, &choices, Some(&vault));
    assert_eq!((plan.new_games, plan.existing_games, plan.familiar_games), (2, 1, 0));
    assert_eq!(plan.blockers, []);
    let report = start(&vault, &source, &choices, &()).unwrap();
    assert_eq!((report.failed, report.questions), (vec![], 0));

    let games = releases(&vault).into_iter();
    let mut games: Vec<_> = games.map(|g| (g.title().to_string(), g.media.len())).collect();
    games.sort();
    assert_eq!(games, [("Kite".into(), 0), ("Quest".into(), 1), ("Tide".into(), 0)]);
}

/// Ends the app at every single report, before, during and after each stage.
#[test]
fn a_crash_at_any_point_loses_no_finished_game_and_can_continue() {
    let dir = tempdir().unwrap();
    // Small, because it is imported again for every report.
    let sheet = b"FILE \"Tide data.bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n";
    tree(
        dir.path(),
        &[
            ("gb/Orbit.gb", &rom::gb(1)),
            ("psx/Tide.cue", sheet),
            ("psx/Tide data.bin", &bytes(3, 2352)),
            ("psx/covers/Tide.png", &fixtures::cover()),
            ("psx/covers/Unknown Thing.png", &fixtures::alternate_cover()),
        ],
    );
    let source = read(dir.path());
    let (_vault_dir, whole) = vault();
    let expected_report = import_keeping(&whole, &source);
    let expected = contents(&whole);
    let before = Snapshot::take(dir.path());

    let mut stopped = 0;
    for at in 1.. {
        let (vault_dir, vault) = vault();
        let crash = StopAt::new(at, true);
        let root = vault.root().to_path_buf();
        let choices = keeping();
        let result =
            catch_unwind(AssertUnwindSafe(|| start(&vault, &source, &choices, &crash).unwrap()));
        if result.is_ok() {
            break;
        }
        drop(vault);
        let vault = Vault::open(&root).unwrap();
        let (_, games) = contents(&vault);
        assert!(games.iter().all(|game| expected.1.contains(game)), "crash {at}: {games:?}");
        stopped += 1;
        let report = go_on(&vault);
        assert_eq!(contents(&vault), expected, "crash {at}");
        assert_eq!(on_disk(&vault), on_disk(&whole), "crash {at}");
        assert_eq!(report, expected_report, "crash {at}");
        drop(vault_dir);
    }
    assert!(stopped > 20, "only {stopped} places to stop");
    assert!(before.diff(&Snapshot::take(dir.path())).is_empty());
}

#[test]
fn a_stopped_import_keeps_whole_games_and_cleans_up() {
    let dir = tempdir().unwrap();
    let source = library(dir.path());
    let (_vault_dir, vault) = vault();
    let result = start(&vault, &source, &Choices::default(), &StopAt::new(12, false));
    assert!(matches!(result, Err(crate::Error::Cancelled)));
    assert_eq!(last_operation(&vault).1, OperationState::Interrupted);
    let (files, _) = contents(&vault);
    assert_eq!(Vec::from_iter(files.into_keys()), on_disk(&vault));
    assert_eq!(fs::read_dir(vault.root().join("cache")).unwrap().count(), 0);
}

#[test]
fn an_import_that_stops_while_comparing_can_continue() {
    let dir = tempdir().unwrap();
    let source = library(dir.path());
    let (_vault_dir, vault) = vault();
    let choices = Choices::default();
    let id = begin(&vault, &source, &choices).unwrap();
    assert_eq!(last_operation(&vault), (id, OperationState::Running));
    assert!(begin(&vault, &source, &choices).is_err(), "one at a time");
    let result = run(&vault, &source, &choices, &Reference::none(), id, &StopAt::new(0, false));
    assert!(matches!(result, Err(crate::Error::Cancelled)));
    assert_eq!(last_operation(&vault), (id, OperationState::Interrupted));
    assert!(on_disk(&vault).is_empty());
    assert_eq!(go_on(&vault).games_added, 2);
}

#[test]
fn a_discarded_import_removes_only_unfinished_copies() {
    let dir = tempdir().unwrap();
    let source = library(dir.path());
    let (_vault_dir, vault) = vault();
    let root = vault.root().to_path_buf();
    // The crash comes after the files got their names and before the catalog knows them.
    let crash = CrashAtStage { stage: "saving", left: Mutex::new(2) };
    let run = || start(&vault, &source, &Choices::default(), &crash);
    assert!(catch_unwind(AssertUnwindSafe(run)).is_err());
    drop(vault);

    let vault = Vault::open(&root).unwrap();
    let mine = root.join("roms/gb/My own.gb");
    fs::write(&mine, "not from here").unwrap();
    let (id, _) = last_operation(&vault);
    let preview = discard_preview(&vault, id).unwrap();
    assert_eq!(preview.files, 9);
    assert!(preview.places.contains(&root.join("roms/psx/Voyage/D1")), "{:?}", preview.places);
    discard(&vault, id).unwrap();
    assert_eq!(on_disk(&vault), ["roms/gb/My own.gb"]);
    assert!(!root.join("roms/psx").exists());
    assert_eq!(last_operation(&vault).1, OperationState::Discarded);
    assert!(discard(&vault, id).is_err(), "it is over");
}

struct CrashAtStage {
    stage: &'static str,
    left: Mutex<u32>,
}

impl Progress for CrashAtStage {
    fn report(&self, stage: &str, _: u64, _: u64, _: &str) {
        if stage == self.stage {
            let mut left = self.left.lock().unwrap();
            *left -= 1;
            assert!(*left > 0, "crash");
        }
    }
}

/// Runs something once, at the first report of a stage for a file.
struct Meanwhile<F: Fn()> {
    stage: &'static str,
    file: &'static str,
    action: F,
    done: Mutex<bool>,
}

impl<F: Fn() + Sync> Progress for Meanwhile<F> {
    fn report(&self, stage: &str, _: u64, _: u64, current: &str) {
        let mut done = self.done.lock().unwrap();
        if !*done && stage == self.stage && current == self.file {
            *done = true;
            (self.action)();
        }
    }
}

fn import_while(
    vault: &Vault,
    source: &Source,
    stage: &'static str,
    file: &'static str,
    action: impl Fn() + Sync,
) -> crate::Result<Report> {
    let meanwhile = Meanwhile { stage, file, action, done: Mutex::new(false) };
    start(vault, source, &Choices::default(), &meanwhile)
}

#[test]
fn a_file_that_changes_during_the_copy_is_not_recorded() {
    let dir = tempdir().unwrap();
    let source = library(dir.path());
    let (_vault_dir, vault) = vault();
    let path = dir.path().join("ROMs/gb/Orbit.gb");
    let report = import_while(&vault, &source, "copying", "Orbit.gb", || {
        fs::write(&path, bytes(7, 40_000)).unwrap();
    })
    .unwrap();
    assert_eq!(titles(&vault), ["Voyage & Tide"]);
    let detail = "Orbit.gb: it changed after the scan".to_string();
    assert_eq!(report.failed, [ReportItem { name: "Orbit".into(), detail }]);
    assert_eq!(last_operation(&vault).1, OperationState::Partial);
    assert!(!on_disk(&vault).iter().any(|path| path.contains("Orbit")));
}

#[test]
fn a_copy_that_differs_is_never_recorded() {
    let dir = tempdir().unwrap();
    let source = library(dir.path());
    let (_vault_dir, vault) = vault();
    let cache = vault.root().join("cache");
    // Flips a byte in every copy that is about to be read back.
    let damage = || {
        for folder in fs::read_dir(&cache).unwrap() {
            for copy in fs::read_dir(folder.unwrap().path()).unwrap() {
                let path: PathBuf = copy.unwrap().path();
                let mut bytes = fs::read(&path).unwrap();
                if bytes == rom::gb(1) {
                    bytes[100] ^= 1;
                    fs::write(&path, bytes).unwrap();
                }
            }
        }
    };
    let report = import_while(&vault, &source, "checking", "Orbit.gb", damage).unwrap();
    assert_eq!(report.failed[0].detail, "Orbit.gb: the copy differs from the original");
    assert_eq!(titles(&vault), ["Voyage & Tide"]);
}

#[test]
fn a_source_that_disappears_stops_the_import_and_it_can_continue() {
    let dir = tempdir().unwrap();
    let card = dir.path().join("card");
    let away = dir.path().join("away");
    fixtures::drive(&card);
    let source = library(&card);
    let (_vault_dir, vault) = vault();
    let result = import_while(&vault, &source, "copying", "Day audio.bin", || {
        fs::rename(&card, &away).unwrap();
    });
    assert!(result.unwrap_err().to_string().contains("not connected"));
    fs::rename(&away, &card).unwrap();
    let report = go_on(&vault);
    assert_eq!(report.games_added, 2);
    assert!(report.failed.is_empty());
}

/// A pulled drive leaves no folder behind. The catalog stays open, as it does in the app.
#[test]
fn a_vault_whose_drive_is_pulled_during_an_import_keeps_whole_games_and_goes_on() {
    let dir = tempdir().unwrap();
    let source = library(dir.path());
    let (_whole_dir, whole) = vault();
    import(&whole, &source);
    let vault_dir = tempdir().unwrap();
    let root = vault_dir.path().join("vault");
    fixtures::drive(&root);
    let mut vault = Vault::create(&root).unwrap();
    vault.bin = fixtures::bin;
    let away = vault_dir.path().join("in a pocket");
    let result = import_while(&vault, &source, "copying", "Day audio.bin", || {
        fs::rename(&root, &away).unwrap();
    });
    assert!(result.is_err());
    assert!(!root.exists(), "the vault's folder was made again");
    fs::rename(&away, &root).unwrap();
    drop(vault);
    let vault = Vault::open(&root).unwrap();
    let (files, games) = contents(&vault);
    assert_eq!(Vec::from_iter(files.into_keys()), on_disk(&vault));
    assert!(games.iter().all(|game| contents(&whole).1.contains(game)), "{games:?}");
    assert_eq!(go_on(&vault).failed, []);
    assert_eq!(contents(&vault), contents(&whole));
}

#[test]
#[cfg(unix)]
fn a_name_that_the_vault_cannot_keep_fails_only_its_game() {
    let dir = tempdir().unwrap();
    write(dir.path(), "gb/Orbit\\Tide.gb", &rom::gb(1));
    write(dir.path(), "gb/Hopper.gb", &rom::gb(2));
    let (_vault_dir, vault) = vault();
    let report = import(&vault, &read(dir.path()));
    assert_eq!((report.games_added, report.failed.len()), (1, 1));
    assert_eq!(titles(&vault), ["Hopper"]);
}

#[test]
#[cfg(unix)]
fn an_import_that_cannot_begin_does_not_block_the_next_one() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let source = library(dir.path());
    let (_vault_dir, vault) = vault();
    let cache = vault.root().join("cache");
    fs::create_dir_all(&cache).unwrap();
    let allow = |mode| fs::set_permissions(&cache, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o555);
    let result = start(&vault, &source, &Choices::default(), &());
    allow(0o755);
    assert!(result.is_err());
    assert_eq!(last_operation(&vault).1, OperationState::Interrupted);
    assert_eq!(import(&vault, &source).games_added, 2);
}

/// Stands for a full disk as well: nothing more can be written.
#[test]
#[cfg(unix)]
fn a_vault_that_takes_no_more_files_stops_the_import() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let source = library(dir.path());
    let (_vault_dir, vault) = vault();
    let roms = vault.root().join("roms");
    let allow = |mode| fs::set_permissions(&roms, fs::Permissions::from_mode(mode)).unwrap();
    let result = import_while(&vault, &source, "copying", "Orbit.gb", || allow(0o555));
    allow(0o755);
    assert!(matches!(result, Err(crate::Error::Io { .. })), "{result:?}");
    assert_eq!((on_disk(&vault).len(), releases(&vault).len()), (0, 0));
    assert_eq!(go_on(&vault).games_added, 2);
}

#[test]
fn a_cover_that_is_gone_costs_only_the_cover() {
    let dir = tempdir().unwrap();
    let source = library(dir.path());
    fs::remove_file(dir.path().join("Alternates/Sea/Voyage.png")).unwrap();
    let (_vault_dir, vault) = vault();
    let report = import(&vault, &source);
    assert_eq!((report.games_added, report.failed.len()), (2, 1));
    assert_eq!(report.failed[0].name, "Voyage.png");
}

#[test]
fn files_with_equal_bytes_are_stored_once() {
    let dir = tempdir().unwrap();
    let cover = fixtures::cover();
    tree(
        dir.path(),
        &[
            ("gb/Orbit.gb", &rom::gb(1)),
            ("gb/Orbit copy.gb", &rom::gb(1)),
            ("gb/Tide.gb", &rom::gb(2)),
            ("gb/covers/Orbit.png", &cover),
            ("gb/covers/Tide.png", &cover),
        ],
    );
    let (_vault_dir, vault) = vault();
    let report = import(&vault, &read(dir.path()));
    assert_eq!((report.games_added, report.games_existing), (2, 1));
    assert_eq!((report.files_written, report.files_identical), (3, 2));
    assert_eq!(on_disk(&vault).len(), 3);
}

#[test]
fn names_that_another_computer_cannot_hold_are_changed_and_reported() {
    let dir = tempdir().unwrap();
    // No folder on Windows can hold this name.
    if cfg!(not(windows)) {
        write(dir.path(), "gb/Orbit: Tides?.gb", &rom::gb(1));
    }
    write(dir.path(), "gb/Dr. Sea.gb", &rom::gb(2));
    let source = read(dir.path());
    let (_vault_dir, vault) = vault();
    fs::create_dir_all(vault.root().join("roms/gb")).unwrap();
    fs::write(vault.root().join("roms/gb/dr. sea.GB"), "someone's file").unwrap();
    let report = import(&vault, &source);
    let names: Vec<&str> = report.renamed.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(report.renamed[0].detail, "roms/gb/Dr. Sea (2).gb");
    if cfg!(windows) {
        assert_eq!(names, ["Dr. Sea.gb"]);
    } else {
        assert_eq!(names, ["Dr. Sea.gb", "Orbit: Tides?.gb"]);
        let game = &releases(&vault)[1];
        assert_eq!(game.parts[0].name, "Orbit: Tides?.gb", "an export can use the real name");
    }
    let old = fs::read(vault.root().join("roms/gb/dr. sea.GB")).unwrap();
    assert_eq!(old, b"someone's file");
}

#[test]
fn a_game_without_one_of_its_discs_comes_in_incomplete() {
    let dir = tempdir().unwrap();
    fixtures::layout_a(dir.path());
    fs::remove_file(dir.path().join("ROMs/psx/Sea/D2/Night.bin")).unwrap();
    let (_vault_dir, vault) = vault();
    let report = import(&vault, &read_a(dir.path()));
    assert_eq!(report.games_added, 1);
    let problems = vault.catalog.problems().unwrap();
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].name, "D2/Night.bin");
}

#[test]
fn progress_never_goes_back_and_ends_at_the_total() {
    struct Log(Mutex<RefCell<Vec<(u64, u64)>>>);
    impl Progress for Log {
        fn report(&self, stage: &str, done: u64, total: u64, _: &str) {
            if matches!(stage, "copying" | "checking" | "saving") {
                self.0.lock().unwrap().borrow_mut().push((done, total));
            }
        }
    }
    let dir = tempdir().unwrap();
    let source = library(dir.path());
    let (_vault_dir, vault) = vault();
    let log = Log(Mutex::default());
    start(&vault, &source, &Choices::default(), &log).unwrap();
    let log = log.0.into_inner().unwrap().into_inner();
    assert!(log.is_sorted_by_key(|(done, _)| *done));
    let (done, total) = *log.last().unwrap();
    assert_eq!(done, total);
}

#[test]
fn layout_b_with_answers_gives_the_same_game_as_layout_a() {
    let (a, b) = (tempdir().unwrap(), tempdir().unwrap());
    let (_dir_a, vault_a) = vault();
    import(&vault_a, &layout_a(a.path()));
    fixtures::layout_b(b.path());
    let source = read_with(b.path(), Some(&b.path().join("Prints")), &[]);
    let (_dir_b, vault_b) = vault();
    let group = &planned(&source, &Choices::default(), None).groups[0];
    let choices = as_console(&group.id, "psx");
    start(&vault_b, &source, &choices, &()).unwrap();

    let (from_a, from_b) = (&releases(&vault_a)[0], &releases(&vault_b)[0]);
    let parts = |vault: &Vault, game: &Release| -> Vec<_> {
        let bytes = |part: &crate::catalog::releases::Part| {
            let file = part.file.as_ref().unwrap();
            (part.name.clone(), part.disc, fs::read(vault.resolve(&file.path).unwrap()).unwrap())
        };
        game.parts.iter().map(bytes).collect()
    };
    assert_eq!(parts(&vault_a, from_a), parts(&vault_b, from_b));
    let covers = |vault: &Vault, game: &Release| -> Vec<_> {
        let bytes = |m: &crate::catalog::releases::Media| {
            (m.kind, m.is_main, fs::read(vault.resolve(&m.file.path).unwrap()).unwrap())
        };
        game.media.iter().map(bytes).collect()
    };
    assert_eq!(covers(&vault_a, from_a), covers(&vault_b, from_b));
    assert_eq!(from_b.title(), "Voyage", "layout B has no list with a longer title");
}

#[test]
fn a_picture_keeps_the_edition_and_disc_that_its_name_says() {
    let dir = tempdir().unwrap();
    let cover = fixtures::png(8, 8, [1, 2, 3]);
    tree(
        dir.path(),
        &[
            ("snes/Orbit (Japan) (En,Ja) (Disc 2).sfc", &rom::snes(1, false)),
            ("snes/covers/Orbit (Japan) (En,Ja) (Disc 2).png", &cover),
        ],
    );
    let (_vault_dir, vault) = vault();
    import(&vault, &read(dir.path()));
    let picture = &releases(&vault)[0].media[0];
    let said = (picture.region.as_deref(), picture.language.as_deref(), picture.disc);
    assert_eq!(said, (Some("Japan"), Some("En; Ja"), Some(2)));
}

#[test]
fn two_pictures_that_fit_equally_well_become_a_question() {
    let dir = tempdir().unwrap();
    fixtures::layout_b(dir.path());
    let source = read(dir.path());
    let group = &planned(&source, &Choices::default(), None).groups[0];
    let (_vault_dir, vault) = vault();
    let report = start(&vault, &source, &as_console(&group.id, "psx"), &()).unwrap();
    assert_eq!(report.questions, 2);
    let game = &releases(&vault)[0];
    assert!(game.media.is_empty());
    let questions = vault.catalog.questions(QuestionState::Open).unwrap();
    assert!(questions.iter().all(|question| question.release == Some(game.id)));

    vault.catalog.answer(&[questions[1].id], QuestionState::Accepted).unwrap();
    let game = &releases(&vault)[0];
    assert_eq!((game.media.len(), game.media[0].kind), (1, MediaType::Cover));
}

#[test]
fn system_files_and_overrides_arrive_without_any_password() {
    let dir = tempdir().unwrap();
    let game = b"[core]\nvideo_smooth = \"true\"\n";
    tree(
        dir.path(),
        &[
            ("system/batocera.conf", b"system.language=en_US\n"),
            ("roms/snes/Orbit.sfc", &rom::snes(1, false)),
            ("bios/scph5501.bin", &bytes(3, 524_288)),
            ("system/configs/retroarch/config/Snes9x/Orbit.cfg", game),
            ("system/configs/retroarch/retroarch.cfg", b"cheevos_password = \"invented-word\"\n"),
        ],
    );
    let source = read(dir.path());
    let plan = planned(&source, &Choices::default(), None);
    assert_eq!((plan.system_files.len(), plan.settings.len()), (1, 1));
    let login = &plan.excluded[0];
    assert_eq!((login.reason.as_str(), &login.examples[0]), ("login", &"retroarch.cfg".into()));

    let (_vault_dir, vault) = vault();
    let report = import(&vault, &source);
    let kinds: Vec<_> = report.system_files.iter().map(|kept| kept.kind.as_str()).collect();
    assert_eq!(kinds, ["bios", "override"]);
    assert_eq!(report.system_files[1].owner, "retroarch/Snes9x");
    let left_out = report.notes.iter().find(|note| note.code == "login").unwrap();
    assert!(left_out.path.as_ref().unwrap().ends_with("retroarch.cfg"));
    for file in vault.catalog.files_after(0, 100).unwrap() {
        let stored = fs::read(vault.resolve(&file.path).unwrap()).unwrap();
        assert!(!stored.windows(13).any(|part| part == b"invented-word"), "{}", file.path);
    }
    let again = planned(&read(dir.path()), &Choices::default(), Some(&vault));
    assert_eq!((again.needed_bytes, again.blockers.len()), (0, 1));
}

#[test]
fn import_copies_the_saves_of_a_handheld_into_the_vault_and_leaves_the_card_as_it_was() {
    let dir = tempdir().unwrap();
    let card = dir.path().join("card");
    tree(
        &card,
        &[
            (".system/rg35xx/paks/", b""),
            ("Roms/Game Boy (GB)/Orbit.gb", &rom::gb(1)),
            ("Roms/Game Boy (GB)/Kite.gb", &rom::gb(2)),
            ("Saves/GB/Orbit.gb.sav", b"orbit battery"),
            (".userdata/shared/GB-gambatte/Orbit.gb.st0", b"orbit state"),
            (".userdata/shared/game_logs.sqlite", b""),
        ],
    );
    let before = Snapshot::take(&card);
    let (_vault_dir, vault) = vault();
    let source = read(&card);
    let report = import(&vault, &source);
    assert!(before.diff(&Snapshot::take(&card)).is_empty(), "the card changed");
    let saves = report.saves.unwrap();
    assert_eq!((saves.files, saves.in_vault), (2, 2));
    let games = vault.catalog.releases(&vault.catalog.all_releases().unwrap()).unwrap();
    let orbit = games.iter().find(|game| game.title() == "Orbit").unwrap();
    let mut copies: Vec<_> = vault
        .catalog
        .save_copies(orbit.id)
        .unwrap()
        .into_iter()
        .map(|copy| {
            (copy.name, copy.kind.as_str(), fs::read(vault.resolve(&copy.path).unwrap()).unwrap())
        })
        .collect();
    copies.sort();
    assert_eq!(
        copies,
        [
            ("Orbit.gb.sav".to_string(), "save", b"orbit battery".to_vec()),
            ("Orbit.gb.st0".to_string(), "state", b"orbit state".to_vec()),
        ]
    );

    // The same saves again add nothing. A changed one comes as a new copy beside the old one.
    write(&card, "Saves/GB/Orbit.gb.sav", b"orbit battery, later");
    let again = import(&vault, &read(&card));
    assert_eq!(again.saves.unwrap().in_vault, 2);
    assert_eq!(vault.catalog.save_copies(orbit.id).unwrap().len(), 3);
}

/// A card whose games the vault has all is still imported for its saves.
#[test]
fn an_import_brings_changed_saves_of_known_games_and_links_those_of_games_that_come_later() {
    let dir = tempdir().unwrap();
    let card = dir.path().join("card");
    tree(
        &card,
        &[
            (".system/rg35xx/paks/", b""),
            ("Roms/Game Boy (GB)/Orbit.gb", &rom::gb(1)),
            ("Roms/Game Boy (GB)/Kite.gb", &rom::gb(2)),
            ("Saves/GB/Orbit.gb.sav", b"orbit battery"),
            ("Saves/GB/Kite.gb.sav", b"kite battery"),
        ],
    );
    let (_vault_dir, vault) = vault();
    let source = read(&card);
    let copies = |title: &str| {
        let game = releases(&vault).into_iter().find(|game| game.title() == title).unwrap();
        vault.catalog.save_copies(game.id).unwrap().len()
    };
    // Only a part: Orbit. The save of Kite comes too, without a game.
    let orbit = source.games.iter().find(|game| game.name.contains("Orbit")).unwrap();
    let picked = Some([orbit.key().to_string()].into());
    start(&vault, &source, &Choices { picked, ..Choices::default() }, &()).unwrap();
    assert_eq!((titles(&vault), copies("Orbit")), (vec!["Orbit".to_string()], 1));

    let report = import(&vault, &read(&card));
    assert_eq!((report.saves.unwrap().in_vault, copies("Orbit"), copies("Kite")), (2, 1, 1));

    // Undo takes the games away, and the saves find them again with the next import.
    let seen = super::super::undo::undo_preview(&vault).unwrap().unwrap();
    super::super::undo::undo(&vault, &seen).unwrap();
    assert_eq!(titles(&vault), ["Orbit"]);
    import(&vault, &read(&card));
    assert_eq!((copies("Orbit"), copies("Kite")), (1, 1));

    write(&card, "Saves/GB/Kite.gb.sav", b"kite battery, later");
    let source = read(&card);
    assert_eq!(planned(&source, &Choices::default(), Some(&vault)).blockers, []);
    import(&vault, &source);
    assert_eq!(copies("Kite"), 2);
    // Nothing ticked is nothing to import, with saves or without.
    let none = Choices { picked: Some(Default::default()), ..Choices::default() };
    let blockers = planned(&source, &none, Some(&vault)).blockers;
    assert_eq!(blockers, [super::super::plan::Blocker::NothingNew]);
}

#[test]
fn a_saved_game_that_an_import_cant_copy_is_named_in_the_report() {
    let dir = tempdir().unwrap();
    fixtures::layout_a(dir.path());
    tree(&dir.path().join("ROMs/psx"), &[("Voyage.srm", b"battery"), ("Voyage.state1", b"state")]);
    let source = read_a(dir.path());
    let (_vault_dir, vault) = vault();
    // The vault's drive refuses the copy's folder.
    let sha256 = crate::hash::sha256_of(b"battery");
    write(vault.root(), &format!("saves/{}", &sha256[..2]), b"in the way");
    let leave = Choices { leave_states: true, ..Choices::default() };
    let report = start(&vault, &source, &leave, &()).unwrap();
    let saves = report.saves.unwrap();
    assert_eq!((saves.files, saves.in_vault, saves.states_left), (2, 0, 1));
    assert_eq!(report.failed.len(), 1);
    assert!(report.failed[0].name.ends_with("Voyage.srm"), "{:?}", report.failed);
}

/// Batocera keeps programs of the desktop, with their logins, in a folder among the saves.
#[test]
fn an_import_from_batocera_leaves_private_files_and_unsettled_folders_and_names_them() {
    let dir = tempdir().unwrap();
    let card = dir.path().join("share");
    let var = "saves/flatpak/data/.var/app";
    let list = "<gameList><game><path>./Orbit.gba</path><name>Orbit</name></game></gameList>";
    tree(
        &card,
        &[
            ("batocera.conf", b"system.language=en_US\n"),
            ("system/batocera.conf", b"system.language=en_US\n"),
            ("roms/gba/Orbit.gba", &rom::gb(1)),
            ("roms/gba/gamelist.xml", list.as_bytes()),
            ("saves/gba/Orbit.srm", b"battery"),
            (&format!("{var}/com.example.Shop/config/loginusers.vdf"), b"invented-word"),
            (&format!("{var}/org.example.browser/logins.json"), b"{}"),
            ("saves/psx/duckstation/memcards/x.mcd", b"standalone"),
            ("saves/switch/prod.keys", b"master_key_00 = 00112233\n"),
        ],
    );
    let (_vault_dir, vault) = vault();
    let source = read(&card);
    assert_eq!(source.library.product, "batocera");
    let excluded = planned(&source, &Choices::default(), Some(&vault)).excluded;
    let keys = excluded.iter().find(|one| one.reason.as_str() == "key").unwrap();
    assert_eq!(keys.examples, ["prod.keys"]);
    let saves = import(&vault, &source).saves.unwrap();
    assert_eq!((saves.files, saves.in_vault), (1, 1));
    assert_eq!(saves.left_out, ["saves/flatpak", "saves/psx/duckstation"]);
    let files = vault.catalog.files_after(0, 100).unwrap();
    let kept: Vec<_> = files.iter().filter(|file| file.path.starts_with("saves/")).collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
}

#[test]
fn an_import_from_recalbox_brings_its_saves_and_names_those_of_other_emulators() {
    let dir = tempdir().unwrap();
    let share = dir.path().join("share");
    tree(
        &share,
        &[
            ("system/recalbox.conf", b""),
            ("roms/gba/Orbit.gba", &rom::gb(1)),
            ("saves/gba/Orbit.srm", b"battery"),
            ("saves/gba/Orbit.state1", b"state"),
            ("saves/psp/PPSSPP/SYSTEM/x.srm", b"standalone"),
        ],
    );
    let (_vault_dir, vault) = vault();
    let source = read(&share);
    assert_eq!(source.library.product, "recalbox");
    let saves = import(&vault, &source).saves.unwrap();
    assert_eq!((saves.files, saves.in_vault), (2, 2));
    assert_eq!(saves.left_out, ["saves/psp/PPSSPP"]);
}

/// A folder beside the launcher that looks like one of saves may be anybody's.
#[test]
fn an_import_from_a_launcher_whose_saves_no_rule_knows_searches_nothing_and_says_so() {
    let dir = tempdir().unwrap();
    tree(
        dir.path(),
        &[
            ("attract.cfg", b"display Orbit\n"),
            ("romlists/x.txt", b""),
            ("emulators/x.cfg", b""),
            ("saves/Private.srm", b"battery"),
        ],
    );
    let source = read(dir.path());
    assert_eq!((&*source.library.product, source.saves.len()), ("attract-mode", 0));
    let saves = planned(&source, &Choices::default(), None).saves.unwrap();
    assert_eq!((saves.files, saves.left_out.len()), (0, 1));
    assert!(saves.left_out[0].ends_with("Attract-Mode"), "{:?}", saves.left_out);
    // Folders of games have no launcher.
    let plain = tempdir().unwrap();
    tree(plain.path(), &[("gba/Orbit.gba", &rom::gb(1))]);
    assert_eq!(planned(&read(plain.path()), &Choices::default(), None).saves, None);
}

#[test]
fn an_import_never_counts_a_save_as_in_the_vault_that_isnt_and_brings_back_a_lost_file() {
    let dir = tempdir().unwrap();
    let card = dir.path().join("card");
    tree(
        &card,
        &[
            (".system/rg35xx/paks/", b""),
            ("Roms/Game Boy (GB)/Orbit.gb", &rom::gb(1)),
            ("Roms/Game Boy (GB)/Kite.gb", &rom::gb(2)),
            ("Saves/GB/Orbit.gb.sav", b"orbit battery"),
            ("Saves/GB/Kite.gb.sav", b"kite battery"),
        ],
    );
    let (_vault_dir, mut vault) = vault();
    vault.bin = fixtures::bin;
    import(&vault, &read(&card));
    let copies = |title: &str| {
        let game = releases(&vault).into_iter().find(|game| game.title() == title).unwrap();
        vault.catalog.save_copies(game.id).unwrap()
    };
    let orbit = vault.resolve(&copies("Orbit")[0].path).unwrap();
    fs::remove_file(&orbit).unwrap();
    crate::manage::remove_save_copies(&vault, &[copies("Kite")[0].id]).unwrap();
    let saves = import(&vault, &read(&card)).saves.unwrap();
    assert_eq!((saves.files, saves.in_vault), (2, 1));
    assert_eq!(fs::read(&orbit).unwrap(), b"orbit battery");
    assert!(copies("Kite").is_empty());
}

#[test]
fn an_import_links_the_memory_card_of_each_disc_without_a_playlist() {
    let dir = tempdir().unwrap();
    fixtures::layout_a(dir.path());
    let psx = dir.path().join("ROMs/psx");
    tree(
        &psx,
        &[
            ("Comet (Disc 1).chd", b"comet one"),
            ("Comet (Disc 2).chd", b"comet two"),
            ("Comet (Disc 1).srm", b"card one"),
            ("Comet (Disc 2).srm", b"card two"),
        ],
    );
    let (_vault_dir, vault) = vault();
    import(&vault, &read_a(dir.path()));
    let comets = releases(&vault).into_iter().filter(|game| game.title() == "Comet");
    let copies: Vec<_> =
        comets.flat_map(|game| vault.catalog.save_copies(game.id).unwrap()).collect();
    assert_eq!(copies.iter().map(|copy| copy.newest).collect::<Vec<_>>(), [true, true]);
}
