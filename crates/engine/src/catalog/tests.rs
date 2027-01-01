use super::edits::Edit;
use super::files::{FileHash, FileKind, NewFile, Status};
use super::matches::Match;
use super::operations::{OperationKind, OperationState, Reached, StopReason, Stopped};
use super::releases::{NewMedia, NewPart, NewRelease, Role};
use super::system::{SettingsUse, SystemGroup, SystemUse};
use super::*;
use crate::drive::Volume;
use crate::testing::{details, game, listed_file, media, part, vault, voyage};
use formats::model::{Field, MediaType, SourceCollection};
use serde_json::json;
use std::path::PathBuf;

fn count(catalog: &Catalog, table: &str) -> i64 {
    catalog.db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0)).unwrap()
}

#[test]
fn a_two_disc_game_with_two_covers_comes_back_as_one_release() {
    let (_dir, vault) = vault();
    let id = voyage(&vault);
    let releases = vault.catalog.releases(&[id]).unwrap();
    assert_eq!((count(&vault.catalog, "games"), count(&vault.catalog, "releases")), (1, 1));
    assert_eq!(count(&vault.catalog, "files"), 8);

    let release = &releases[0];
    let parts: Vec<_> =
        release.parts.iter().map(|p| (p.role, p.disc, p.name.as_str(), p.is_entry)).collect();
    assert_eq!(
        parts,
        [
            (Role::Playlist, None, "Voyage.m3u", true),
            (Role::Descriptor, Some(1), "D1/Day.cue", false),
            (Role::Track, Some(1), "D1/Day data.bin", false),
            (Role::Track, Some(1), "D1/Day audio.bin", false),
            (Role::Descriptor, Some(2), "D2/Night.cue", false),
            (Role::Track, Some(2), "D2/Night.bin", false),
        ]
    );
    let covers: Vec<_> = release.media.iter().map(|m| (m.kind, m.is_main)).collect();
    assert_eq!(covers, [(MediaType::Cover, true), (MediaType::Cover, false)]);
    assert_eq!(release.title(), "Voyage & Tide");
    assert_eq!(release.entry().unwrap().name, "Voyage.m3u");
}

#[test]
fn an_unknown_field_of_the_source_comes_back_unchanged() {
    let (_dir, vault) = vault();
    let id = voyage(&vault);
    let records = vault.catalog.records(id).unwrap();
    assert_eq!(records[0].1.extra, [("x-fixture".to_string(), "keep this field".to_string())]);
    let known = vault.catalog.known_entries(records[0].0).unwrap();
    assert_eq!(known["psx/Sea/Voyage.m3u"], Some(id));
}

#[test]
fn importing_the_same_library_again_is_the_same_source() {
    let catalog = Catalog::in_memory().unwrap();
    let first = catalog.add_source("es-de", Some("3.1"), "/cards/old").unwrap();
    assert_eq!(catalog.add_source("es-de", Some("3.2"), "/cards/old").unwrap(), first);
    assert_ne!(catalog.add_source("es-de", None, "/cards/new").unwrap(), first);
    assert_eq!(catalog.sources().unwrap()[0].version.as_deref(), Some("3.2"));

    let list = SourceCollection { name: "Weekend".into(), ..Default::default() };
    catalog.keep_collection(first, &list).unwrap();
    assert_eq!(catalog.collections(first).unwrap(), [list]);
}

#[test]
fn one_system_file_for_two_emulators_is_one_file() {
    let catalog = Catalog::in_memory().unwrap();
    let file = listed_file(&catalog, FileKind::Bios, "bios/psx/boot.bin", 512);
    for emulator in ["one", "two"] {
        let use_ = SystemUse {
            system: "psx".into(),
            emulator: emulator.into(),
            group: SystemGroup::Bios,
            name: "boot.bin".into(),
        };
        catalog.add_system_use(file, &use_).unwrap();
    }
    assert_eq!(count(&catalog, "files"), 1);
    let uses = catalog.system_files().unwrap();
    assert_eq!(uses.iter().map(|(f, _)| f.id).collect::<Vec<_>>(), [file, file]);
}

