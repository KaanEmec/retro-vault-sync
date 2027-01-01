use super::*;
use crate::attention::{Answer, answer_questions, attention, undo_answers};
use crate::database::{
    FilledDetails, add_database_file, ask_each, database_changes, databases, databases_waiting,
    download_game_database, fill_details, move_old_files, read_database_file, remove_database,
    remove_game_database, set_database_order, stop_waiting_for, undo_fill, use_game_database_file,
};
use crate::details::game_details;
use crate::error::Result;
use crate::import::cancel_task;
use crate::library::{library_summary, list_games, set_favorite};
use engine::Error;
use engine::progress::Progress;
use engine::reference::database_files;
use fixtures::Snapshot;
use formats::model::Field;
use formats::model::Provided;
use std::collections::BTreeMap;
use std::fs;
use std::sync::mpsc::channel;

#[test]
fn a_download_goes_on_while_the_first_import_makes_its_vault() {
    let desk = Desk::new();
    library(&desk.path("source"));
    let app = desk.app.clone();
    let (sender, started) = channel();
    let download = std::thread::spawn(move || {
        app.run_task("database", |progress| -> Result<()> {
            sender.send(()).unwrap();
            while !progress.cancelled() {
                sleep(Duration::from_millis(2));
            }
            Err(Error::Cancelled.into())
        })
    });
    started.recv().unwrap();
    is_done(&desk.import("source", Some("vault")));
    cancel_task(&desk.app, "scan".into()).unwrap();
    assert!(desk.app.download.is_running() && !download.is_finished());
    cancel_task(&desk.app, "database".into()).unwrap();
    assert_eq!(download.join().unwrap().unwrap_err().kind, "cancelled");
}

#[test]
fn games_are_recognised_on_also_when_the_database_stays_as_it_is() {
    let desk = Desk::with_games();
    let looked = || desk.events("library-changed").len();
    fs::write(desk.path("notes.txt"), "no database").unwrap();
    let before = looked();
    use_game_database_file(&desk.app, desk.path("notes.txt")).unwrap_err();
    desk.wait(|| looked() > before);
    let before = looked();
    remove_game_database(&desk.app).unwrap();
    desk.wait(|| looked() > before);
    assert_eq!(download_game_database(&desk.app).unwrap_err().kind, "refused");
}

#[test]
fn fill_details_waits_for_games_that_are_still_being_looked_up() {
    let desk = Desk::with_games();
    desk.wait(|| !desk.app.hashing.is_running());
    let (started, done) = (channel(), Arc::new(std::sync::atomic::AtomicBool::new(false)));
    let app = desk.app.clone();
    let finished = done.clone();
    let lookup = std::thread::spawn(move || {
        app.hashing
            .run("recognise", |_| {
                started.0.send(()).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(300));
                finished.store(true, std::sync::atomic::Ordering::SeqCst);
            })
            .unwrap();
    });
    started.1.recv().unwrap();
    fill_details(&desk.app).unwrap();
    assert!(done.load(std::sync::atomic::Ordering::SeqCst), "it waited for the lookup");
    lookup.join().unwrap();
}

#[test]
fn a_database_is_removed_while_games_are_being_looked_up_in_it() {
    let desk = Desk::with_games();
    fs::write(desk.path("gba.dat"), kite_list("")).unwrap();
    read_database_file(&desk.app, desk.path("gba.dat")).unwrap();
    add_database_file(&desk.app, BTreeMap::new(), None).unwrap();
    desk.wait(|| !desk.app.hashing.is_running());
    let (sender, started) = channel();
    let app = desk.app.clone();
    let lookup = std::thread::spawn(move || {
        let work = |stop: &std::sync::atomic::AtomicBool| {
            let open = crate::import::lists(&app);
            sender.send(()).unwrap();
            let is_stopped = || stop.load(std::sync::atomic::Ordering::Relaxed);
            // At most two seconds, so that the test ends when nobody stops it.
            (0..1000).take_while(|_| !is_stopped()).for_each(|_| sleep(Duration::from_millis(2)));
            drop(open);
            is_stopped()
        };
        app.hashing.run("recognise", work).unwrap()
    });
    started.recv().unwrap();
    let looked = desk.events("library-changed").len();
    remove_database(&desk.app, "0001".into()).unwrap();
    assert!(lookup.join().unwrap(), "the lookup was stopped first");
    assert!(databases(&desk.app).unwrap().is_empty());
    desk.wait(|| desk.events("library-changed").len() > looked + 1);
}