#[test]
fn settings_belong_to_an_emulator_a_preset_and_a_game() {
    let catalog = Catalog::in_memory().unwrap();
    let release = catalog.add_release(&game("psx", "Flight")).unwrap();
    let file = listed_file(&catalog, FileKind::Settings, "configs/one/default/Flight.cfg", 9);
    let use_ = SettingsUse {
        emulator: "one".into(),
        preset: "default".into(),
        kind: "override".into(),
        system: Some("psx".into()),
        release: Some(release),
    };
    catalog.add_settings_use(file, &use_).unwrap();
    let found = catalog.settings_files().unwrap();
    assert_eq!((found[0].0.kind, &found[0].1), (FileKind::Settings, &use_));
}

#[test]
fn each_hash_keeps_its_scope() {
    let catalog = Catalog::in_memory().unwrap();
    let file = listed_file(&catalog, FileKind::Rom, "roms/nes/Flight.zip", 100);
    let hash = |scope: &str, algo: &str, value: &str| FileHash {
        scope: scope.into(),
        algo: algo.into(),
        value: value.into(),
        size: Some(64),
    };
    let hashes = [
        hash("headerless", "crc32", "0000beef"),
        hash("member:Flight.nes", "crc32", "0000cafe"),
        hash("member:Flight.nes", "sha1", "00c0ffee"),
    ];
    catalog.set_hashes(file, &hashes).unwrap();
    assert_eq!(catalog.hashes(&[file]).unwrap()[&file], hashes);
}

#[test]
fn many_parts_media_and_tags_do_not_multiply() {
    let catalog = Catalog::in_memory().unwrap();
    let rom = |i| {
        let name = format!("{i}.bin");
        let file = listed_file(&catalog, FileKind::Rom, &format!("roms/psx/{name}"), 1);
        part(&name, file, Role::Track)
    };
    let picture = |i| {
        let path = format!("media/psx/covers/{i}.png");
        media(listed_file(&catalog, FileKind::Media, &path, 1), MediaType::Cover)
    };
    let new = NewRelease {
        parts: (0..3).map(rom).collect(),
        media: (0..6).map(picture).collect(),
        ..game("psx", "Flight")
    };
    let id = catalog.add_release(&new).unwrap();
    catalog.tag(&[id], "one", true).unwrap();
    catalog.tag(&[id], "two", true).unwrap();
    let release = &catalog.releases(&[id]).unwrap()[0];
    assert_eq!((release.parts.len(), release.media.len(), release.tags.len()), (3, 6, 2));
}

#[test]
fn releases_come_back_in_the_order_asked_for() {
    let catalog = Catalog::in_memory().unwrap();
    let ids: Vec<i64> =
        ["A", "B", "C"].map(|t| catalog.add_release(&game("nes", t)).unwrap()).to_vec();
    let found = catalog.releases(&[ids[2], 999, ids[0]]).unwrap();
    assert_eq!(found.iter().map(|r| r.title()).collect::<Vec<_>>(), ["C", "A"]);
}

#[test]
fn a_part_that_was_missing_gets_its_file_and_keeps_its_place() {
    let catalog = Catalog::in_memory().unwrap();
    let one = listed_file(&catalog, FileKind::Rom, "roms/psx/Flight/1.bin", 10);
    let missing = NewPart { file: None, disc: Some(2), ..part("2.bin", 0, Role::Disc) };
    let three = NewPart { name: "3.bin".into(), ..part("3.bin", one, Role::Disc) };
    let new = NewRelease {
        parts: vec![part("1.bin", one, Role::Disc), missing, three],
        ..game("psx", "Flight")
    };
    let id = catalog.add_release(&new).unwrap();
    let problems = catalog.problems().unwrap();
    assert_eq!((problems.len(), problems[0].name.as_str()), (1, "2.bin"));
    assert_eq!(problems[0].releases[0].release, id);

    let two = listed_file(&catalog, FileKind::Rom, "roms/psx/Flight/2.bin", 10);
    catalog.set_part_file(id, "2.bin", two).unwrap();
    let release = &catalog.releases(&[id]).unwrap()[0];
    let order: Vec<_> = release.parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(order, ["1.bin", "2.bin", "3.bin"]);
    assert_eq!(release.parts[1].disc, Some(2));
    assert_eq!(catalog.problems().unwrap(), []);
}