#[test]
fn a_database_stays_whole_while_a_copy_or_a_task_reads_it() {
    let desk = Desk::with_games();
    fs::write(desk.path("gba.dat"), kite_list("")).unwrap();
    read_database_file(&desk.app, desk.path("gba.dat")).unwrap();
    add_database_file(&desk.app, BTreeMap::new(), None).unwrap();
    desk.wait(|| !desk.app.hashing.is_running());
    let folder = crate::database::added(&desk.app).unwrap();
    let before = Snapshot::take(&folder);
    let is_refused = |id: &str| {
        let error = remove_database(&desk.app, id.into()).unwrap_err();
        assert_eq!(error.kind, "refused", "{}", error.message);
        assert!(!desk.app.hashing.is_running(), "no lookup begins either");
    };

    let filling = desk.app.run_task("details", |_| {
        let open = crate::import::lists(&desk.app);
        is_refused("0001");
        is_refused("project");
        drop(open);
        Ok(())
    });
    filling.unwrap();

    let id = operations(&desk.app).unwrap()[0].id;
    let (go, wait) = channel();
    let copies = move |_: &engine::vault::Vault, _: i64, _: &crate::operations::Copy| {
        wait.recv().unwrap();
        Ok(())
    };
    crate::operations::go_on(&desk.app, id, copies).unwrap();
    is_refused("0001");
    is_refused("project");
    go.send(()).unwrap();
    desk.finished(id);

    assert!(before.diff(&Snapshot::take(&folder)).is_empty(), "nothing was noted as removed");
    remove_database(&desk.app, "0001".into()).unwrap();
    assert!(databases(&desk.app).unwrap().is_empty());
}

/// A libretro-shaped list that knows Kite by its content, with a genre and `more`.
pub(super) fn kite_list(more: &str) -> String {
    let content = fixtures::rom::gba(2);
    format!(
        "clrmamepro (\n\tname \"Nintendo - Game Boy Advance\"\n)\n\ngame (\n\
         \tcomment \"Kite (Europe)\"\n\tgenre \"Puzzle\"\n{more}\
         \trom ( name \"Kite (Europe).gba\" size {} crc {:08x} )\n)\n",
        content.len(),
        crc32fast::hash(&content)
    )
}

#[test]
fn empty_details_are_filled_from_a_database_named_in_the_details_and_undone_as_one() {
    let desk = Desk::with_games();
    fs::write(desk.path("gba.dat"), kite_list("\tusers 2\n")).unwrap();
    read_database_file(&desk.app, desk.path("gba.dat")).unwrap();
    add_database_file(&desk.app, BTreeMap::new(), None).unwrap();
    // Some other change can come first: the lookup itself is waited for.
    desk.wait(|| !desk.app.hashing.is_running());

    let filled = fill_details(&desk.app).unwrap();
    let change = filled.change.expect("the run can be undone");
    assert_eq!(filled, FilledDetails { games: 1, details: 2, titles: 0, change: Some(change) });
    super::shapes::check("FilledDetails", &filled);
    let query = GameQuery { text: "Kite".into(), ..every_game() };
    let kite = list_games(&desk.app, query, 0, 1).unwrap().rows[0].id;
    let details = game_details(&desk.app, kite).unwrap();
    let genre = details.fields.iter().find(|value| value.field == Field::Genre).unwrap();
    assert_eq!(genre.value.as_deref(), Some("Puzzle"));
    assert_eq!(genre.provided, Some(Provided { by: "gba.dat".into(), ..Default::default() }));
    // The database is named once, under the value, and isn't a library the value came from.
    assert_eq!(genre.source, None);
    super::shapes::check("FieldValue", genre);
    super::shapes::check("Provided", genre.provided.as_ref().unwrap());
    let players = details.fields.iter().find(|value| value.field == Field::Players).unwrap();
    assert_eq!(players.value.as_deref(), Some("1-2"));

    let last = library_summary(&desk.app).unwrap().last_change.unwrap();
    assert_eq!((last.action, last.games), ("details", 1));
    // A second run fills nothing and can't be undone; the first one still can.
    let again = fill_details(&desk.app).unwrap();
    assert_eq!(again, FilledDetails { games: 0, details: 0, titles: 0, change: None });
    undo_fill(&desk.app, change).unwrap();
    let details = game_details(&desk.app, kite).unwrap();
    let genre = details.fields.iter().find(|value| value.field == Field::Genre).unwrap();
    assert_eq!((genre.value.as_deref(), genre.provided.as_ref()), (None, None));
}