#[test]
fn paths_outside_the_vault_are_refused() {
    let catalog = Catalog::in_memory().unwrap();
    for path in ["/etc/x", "../x", "roms/../../x", "C:/x", "roms\\x", "roms//x", ""] {
        let file =
            NewFile { path: path.into(), kind: FileKind::Rom, size: 1, mtime: 0, sha256: None };
        assert!(matches!(catalog.add_file(&file), Err(Error::Invalid(_))), "{path}");
    }
}

#[test]
fn two_files_cannot_differ_only_in_case() {
    let catalog = Catalog::in_memory().unwrap();
    listed_file(&catalog, FileKind::Rom, "roms/nes/Flight.nes", 1);
    assert!(catalog.file_at("roms/nes/FLIGHT.nes").unwrap().is_some());
    assert!(catalog.file_at("roms/nes/Flight 2.nes").unwrap().is_none());
}

#[test]
fn a_failed_batch_leaves_nothing_behind() {
    let catalog = Catalog::in_memory().unwrap();
    let result: Result<()> = catalog.batch(|| {
        catalog.add_release(&game("nes", "Flight"))?;
        Err(Error::Cancelled)
    });
    assert!(matches!(result, Err(Error::Cancelled)));
    assert_eq!((count(&catalog, "releases"), count(&catalog, "listing")), (0, 0));
    // The next write is a transaction of its own again.
    catalog.add_release(&game("nes", "Flight")).unwrap();
    assert_eq!(count(&catalog, "listing"), 1);
}

#[test]
fn an_older_catalog_migrates_without_losing_a_row() {
    let catalog = Catalog::in_memory().unwrap();
    let id = catalog.add_release(&game("nes", "Flight")).unwrap();
    catalog.edit(&[id], Field::Title, &Edit::Set("My Flight".into())).unwrap();
    let steps = [MIGRATIONS, &["ALTER TABLE games ADD COLUMN note TEXT;"]].concat();
    catalog.migrate_with(&steps).unwrap();
    assert_eq!(catalog.version().unwrap(), steps.len() as i64);
    assert_eq!(count(&catalog, "games WHERE note IS NULL"), 1);
    assert_eq!(catalog.releases(&[id]).unwrap()[0].title(), "My Flight");
}

#[test]
fn a_source_from_before_the_lists_were_noted_gets_them_with_its_next_import() {
    let catalog = Catalog::prepare(Connection::open_in_memory().unwrap()).unwrap();
    catalog.migrate_with(&MIGRATIONS[..1]).unwrap();
    let source = catalog.add_source("es-de", None, "/games").unwrap();
    catalog.migrate().unwrap();
    let lists = || catalog.source_places(&Volume::default()).unwrap().remove(0).lists;
    assert_eq!(lists(), Vec::<PathBuf>::new());
    let read = ["/lists/gba/gamelist.xml", "/lists/psx/gamelist.xml"].map(PathBuf::from);
    catalog.keep_lists(source, &read).unwrap();
    // A later import may read fewer. The others were a source as well.
    catalog.keep_lists(source, &read[..1]).unwrap();
    assert_eq!(lists(), read);
}