#[test]
fn undo_of_a_filling_takes_back_nothing_newer() {
    let desk = Desk::with_games();
    fs::write(desk.path("gba.dat"), kite_list("")).unwrap();
    read_database_file(&desk.app, desk.path("gba.dat")).unwrap();
    let looked = || desk.events("library-changed").len();
    let before = looked();
    add_database_file(&desk.app, BTreeMap::new(), None).unwrap();
    desk.wait(|| looked() > before);
    let change = fill_details(&desk.app).unwrap().change.unwrap();
    let query = GameQuery { text: "Kite".into(), ..every_game() };
    let kite = list_games(&desk.app, query, 0, 1).unwrap().rows[0].id;
    set_favorite(&desk.app, vec![kite], true).unwrap();

    assert_eq!(undo_fill(&desk.app, change).unwrap_err().kind, "refused");
    let last = library_summary(&desk.app).unwrap().last_change.unwrap();
    assert_eq!(last.action, "favorite", "the newer change can still be undone");
    let details = game_details(&desk.app, kite).unwrap();
    let genre = details.fields.iter().find(|value| value.field == Field::Genre).unwrap();
    assert_eq!(genre.value.as_deref(), Some("Puzzle"));
}

/// A list that knows Kite under `name`, by its content or, with `same` false, by its name only.
fn gba_list(version: &str, name: &str, same: bool) -> String {
    let content = if same { fixtures::rom::gba(2) } else { b"another dump".to_vec() };
    format!(
        "<datafile><header><name>Nintendo - Game Boy Advance</name><version>{version}</version>\
         </header><game name=\"{name}\"><rom name=\"a.gba\" size=\"{}\" crc=\"{:08x}\"/></game>\
         </datafile>",
        content.len(),
        crc32fast::hash(&content)
    )
}

fn add_list(desk: &Desk, file: &str, text: &str, replaces: Option<&str>) {
    fs::write(desk.path(file), text).unwrap();
    read_database_file(&desk.app, desk.path(file)).unwrap();
    add_database_file(&desk.app, BTreeMap::new(), replaces.map(String::from)).unwrap();
}

fn kite(desk: &Desk) -> (i64, String) {
    let query = GameQuery { text: "Kite".into(), ..every_game() };
    let row = list_games(&desk.app, query, 0, 1).unwrap().rows.remove(0);
    (row.id, row.title)
}

#[test]
fn an_update_asks_before_it_changes_a_match_and_never_in_needs_attention() {
    let desk = Desk::with_games();
    let app = &desk.app;
    add_list(&desk, "gba.dat", &gba_list("v1", "Kite (Europe)", false), None);
    let (id, title) = kite(&desk);
    assert_eq!(title, "Kite");
    assert!(database_changes(app).unwrap().is_empty());

    add_list(&desk, "gba v2.dat", &gba_list("v2", "Kite Deluxe (Europe)", true), Some("0001"));
    let changes = database_changes(app).unwrap();
    super::shapes::check("DatabaseChange", &changes[0]);
    let change = &changes[0];
    assert_eq!((change.game.id, change.now.as_deref()), (id, Some("Kite (Europe)")));
    assert_eq!(
        (change.after.as_str(), change.title.as_deref()),
        ("Kite Deluxe (Europe)", Some("Kite Deluxe"))
    );
    assert_eq!(
        (change.file.as_str(), change.edited, change.chosen),
        ("Kite (Europe).gba", false, false)
    );
    assert_eq!(kite(&desk).1, "Kite", "nothing changed before a yes");
    assert!(attention(app, true).unwrap().questions.is_empty());

    answer_questions(app, vec![change.question_id], Answer::Accept, None).unwrap();
    assert_eq!(kite(&desk).1, "Kite Deluxe");
    assert!(database_changes(app).unwrap().is_empty());
    undo_answers(app).unwrap();
    assert_eq!(kite(&desk).1, "Kite");
}

#[test]
fn a_match_the_person_chose_is_asked_about_in_settings_too_and_marked() {
    let desk = Desk::with_games();
    let app = &desk.app;
    add_list(&desk, "gba.dat", &gba_list("v1", "Kite (Europe)", false), None);
    let (id, _) = kite(&desk);
    let vault = app.vault().unwrap();
    let mut chosen = vault.catalog.matches(&[id]).unwrap().remove(&id).unwrap();
    chosen.algo = engine::catalog::matches::ANSWER.into();
    vault.catalog.set_match(id, &chosen).unwrap();
    drop(vault);

    add_list(&desk, "gba v2.dat", &gba_list("v2", "Kite Deluxe (Europe)", true), Some("0001"));
    let changes = database_changes(app).unwrap();
    assert_eq!((changes.len(), changes[0].chosen), (1, true));
    assert!(attention(app, true).unwrap().questions.is_empty(), "never in Needs attention");
    assert_eq!(kite(&desk).1, "Kite");
}