#[test]
fn a_catalog_from_before_not_the_same_was_kept_remembers_it_after_migrating() {
    let catalog = Catalog::prepare(Connection::open_in_memory().unwrap()).unwrap();
    catalog.migrate_with(&MIGRATIONS[..2]).unwrap();
    let id = catalog.add_release(&game("snes", "Comet")).unwrap();
    catalog.migrate().unwrap();
    let other = ["md5:00ff".to_string(), "sha1:11ee".to_string()];
    assert!(!catalog.is_not_same(id, &other).unwrap());
    catalog.set_not_same(id, &other).unwrap();
    assert!(catalog.is_not_same(id, &other[1..]).unwrap());
    // Removing the game takes its answers along.
    catalog.execute("DELETE FROM releases WHERE id = ?1", [id]).unwrap();
    assert_eq!(count(&catalog, "not_same"), 0);
}

#[test]
fn a_source_from_before_choices_were_remembered_remembers_them_after_migrating() {
    let catalog = Catalog::prepare(Connection::open_in_memory().unwrap()).unwrap();
    catalog.migrate_with(&MIGRATIONS[..3]).unwrap();
    let source = catalog.add_source("es-de", None, "/games").unwrap();
    catalog.migrate().unwrap();
    assert_eq!(catalog.remembered_choices(source).unwrap(), sources::Remembered::default());

    let remembered = sources::Remembered {
        keep_unmatched: true,
        folders: [("Family picks".to_string(), Some("snes".to_string()))].into(),
        left_out: ["gb/Pebble.gb".to_string()].into(),
        artwork: [("MAME/Artwork1".to_string(), formats::model::MediaType::Cover)].into(),
    };
    catalog.remember_choices(source, &remembered).unwrap();
    // Importing the source again keeps them until the import replaces them.
    assert_eq!(catalog.add_source("es-de", None, "/games").unwrap(), source);
    assert_eq!(catalog.remembered_choices(source).unwrap(), remembered);
}

/// Version 1.0 had the first two steps of the catalog.
#[test]
fn a_vault_from_1_0_keeps_every_game_edit_and_link() {
    // Filled by today's code, then copied into the tables of 1.0.
    let dir = tempfile::tempdir().unwrap();
    let filled = dir.path().join("filled.sqlite");
    let catalog = Catalog::prepare(Connection::open(&filled).unwrap()).unwrap();
    catalog.migrate().unwrap();
    let file = |kind, path: &str| listed_file(&catalog, kind, path, 1);
    let source = catalog.add_source("es-de", None, "/games").unwrap();
    let mut comet = game("snes", "Comet");
    comet.details = details(Some(source), &[(Field::Title, "Comet"), (Field::Genre, "Racing")]);
    comet.parts = vec![
        part("Comet (Disc 1).chd", file(FileKind::Rom, "games/snes/a.chd"), Role::Disc),
        part("Comet (Disc 2).chd", file(FileKind::Rom, "games/snes/b.chd"), Role::Disc),
    ];
    let cover = media(file(FileKind::Media, "media/a.png"), MediaType::Cover);
    comet.media = vec![NewMedia { source: Some(source), ..cover }];
    let comet = catalog.add_release(&comet).unwrap();
    let orbit = catalog.add_release(&game("gba", "Orbit")).unwrap();
    catalog.edit(&[comet], Field::Title, &Edit::Set("Comet, mine".into())).unwrap();
    catalog.edit(&[orbit], Field::Favorite, &Edit::Set("true".into())).unwrap();
    catalog.tag(&[comet, orbit], "Weekend", true).unwrap();
    let bios = file(FileKind::Bios, "bios/psx/start.bin");
    let use_ = SystemUse {
        system: "psx".into(),
        emulator: String::new(),
        group: SystemGroup::Bios,
        name: "start.bin".into(),
    };
    catalog.add_system_use(bios, &use_).unwrap();
    catalog.execute("INSERT INTO games DEFAULT VALUES", []).unwrap();
    catalog.start_operation(OperationKind::Import, "/cards/one", "es-de", &"plan").unwrap();
    drop(catalog);

    let catalog = Catalog::prepare(Connection::open_in_memory().unwrap()).unwrap();
    catalog.migrate_with(&MIGRATIONS[..2]).unwrap();
    let names = |sql: &str| -> Vec<String> { catalog.rows(sql, [], |r| r.get(0)).unwrap() };
    let tables = names(
        "SELECT name FROM sqlite_schema WHERE type = 'table' AND sql NOT LIKE '%VIRTUAL%'
         AND name NOT LIKE 'search%' AND name NOT LIKE 'sqlite%' ORDER BY name",
    );
    catalog.execute("PRAGMA foreign_keys = OFF", []).unwrap();
    catalog.execute("ATTACH ?1 AS filled", [filled.to_str()]).unwrap();
    // Each table with the columns that 1.0 has, as JSON.
    let mut selects = Vec::new();
    for table in &tables {
        let columns = names(&format!("SELECT name FROM pragma_table_info('{table}', 'main')"));
        let columns = columns.join(", ");
        let copy =
            format!("INSERT INTO main.{table} ({columns}) SELECT {columns} FROM filled.{table}");
        catalog.execute(&copy, []).unwrap();
        selects
            .push(format!("SELECT json_array('{table}', {columns}) FROM main.{table} ORDER BY 1"));
    }
    catalog.execute("DETACH filled", []).unwrap();
    let all = || selects.iter().flat_map(|sql| names(sql)).collect::<Vec<_>>();
    let before = all();
    let has = |table: &str| before.iter().any(|row| row.starts_with(&format!("[\"{table}\"")));
    for table in ["releases", "release_fields", "release_files", "media", "release_tags"] {
        assert!(has(table), "{table} is empty");
    }
    catalog.migrate().unwrap();
    assert_eq!(all(), before);
    let games = catalog.releases(&[comet, orbit]).unwrap();
    assert_eq!((games[0].title(), games[0].media.len()), ("Comet, mine", 1));
}

#[test]
fn a_failed_migration_step_keeps_the_old_schema() {
    let catalog = Catalog::in_memory().unwrap();
    let steps = [MIGRATIONS, &["CREATE TABLE extra (x); SELECT broken;"]].concat();
    assert!(catalog.migrate_with(&steps).is_err());
    assert_eq!(catalog.version().unwrap(), MIGRATIONS.len() as i64);
    assert_eq!(count(&catalog, "sqlite_schema WHERE name = 'extra'"), 0);
}

#[test]
fn a_recognised_game_keeps_its_database_entry() {
    let catalog = Catalog::in_memory().unwrap();
    let id = catalog.add_release(&game("nes", "Flight")).unwrap();
    let found = Match {
        database: "invented".into(),
        list: "NES".into(),
        version: "2026-12-30".into(),
        entry: "Flight (Europe)".into(),
        algo: "sha1".into(),
        verified: true,
    };
    catalog.set_match(id, &found).unwrap();
    assert_eq!(catalog.matches(&[id]).unwrap()[&id], found);
}

#[test]
fn an_operation_can_be_opened_again_with_its_plan_and_report() {
    let catalog = Catalog::in_memory().unwrap();
    let plan = json!({ "games": [1, 2] });
    let id = catalog.start_operation(OperationKind::Export, "/cards/new", "es-de", &plan).unwrap();
    catalog.interrupt_operations().unwrap();
    assert_eq!(catalog.operations().unwrap()[0].state, OperationState::Interrupted);
    assert_eq!(catalog.operation(id).unwrap().2, None);

    catalog.set_operation(id, OperationState::Done, &json!({ "written": 2 })).unwrap();
    let (operation, kept, report) = catalog.operation(id).unwrap();
    assert_eq!((operation.state, kept), (OperationState::Done, plan));
    assert_eq!(report, Some(json!({ "written": 2 })));
    assert!(operation.ended_at.is_some());
}