#[test]
fn settings_list_the_databases_in_their_order_which_moves_and_loses_one_that_is_removed() {
    let desk = Desk::with_games();
    let app = &desk.app;
    add_list(&desk, "gba.dat", &gba_list("v1", "Kite (Europe)", false), None);
    add_list(&desk, "md.dat", &gba_list("v7", "Orbit (USA)", false), None);
    let listed = || databases(app).unwrap();
    let ids = || listed().into_iter().map(|database| database.id).collect::<Vec<_>>();
    assert_eq!(ids(), ["0001", "0002"]);
    let first = &listed()[0];
    super::shapes::check("Database", first);
    assert_eq!(
        (first.name.as_str(), first.kind, first.version.as_str()),
        ("gba.dat", "file", "v1")
    );
    assert_eq!((first.consoles, first.games, first.licence, first.newer), (1, 1, None, None));
    assert_eq!(first.credit, "Added by you from gba.dat");
    let vault = desk.path("vault");
    assert!(vault.join("databases/0001.sqlite").is_file(), "in the vault (D-100)");

    set_database_order(app, vec!["0002".into(), "0001".into()]).unwrap();
    assert_eq!(ids(), ["0002", "0001"]);
    assert_eq!(set_database_order(app, vec!["0001".into()]).unwrap_err().kind, "refused");
    remove_database(app, "0002".into()).unwrap();
    assert_eq!(ids(), ["0001"]);
    assert_eq!(kite(&desk).1, "Kite", "games keep what it gave");
}

#[test]
fn a_site_that_can_t_be_reached_marks_its_database_and_the_others_keep_their_answers() {
    let desk = Desk::with_games();
    add_list(&desk, "gba.dat", &gba_list("v1", "Kite (Europe)", false), None);
    add_list(&desk, "md.dat", &gba_list("v7", "Orbit (USA)", false), None);
    let mut found = databases(&desk.app).unwrap();
    ask_each(&desk.app, &mut found, |database| match database.id.as_str() {
        "0001" => Err(crate::error::refused("could not download: dns error")),
        _ => {
            database.newer = Some(true);
            Ok(())
        }
    });
    let answers: Vec<_> = found.iter().map(|one| (one.newer, one.unreachable)).collect();
    assert_eq!(answers, [(None, true), (Some(true), false)]);
}

#[test]
fn databases_from_the_app_s_folder_move_into_the_vault_that_opens() {
    let desk = Desk::with_games();
    let old = desk.app.folders.data.join("databases");
    fs::write(desk.path("gba.dat"), gba_list("v1", "Kite (Europe)", false)).unwrap();
    let prepared = database_files::read(&desk.path("gba.dat"), &old, &()).unwrap();
    database_files::add(prepared, &old, &BTreeMap::new(), None).unwrap();
    assert!(databases(&desk.app).unwrap().is_empty());

    // Another vault that the app knows gets its copy when it opens.
    let list = desk.app.folders.config.join("vaults.json");
    let known: Vec<serde_json::Value> = serde_json::from_slice(&fs::read(&list).unwrap()).unwrap();
    let other =
        serde_json::json!({"id": "other", "name": "Old Vault", "path": "/gone", "volume": ""});
    let both = serde_json::to_vec(&[known[0].clone(), other]).unwrap();
    fs::write(&list, both).unwrap();
    assert!(databases_waiting(&desk.app).unwrap().is_empty());
    move_old_files(&desk.app);
    assert_eq!(databases(&desk.app).unwrap()[0].name, "gba.dat");
    assert!(desk.path("vault/databases/0001.sqlite").is_file());
    assert_eq!(database_files::files(&old).unwrap().len(), 1, "until Old Vault has its copy");
    let waiting = databases_waiting(&desk.app).unwrap();
    super::shapes::check("WaitingVault", &waiting[0]);
    assert_eq!((waiting[0].id.as_str(), waiting[0].name.as_str()), ("other", "Old Vault"));

    // Old Vault was deleted: the person stops waiting for it.
    stop_waiting_for(&desk.app, "other".into()).unwrap();
    assert!(database_files::files(&old).unwrap().is_empty());
    assert!(databases_waiting(&desk.app).unwrap().is_empty());
    assert_eq!(databases(&desk.app).unwrap().len(), 1, "one copy");
}