#[test]
fn the_newest_export_says_where_exports_go() {
    let catalog = Catalog::in_memory().unwrap();
    assert_eq!(catalog.last_export_target().unwrap(), None);
    for target in ["minui", "es-de-linux"] {
        let plan = json!({ "request": { "target": target } });
        catalog.start_operation(OperationKind::Export, "/card", "es-de", &plan).unwrap();
    }
    catalog.start_operation(OperationKind::Import, "/old", "es-de", &()).unwrap();
    assert_eq!(catalog.last_export_target().unwrap().as_deref(), Some("es-de-linux"));
}

#[test]
fn how_far_a_copy_came_is_kept_with_it() {
    let catalog = Catalog::in_memory().unwrap();
    let id = catalog.start_operation(OperationKind::Import, "/cards/old", "es-de", &()).unwrap();
    assert_eq!(catalog.reached(id).unwrap(), None);
    let stopped = Stopped { reason: StopReason::DriveGone, detail: "/cards/old".into() };
    let reached = Reached {
        games: 3,
        done: 10,
        total: 40,
        last_file: Some("a.sfc".into()),
        stopped: Some(stopped),
        systems: vec!["snes".into(), "gb".into()],
    };
    catalog.set_reached(id, &reached).unwrap();
    assert_eq!(catalog.reached(id).unwrap(), Some(reached));
}

#[test]
fn a_chosen_arcade_list_is_remembered_until_it_is_taken_away() {
    let catalog = Catalog::in_memory().unwrap();
    assert_eq!(catalog.arcade_list().unwrap(), None);
    catalog.set_arcade_list(Some("/lists/invented.dat".as_ref())).unwrap();
    assert_eq!(catalog.arcade_list().unwrap(), Some("/lists/invented.dat".into()));
    catalog.set_arcade_list(None).unwrap();
    assert_eq!(catalog.arcade_list().unwrap(), None);
}

#[test]
fn thousands_of_games_are_stored_in_one_batch() {
    let catalog = Catalog::in_memory().unwrap();
    let source = catalog.add_source("folders", None, "/cards/old").unwrap();
    let before = std::time::Instant::now();
    let ids = catalog
        .batch(|| {
            (0..2000)
                .map(|i| {
                    let name = format!("Game {i}.nes");
                    let file = listed_file(&catalog, FileKind::Rom, &format!("roms/nes/{name}"), 1);
                    let values = [(Field::Title, name.as_str()), (Field::Genre, "Puzzle")];
                    catalog.add_release(&NewRelease {
                        details: details(Some(source), &values),
                        parts: vec![part(&name, file, Role::Entry)],
                        ..game("nes", "")
                    })
                })
                .collect::<Result<Vec<i64>>>()
        })
        .unwrap();
    eprintln!("2000 games in {:?}", before.elapsed());
    assert_eq!(catalog.releases(&ids).unwrap().len(), 2000);
    assert_eq!(count(&catalog, "listing"), 2000);
    assert_eq!(catalog.files(&[1]).unwrap()[0].status, Status::Available);
}

#[test]
fn a_finished_change_is_on_the_drive() {
    let catalog = Catalog::in_memory().unwrap();
    let setting = |name: &str| {
        catalog.db.query_row(&format!("PRAGMA {name}"), [], |r| r.get::<_, i64>(0)).unwrap()
    };
    assert_eq!((setting("synchronous"), setting("fullfsync")), (2, 1));
}

/// Tests of what `cargo test -p engine import_enrich` runs for the import of media and details.
mod import_enrich {
    use super::*;
    use crate::catalog::edits::FieldValue;
    use crate::catalog::undo::ImportChanges;

    #[test]
    fn a_vault_from_before_import_undo_keeps_its_games_and_can_undo_its_next_import() {
        let catalog = Catalog::prepare(Connection::open_in_memory().unwrap()).unwrap();
        catalog.migrate_with(&MIGRATIONS[..4]).unwrap();
        let id = catalog.add_release(&game("snes", "Comet")).unwrap();
        catalog.migrate().unwrap();
        assert_eq!(catalog.version().unwrap(), MIGRATIONS.len() as i64);
        assert_eq!(catalog.releases(&[id]).unwrap()[0].title(), "Comet");

        let operation =
            catalog.start_operation(OperationKind::Import, "/cards/one", "es-de", &"plan").unwrap();
        let mut changes = ImportChanges::default();
        let value = FieldValue { imported: Some("Comet!".into()), ..FieldValue::default() };
        catalog.take_field(id, Field::Title, value, &mut changes).unwrap();
        catalog.keep_import_changes(operation, &changes).unwrap();
        assert_eq!(catalog.import_changes(operation).unwrap(), Some(changes));
        catalog.undo_import_changes(operation).unwrap();
        assert_eq!(catalog.releases(&[id]).unwrap()[0].title(), "Comet");
        assert_eq!(count(&catalog, "import_changes"), 0);
    }

    #[test]
    fn a_main_picture_that_the_person_added_before_counts_as_chosen_after_migrating() {
        let catalog = Catalog::prepare(Connection::open_in_memory().unwrap()).unwrap();
        catalog.migrate_with(&MIGRATIONS[..5]).unwrap();
        let comet = catalog.add_release(&game("snes", "Comet")).unwrap();
        let file = |path: &str| listed_file(&catalog, FileKind::Media, path, 1);
        let source = catalog.add_source("es-de", None, "/games").unwrap();
        // As that version linked it: `add_media` needs the tables of today.
        let link = |release: i64, file: i64, is_main: bool, source: Option<i64>| -> i64 {
            catalog
                .rows(
                    "INSERT INTO media (release_id, file_id, kind, is_main, source_id)
                     VALUES (?1, ?2, 'cover', ?3, ?4) RETURNING id",
                    (release, file, is_main, source),
                    |r| r.get(0),
                )
                .unwrap()[0]
        };
        let mine = link(comet, file("media/a.png"), true, None);
        let theirs = link(comet, file("media/b.png"), false, Some(source));
        let orbit = catalog.add_release(&game("snes", "Orbit")).unwrap();
        let imported = link(orbit, file("media/c.png"), true, Some(source));
        catalog.migrate().unwrap();

        let chosen = |id: i64| {
            let games = catalog.releases(&[comet, orbit]).unwrap();
            games.iter().flat_map(|game| &game.media).find(|m| m.id == id).unwrap().chosen
        };
        assert_eq!((chosen(mine), chosen(theirs), chosen(imported)), (true, false, false));
    }
}

#[test]
fn filling_counts_the_games_it_changed_keeps_only_this_run_s_values_and_unfills_only_guesses() {
    use super::database_details::Found;
    let (_dir, vault) = vault();
    let catalog = &vault.catalog;
    let id = voyage(&vault);
    let found = |field, values: &[&str]| Found {
        release: id,
        field,
        values: values.iter().map(|v| ("lists.dat".into(), v.to_string())).collect(),
    };
    catalog.fill_from_databases(&[found(Field::Developer, &["A", "B", "C"])], &[]).unwrap();
    catalog.execute("DELETE FROM release_fields WHERE field = 'developer'", []).unwrap();
    let filled = catalog
        .fill_from_databases(
            &[found(Field::Developer, &["D"]), found(Field::Publisher, &["E"])],
            &[],
        )
        .unwrap();
    assert_eq!(filled, (1, 2, 0), "one game, two fields");
    let values = catalog.database_values(id).unwrap();
    assert_eq!(values[&Field::Developer], [("lists.dat".into(), "D".into())]);

    // A value that is no longer the run's own is left by its undo.
    catalog
        .execute("UPDATE release_fields SET edited = 'Mine' WHERE field = 'developer'", [])
        .unwrap();
    catalog.unfill(&[(Field::Developer, vec![id]), (Field::Publisher, vec![id])]).unwrap();
    assert_eq!(catalog.field(id, Field::Developer).unwrap().imported.as_deref(), Some("D"));
    assert_eq!(catalog.field(id, Field::Publisher).unwrap().imported, None);
}
