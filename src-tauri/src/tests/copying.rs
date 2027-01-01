use super::*;
use crate::destinations::{
    add_destination_app, destinations_waiting, forget_destination, inspect_destination,
    move_destination_here, recognise_destination, remember_destination, remembered_destinations,
};
use crate::export::{
    Blocker, ConflictAnswer, ExportRequest, plan_export, plan_update, planned_files, start_export,
};
use crate::import::plan_import;
use crate::library::{list_games, undo_changes_back};
use crate::operations::{
    self, Copy, continue_operation, discard_operation, discard_preview, stop_operation, why,
};
use crate::report::{report, save_report};
use crate::state::EVENT_PAUSE;
use crate::system_files::{check_file, system_file_details, system_files};
use crate::vault::open_vault;
use engine::catalog::operations::{OperationKind, OperationState, Reached, StopReason};
use engine::export::destinations::remember_export;
use engine::export::{Answer, Scope, State};
use engine::locate::{Certainty, Wanted};
use engine::progress::Progress;
use engine::vault::Vault;
use fixtures::Snapshot;
use formats::model::MediaType;
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::channel;

pub fn everything(desk: &Desk, target: &str, folder: &str) -> ExportRequest {
    let summary = crate::library::library_summary(&desk.app).unwrap();
    ExportRequest {
        path: desk.path(folder),
        target_id: target.into(),
        folders: Default::default(),
        device_root: None,
        launch_command: None,
        scope: Scope {
            systems: summary.systems.into_iter().map(|count| count.system.id).collect(),
            ..Scope::default()
        },
        media: MediaType::ALL.to_vec(),
        database_names: false,
        answers: Vec::new(),
        accepted_risks: Vec::new(),
        update: None,
        game_lists: Vec::new(),
        switch_on_lists: false,
        apps: Vec::new(),
    }
}

/// Accepts every risk and waits for the end.
pub fn export(desk: &Desk, target: &str, folder: &str) -> Operation {
    let mut request = everything(desk, target, folder);
    let plan = plan_export(&desk.app, request.clone()).unwrap();
    request.accepted_risks = plan.warnings.into_iter().map(|warning| warning.id).collect();
    let conflicts = plan.conflicts.into_iter();
    let keep = conflicts.map(|one| ConflictAnswer { path: one.path, answer: Answer::Keep });
    request.answers = keep.collect();
    let plan = plan_export(&desk.app, request).unwrap();
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    let started = start_export(&desk.app, plan.id).unwrap();
    desk.finished(started.id)
}

pub fn many_games(root: &Path) {
    for number in 0..80 {
        let name = format!("ROMs/gba/Game {number:02}.gba");
        fixtures::write(root, &name, &rom::gba(number));
    }
    fixtures::write(root, "ES-DE/gamelists/", b"");
}

#[test]
fn the_first_import_opens_its_new_vault_before_it_answers() {
    let desk = Desk::new();
    library(&desk.path("source"));
    let before = Snapshot::take(&desk.path("source"));
    let plan = desk.scan("source");
    assert_eq!(plan.blockers, ["no_vault"]);
    assert_eq!(plan.new_games, 3);
    let choices = ImportChoices { new_vault_path: Some(desk.path("vault")), ..plan.choices };
    let plan = plan_import(&desk.app, plan.scan_id, choices).unwrap();
    assert!(plan.blockers.is_empty() && plan.free_bytes > 0);

    let started = start_import(&desk.app, plan.scan_id, plan.choices).unwrap();
    let names = desk.event_names();
    assert!(names.contains(&"vault-changed".to_string()));
    assert_eq!(started.games, 3);
    let done = desk.finished(started.id);
    is_done(&done);
    assert_eq!((done.done_bytes, done.place.as_str()), (done.total_bytes, "source"));
    assert_eq!(done.product_name, "ES-DE");
    let last = desk.events("operation").pop().unwrap();
    assert_eq!(last["state"], "done");
    assert!(before.diff(&Snapshot::take(&desk.path("source"))).is_empty());

    let report = report(&desk.app, done.id).unwrap();
    assert_eq!((report.games_added, report.root), (3, desk.path("source")));
    let of_import = GameQuery { import_id: Some(done.id), ..every_game() };
    assert_eq!(crate::library::game_ids(&desk.app, of_import).unwrap().len(), 3);
}

#[test]
fn a_stopped_import_goes_on_where_it_was() {
    let desk = Desk::new();
    many_games(&desk.path("source"));
    let plan = desk.scan("source");
    let again = plan.choices.clone();
    let choices = ImportChoices { new_vault_path: Some(desk.path("vault")), ..plan.choices };
    let started = start_import(&desk.app, plan.scan_id.clone(), choices).unwrap();

    // Nothing else may start or replace the vault meanwhile.
    assert_eq!(
        plan_import(&desk.app, plan.scan_id.clone(), again.clone())
            .unwrap()
            .blockers
            .last()
            .unwrap(),
        "busy"
    );
    assert_eq!(start_import(&desk.app, plan.scan_id, again).unwrap_err().kind, "refused");
    let other = desk.path("other");
    assert_eq!(crate::vault::create_vault(&desk.app, other).unwrap_err().kind, "refused");
    assert!(!desk.path("other").exists());

    stop_operation(&desk.app, started.id).unwrap();
    let stopped = desk.finished(started.id);
    assert_eq!(stopped.state, OperationState::Interrupted);
    assert_eq!(stopped.games, 80);
    assert!(stopped.total_bytes > stopped.done_bytes);
    assert_eq!(stopped.stopped.unwrap().reason, StopReason::Person);
    assert_eq!(desk.events("operation").pop().unwrap()["state"], "interrupted");

    let goes_on = continue_operation(&desk.app, started.id).unwrap();
    assert_eq!(goes_on.id, started.id);
    let done = desk.finished(started.id);
    is_done(&done);
    assert_eq!((done.stopped, done.system), (None, None));
    let copied = |event: &Value| event["state"] == "running" && event["system"] == "gba";
    assert!(desk.events("operation").iter().any(copied));
    let page = crate::library::list_games(&desk.app, every_game(), 0, 1).unwrap();
    assert_eq!(page.total, 80);
}

#[test]
fn a_copy_says_why_it_cannot_go_on() {
    let desk = Desk::new();
    many_games(&desk.path("source"));
    let plan = desk.scan("source");
    let choices = ImportChoices { new_vault_path: Some(desk.path("vault")), ..plan.choices };
    let id = start_import(&desk.app, plan.scan_id, choices).unwrap().id;
    stop_operation(&desk.app, id).unwrap();
    desk.finished(id);
    let vault = desk.app.vault().unwrap();
    let reason = |error: engine::Error| why(&vault, id, &error.into()).reason;
    let full = std::io::ErrorKind::StorageFull.into();
    assert_eq!(reason(engine::Error::Io { path: "a".into(), source: full }), StopReason::DiskFull);
    assert_eq!(reason(engine::Error::Invalid("odd".into())), StopReason::Other);

    fs::rename(desk.path("source"), desk.path("elsewhere")).unwrap();
    assert_eq!(continue_operation(&desk.app, id).unwrap().state, OperationState::Running);
    let stopped = desk.finished(id).stopped.unwrap();
    assert_eq!(stopped.reason, StopReason::DriveGone);
    assert_eq!(Path::new(&stopped.detail), desk.path("source"));

    fs::rename(desk.path("elsewhere"), desk.path("source")).unwrap();
    continue_operation(&desk.app, id).unwrap();
    is_done(&desk.finished(id));
}

#[test]
fn a_copy_stops_also_before_its_first_file() {
    let desk = Desk::with_games();
    fs::create_dir(desk.path("card")).unwrap();
    let id = export(&desk, "folders", "card").id;
    let compares = |_: &Vault, _: i64, copy: &Copy| {
        while !copy.cancelled() {
            sleep(Duration::from_millis(1));
        }
        Err(engine::Error::Cancelled.into())
    };
    let vault = desk.app.vault().unwrap();
    vault.catalog.set_operation(id, OperationState::Interrupted, &()).unwrap();
    let goes_on = operations::go_on(&desk.app, id, compares).unwrap();
    assert_eq!((goes_on.state, goes_on.stage), (OperationState::Running, None));
    assert_eq!(desk.events("operation").pop().unwrap()["state"], "running");
    stop_operation(&desk.app, id).unwrap();
    assert_eq!(desk.finished(id).stopped.unwrap().reason, StopReason::Person);

    // Once it copies again, a crash must not show why it was stopped before.
    let copies = |vault: &Vault, id: i64, copy: &Copy| {
        copy.report("copying", 1, 2, "a.gba");
        assert_eq!(vault.catalog.reached(id)?.unwrap().stopped, None);
        Ok(vault.catalog.set_operation(id, OperationState::Done, &())?)
    };
    operations::go_on(&desk.app, id, copies).unwrap();
    is_done(&desk.finished(id));
}

/// An export planned at once would be refused if the library still changed after its plan.
#[test]
fn games_are_looked_up_from_the_moment_a_copy_has_ended_however_it_ended() {
    let desk = Desk::with_games();
    fs::create_dir(desk.path("card")).unwrap();
    let id = export(&desk, "folders", "card").id;
    let changes = || desk.app.changes.load(Ordering::Relaxed);
    let ends: [fn() -> crate::error::Result<()>; 4] = [
        || Ok(()),
        || Err(engine::Error::Cancelled.into()),
        || Err(engine::Error::Invalid("odd".into()).into()),
        || panic!("a copy that breaks"),
    ];
    for (number, end) in ends.into_iter().enumerate() {
        let (go, wait) = channel();
        let looked = desk.events("library-changed").len();
        let copies = move |_: &Vault, _: i64, _: &Copy| {
            wait.recv().unwrap();
            end()
        };
        operations::go_on(&desk.app, id, copies).unwrap();
        // The lookup waits for the vault, so it can't be over before this test looks.
        let open = lock(&desk.app.open);
        go.send(()).unwrap();
        while desk.app.is_copying() {
            std::hint::spin_loop();
        }
        let (is_looking, before) = (desk.app.hashing.is_running(), changes());
        desk.app.wait_for_copy();
        let after = changes();
        drop(open);
        assert!(is_looking, "end {number}: the lookup is claimed");
        assert_eq!(before, after, "end {number}: the library changed later");
        desk.wait(|| !desk.app.hashing.is_running());
        // The copy that breaks tells nothing itself.
        let told = if number == 3 { 1 } else { 2 };
        desk.wait(|| desk.events("library-changed").len() >= looked + told);
    }
}

#[test]
fn a_new_import_answers_at_once_and_can_be_stopped_before_it_compares() {
    let desk = Desk::with_games();
    let source = desk.path("source");
    let begin = |vault: &Vault| {
        let place = source.to_string_lossy();
        let id = vault.catalog.start_operation(OperationKind::Import, &place, "es-de", &())?;
        Ok((id, Reached { games: 3, ..Reached::default() }))
    };
    let compares = |vault: &Vault, id: i64, copy: &Copy| {
        while !copy.cancelled() {
            sleep(Duration::from_millis(1));
        }
        vault.catalog.set_operation(id, OperationState::Interrupted, &())?;
        Err(engine::Error::Cancelled.into())
    };
    let started = operations::start(&desk.app, begin, compares).unwrap();
    assert_eq!((started.state, started.games), (OperationState::Running, 3));
    assert_eq!(desk.events("operation").pop().unwrap()["id"], started.id);
    let refused = |_: &Vault| -> crate::error::Result<_> { panic!("one at a time") };
    assert!(operations::start(&desk.app, refused, |_, _, _| Ok(())).is_err());
    stop_operation(&desk.app, started.id).unwrap();
    let stopped = desk.finished(started.id);
    assert_eq!(stopped.state, OperationState::Interrupted);
    assert_eq!(stopped.stopped.unwrap().reason, StopReason::Person);
}

#[test]
fn a_copy_that_cannot_begin_says_why_and_blocks_nothing() {
    let desk = Desk::with_games();
    fs::create_dir(desk.path("card")).unwrap();
    let request = everything(&desk, "folders", "card");
    let plan = plan_export(&desk.app, request).unwrap();
    fs::remove_dir(desk.path("card")).unwrap();
    let before = operations(&desk.app).unwrap().len();
    let error = start_export(&desk.app, plan.id).unwrap_err();
    assert_eq!(error.kind, "destination_offline", "{}", error.message);
    assert_eq!(operations(&desk.app).unwrap().len(), before);
    assert!(!desk.app.is_copying());
}

#[test]
fn a_stopped_import_can_be_discarded() {
    let desk = Desk::new();
    many_games(&desk.path("source"));
    let plan = desk.scan("source");
    let choices = ImportChoices { new_vault_path: Some(desk.path("vault")), ..plan.choices };
    let started = start_import(&desk.app, plan.scan_id, choices).unwrap();
    stop_operation(&desk.app, started.id).unwrap();
    discard_preview(&desk.app, started.id).unwrap();
    discard_operation(&desk.app, started.id).unwrap();
    assert_eq!(desk.finished(started.id).state, OperationState::Discarded);
    assert!(continue_operation(&desk.app, started.id).is_err());
}

#[test]
fn a_stopped_export_is_discarded_after_its_card_is_gone() {
    let desk = Desk::new();
    many_games(&desk.path("source"));
    desk.import("source", Some("vault"));
    fs::create_dir(desk.path("card")).unwrap();
    let plan = plan_export(&desk.app, everything(&desk, "es-de-linux", "card")).unwrap();
    let started = start_export(&desk.app, plan.id).unwrap();
    stop_operation(&desk.app, started.id).unwrap();
    assert_eq!(desk.finished(started.id).state, OperationState::Interrupted);
    fs::rename(desk.path("card"), desk.path("gone")).unwrap();

    let preview = discard_preview(&desk.app, started.id).unwrap();
    assert!(preview.offline && preview.places == [desk.path("card")], "{preview:?}");
    discard_operation(&desk.app, started.id).unwrap();
    assert_eq!(desk.finished(started.id).state, OperationState::Discarded);
}

#[test]
fn closing_the_app_ends_a_copy_cleanly() {
    let desk = Desk::new();
    many_games(&desk.path("source"));
    let plan = desk.scan("source");
    let choices = ImportChoices { new_vault_path: Some(desk.path("vault")), ..plan.choices };
    let started = start_import(&desk.app, plan.scan_id, choices).unwrap();
    desk.app.shut_down();
    assert!(!desk.app.is_copying());
    sleep(Duration::from_millis(50));
    desk.app.hashing.stop();
    // The next start shows the import as stopped.
    open_vault(&desk.app, desk.path("vault")).unwrap();
    assert_eq!(desk.finished(started.id).state, OperationState::Interrupted);
}

#[test]
fn a_source_that_cannot_come_in_says_why() {
    let desk = Desk::with_games();
    let kind = |path: &str| scan_source(&desk.app, request(&desk.path(path))).unwrap_err().kind;
    assert_eq!(kind("vault"), "source_in_vault");
    assert_eq!(kind("nowhere"), "source_unreadable");
    fs::create_dir(desk.path("empty")).unwrap();
    assert_eq!(kind("empty"), "source_empty");
}

#[test]
fn a_folder_that_the_settings_name_and_that_is_gone_is_a_question() {
    let desk = Desk::new();
    let source = desk.path("source");
    library(&source);
    let settings = br#"<?xml version="1.0"?>
<string name="ROMDirectory" value="/invented/place/of/games" />
"#;
    fixtures::write(&source, "ES-DE/settings/es_settings.xml", settings);
    fs::rename(source.join("ROMs"), desk.path("elsewhere")).unwrap();
    let error = scan_source(&desk.app, request(&source)).unwrap_err();
    assert_eq!(error.kind, "source_folder_missing");
    let question = error.folder.unwrap();
    assert_eq!(question.holds, "games");
    super::shapes::check("FolderQuestion", &question);

    let answer = [(question.configured, desk.path("elsewhere"))];
    let request = ScanRequest { folders: answer.into_iter().collect(), ..request(&source) };
    assert_eq!(scan_source(&desk.app, request).unwrap().new_games, 3);
}

#[test]
fn an_export_waits_for_answers_and_the_second_one_has_nothing_to_do() {
    let desk = Desk::with_games();
    fs::create_dir(desk.path("card")).unwrap();
    let plan = plan_export(&desk.app, everything(&desk, "es-de-linux", "card")).unwrap();
    assert_eq!(plan.outcome, "blocked", "the PlayStation has no BIOS");
    assert_eq!(start_export(&desk.app, plan.id).unwrap_err().kind, "refused");
    assert!(plan.systems.iter().all(|system| system.unsupported.is_none()));
    assert!(plan.warnings.iter().any(|warning| warning.locate.is_some()), "{:?}", plan.warnings);

    let done = export(&desk, "es-de-linux", "card");
    is_done(&done);
    assert_eq!((done.games, done.place.as_str()), (3, "card"));
    let again = report(&desk.app, done.id).unwrap().request.unwrap();
    assert_eq!((again.target_id.as_str(), again.path), ("es-de-linux", desk.path("card")));
    assert_eq!((again.scope.systems.len(), again.media.len()), (2, MediaType::ALL.len()));
    assert!(again.answers.is_empty() && again.accepted_risks.is_empty());
    let mut request = everything(&desk, "es-de-linux", "card");
    request.accepted_risks = plan.warnings.into_iter().map(|warning| warning.id).collect();
    assert_eq!(plan_export(&desk.app, request).unwrap().outcome, "up_to_date");
}

/// Someone else's cover lies where the app wants to write its own.
#[test]
fn an_export_can_start_only_after_a_choice_about_a_cover_of_someone_else() {
    let desk = Desk::with_games();
    let place = "ES-DE/downloaded_media/gba/covers/Orbit (USA).png";
    fixtures::write(&desk.path("card"), place, b"theirs");
    let mut request = everything(&desk, "es-de-linux", "card");
    let warnings = plan_export(&desk.app, request.clone()).unwrap().warnings;
    request.accepted_risks = warnings.into_iter().map(|warning| warning.id).collect();
    let plan = plan_export(&desk.app, request.clone()).unwrap();
    assert_eq!((plan.outcome, plan.blockers.len()), ("blocked", 1), "{:?}", plan.blockers);
    assert!(matches!(plan.blockers[0], Blocker::Conflicts { files: 1 }));
    assert_eq!(start_export(&desk.app, plan.id).unwrap_err().kind, "refused");
    assert_eq!(fs::read(desk.path("card").join(place)).unwrap(), b"theirs");
    assert_eq!(fs::read_dir(desk.path("card")).unwrap().count(), 1, "nothing was written");

    request.answers.push(ConflictAnswer { path: place.into(), answer: Answer::Keep });
    let plan = plan_export(&desk.app, request).unwrap();
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    let id = start_export(&desk.app, plan.id).unwrap().id;
    is_done(&desk.finished(id));
    assert_eq!(fs::read(desk.path("card").join(place)).unwrap(), b"theirs");
}

#[test]
fn a_yes_to_replacing_a_file_is_asked_again_when_another_file_is_there() {
    let desk = Desk::with_games();
    let place = "ROMs/gba/Orbit (USA).gba";
    fixtures::write(&desk.path("card"), place, b"theirs");
    let mut request = everything(&desk, "es-de-linux", "card");
    let conflict = &plan_export(&desk.app, request.clone()).unwrap().conflicts[0];
    shapes::check("Conflict", conflict);
    shapes::check("ShownFile", &conflict.shown);
    let answer = json!({"path": place, "action": "replace", "shown": conflict.shown});
    request.answers = vec![serde_json::from_value(answer).unwrap()];
    let answer = |request: &ExportRequest| {
        plan_export(&desk.app, request.clone()).unwrap().conflicts[0].answer
    };
    assert_eq!(answer(&request), Some("replace"));
    fixtures::write(&desk.path("card"), place, b"another one of theirs");
    assert_eq!(answer(&request), None);
}

#[test]
fn an_updated_file_is_listed_with_its_size_before() {
    let desk = Desk::with_games();
    fs::create_dir(desk.path("card")).unwrap();
    export(&desk, "es-de-linux", "card");
    let ids = crate::library::game_ids(&desk.app, every_game()).unwrap();
    crate::library::set_favorite(&desk.app, ids, true).unwrap();
    let plan = plan_export(&desk.app, everything(&desk, "es-de-linux", "card")).unwrap();
    let files = |state| planned_files(&desk.app, plan.id.clone(), state, 0, 9).unwrap().rows;
    let updated = files(State::Updated);
    assert!(!updated.is_empty());
    for file in updated {
        let there = fs::metadata(desk.path("card").join(&file.path)).unwrap().len();
        assert_eq!(file.bytes_before, Some(there));
        assert_ne!(file.bytes, there);
    }
    assert!(files(State::Identical).iter().all(|file| file.bytes_before.is_none()));
}

#[test]
fn a_file_is_located_for_the_export_that_asks_for_it() {
    let desk = Desk::with_games();
    let app = &desk.app;
    fs::create_dir(desk.path("card")).unwrap();
    export(&desk, "folders", "card");
    let plan = plan_export(app, everything(&desk, "es-de-linux", "card")).unwrap();
    let id = plan.warnings.iter().find_map(|warning| match &warning.locate {
        Some(Wanted::SystemFile { id }) => Some(id.clone()),
        _ => None,
    });
    let id = id.unwrap();
    let here = Some("es-de-linux".to_string());
    let listed = |target| system_files(app, target).unwrap().iter().any(|row| row.id == id);
    assert!(listed(here.clone()) && !listed(None), "the last export asks for nothing");
    assert!(system_file_details(app, id.clone(), here.clone()).is_ok());
    // Looking at another export in between changes nothing.
    plan_export(app, everything(&desk, "folders", "card")).unwrap();
    fixtures::write(&desk.path("attic"), "some.bin", b"invented");
    let (wanted, file) = (Wanted::SystemFile { id }, desk.path("attic/some.bin"));
    assert_eq!(check_file(app, wanted, file, here).unwrap().certainty, Certainty::Different);
}

/// Daijisho's list has neither ratings nor players, so taking it for the library would lose them.
#[test]
fn a_card_with_es_de_and_daijisho_is_read_and_offered_as_es_de() {
    let desk = Desk::with_games();
    let card = desk.path("card");
    let list = b"<gameList><game><path>./Orbit.gba</path><name>Orbit</name></game></gameList>";
    let orbit = rom::gba(7);
    tree(&card, &[("Daijisho-import/gba/gamelist.xml", list), ("ROMs/gba/Orbit.gba", &orbit)]);
    let taken_for = || {
        let detected = inspect_destination(&desk.app, card.clone()).unwrap().detected.unwrap();
        (desk.scan("card").source.origin.product, detected.name)
    };
    assert_eq!(taken_for(), ("daijisho".into(), "Daijisho".into()));
    tree(&card, &[("ES-DE/settings/es_settings.xml", b""), ("ES-DE/gamelists/", b"")]);
    assert_eq!(taken_for(), ("es-de".into(), "ES-DE".into()));
}

/// The files of a disc image find each other by name, so two of one name keep it.
#[test]
fn a_shared_picture_is_warned_about_and_holds_nothing_up() {
    let desk = Desk::new();
    let disc = |seed| fixtures::disc::raw(&fixtures::disc::ps1(seed, "ABCD_000.01"), 2);
    tree(
        &desk.path("source"),
        &[
            ("ROMs/psx/Tide.ccd", b"[CloneCD]\r\n"),
            ("ROMs/psx/Tide.img", &disc(1)),
            ("ROMs/psx/Hacks/Tide.ccd", b"[CloneCD]\r\n"),
            ("ROMs/psx/Hacks/Tide.img", &disc(2)),
            ("ES-DE/downloaded_media/psx/covers/Tide.png", &png(30, 40, [1, 2, 3])),
            ("ES-DE/gamelists/", b""),
        ],
    );
    desk.import("source", Some("vault"));
    fs::create_dir(desk.path("card")).unwrap();
    let plan = plan_export(&desk.app, everything(&desk, "daijisho", "card")).unwrap();
    let warning = plan.warnings.iter().find(|warning| warning.cause == "same_name").unwrap();
    assert_eq!((warning.games, warning.needs_answer), (2, false));
    let asks = |one: &Blocker| matches!(one, Blocker::Risk { id } if *id == warning.id);
    assert!(!plan.blockers.iter().any(asks), "{:?}", plan.blockers);
}

#[test]
fn what_nobody_knows_is_apart_from_the_warnings() {
    let desk = Desk::new();
    tree(
        &desk.path("source"),
        &[
            ("ROMs/snes/Orbit.zip", &fixtures::zip(&[("Orbit.sfc", &rom::snes(1, false))])),
            ("ES-DE/gamelists/", b""),
        ],
    );
    desk.import("source", Some("vault"));
    fs::create_dir(desk.path("card")).unwrap();
    let plan = plan_export(&desk.app, everything(&desk, "es-de-linux", "card")).unwrap();
    assert!(plan.not_known.iter().any(|one| one.text.contains(".zip") && one.games == 1));
    assert!(plan.warnings.is_empty(), "{:?}", plan.warnings);
}

#[test]
fn a_folder_with_the_name_of_a_game_is_told_and_can_only_be_kept() {
    let desk = Desk::with_games();
    let path = "ROMs/gba/Orbit (USA).gba";
    fs::create_dir_all(desk.path("card").join(path)).unwrap();
    let mut request = everything(&desk, "es-de-linux", "card");
    let plan = plan_export(&desk.app, request.clone()).unwrap();
    let [conflict] = &plan.conflicts[..] else { panic!("{:?}", plan.conflicts) };
    assert!(conflict.reason.starts_with("A folder with this name is there."));
    request.answers = vec![ConflictAnswer { path: path.into(), answer: Answer::Keep }];
    let kept = plan_export(&desk.app, request).unwrap();
    assert_eq!((kept.games, kept.bytes), (plan.games, plan.bytes));
    assert!(!kept.blockers.iter().any(|blocker| matches!(blocker, Blocker::Conflicts { .. })));
}

#[test]
fn an_export_is_reviewed_again_after_the_library_changed() {
    let desk = Desk::with_games();
    fs::create_dir(desk.path("card")).unwrap();
    let mut request = everything(&desk, "es-de-linux", "card");
    request.scope.systems = vec!["gba".into()];
    let plan = plan_export(&desk.app, request).unwrap();
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    let games = crate::library::game_ids(&desk.app, every_game()).unwrap();
    crate::library::set_favorite(&desk.app, games, true).unwrap();
    let refused = start_export(&desk.app, plan.id).unwrap_err();
    assert!(refused.message.contains("library changed"), "{refused:?}");
}

#[test]
fn a_saved_report_can_leave_out_every_name() {
    let desk = Desk::with_games();
    fs::create_dir(desk.path("card")).unwrap();
    export(&desk, "es-de-linux", "card");
    for operation in operations(&desk.app).unwrap() {
        let path = desk.path("report.txt");
        save_report(&desk.app, operation.id, path.clone(), false).unwrap();
        assert!(fs::read_to_string(&path).unwrap().contains(&*desk.dir.path().to_string_lossy()));
        save_report(&desk.app, operation.id, path.clone(), true).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("done"), "{text}");
        for name in ["Voyage", "Orbit", "Kite", "source", "card", "/"] {
            assert!(!text.contains(name), "{name} in {text}");
        }
    }
}

#[test]
fn an_import_that_brings_back_a_lost_file_says_so() {
    let desk = Desk::with_games();
    let place = "roms/gba/Orbit (USA).gba";
    let lost = desk.path("vault").join(place);
    std::fs::remove_file(&lost).unwrap();

    let plan = desk.scan("source");
    assert_eq!((plan.new_games, plan.restored_files), (0, 1));
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    let done = desk.import("source", None);
    is_done(&done);
    assert!(lost.is_file());
    let report = report(&desk.app, done.id).unwrap();
    assert!(
        report.skipped.iter().any(|item| item.detail.contains(&format!("back at {place}."))),
        "{report:?}"
    );
}

/// Each new plan answers at once, so the screens can show the totals as the person ticks.
#[test]
fn size_games_and_losses_follow_the_ticked_consoles_and_media() {
    let desk = Desk::with_games();
    fs::create_dir(desk.path("card")).unwrap();
    let plan = |target, change: &dyn Fn(&mut ExportRequest)| {
        let mut request = everything(&desk, target, "card");
        change(&mut request);
        plan_export(&desk.app, request).unwrap()
    };
    let full = plan("es-de-linux", &|_| {});
    let without_covers =
        plan("es-de-linux", &|request| request.media.retain(|kind| *kind != MediaType::Cover));
    assert_eq!(without_covers.games, full.games);
    assert!(without_covers.bytes < full.bytes);
    let without_psx =
        plan("es-de-linux", &|request| request.scope.systems.retain(|id| id != "psx"));
    let psx = without_psx.systems.iter().find(|system| system.system == "psx").unwrap();
    assert_eq!((without_psx.games, psx.chosen, psx.bytes), (full.games - 1, 0, 0));
    assert!(without_psx.bytes < without_covers.bytes);
    // Only the PlayStation game has a field that only the old library knows.
    let unknown =
        |plan: &crate::export::ExportPlan| plan.losses.iter().any(|loss| loss.kind == "unknown");
    assert!(unknown(&full) && !unknown(&without_psx));

    let covers_lost = |plan: &crate::export::ExportPlan| {
        plan.losses.iter().any(|loss| loss.media_kind == Some(MediaType::Cover))
    };
    assert!(covers_lost(&plan("minui", &|_| {})));
    assert!(!covers_lost(&plan("minui", &|request| request
        .media
        .retain(|kind| *kind != MediaType::Cover))));
}

/// The list of the first console at an ES-DE card.
fn first_list(card: &Path) -> PathBuf {
    let mut lists: Vec<PathBuf> = fs::read_dir(card.join("ES-DE/gamelists"))
        .unwrap()
        .map(|folder| folder.unwrap().path().join("gamelist.xml"))
        .filter(|list| list.is_file())
        .collect();
    lists.sort();
    lists.remove(0)
}

/// The small library exported to an ES-DE card that the vault remembers.
fn remembered_card() -> (Desk, i64) {
    let desk = Desk::with_games();
    fs::create_dir(desk.path("card")).unwrap();
    let done = export(&desk, "es-de-linux", "card");
    let vault = desk.app.vault().unwrap();
    let destination = remember_export(&vault, done.id, "Card").unwrap();
    (desk, destination)
}

/// Whether an event tells how the review of an update goes on.
fn is_update(name: &str, payload: &serde_json::Value) -> bool {
    name == "task-progress" && payload["task"] == "update"
}

#[test]
fn an_update_review_shows_what_came_back_from_the_destination() {
    let (desk, destination) = remembered_card();
    let list = first_list(&desk.path("card"));
    let text = fs::read_to_string(&list).unwrap();
    fs::write(&list, text.replacen("</game>", "<favorite>true</favorite></game>", 1)).unwrap();

    let update = plan_update(&desk.app, destination).unwrap().update.unwrap();
    let back = update.changes_back.as_ref().unwrap();
    assert_eq!((back.favourites, back.played, back.questions), (1, 0, 0), "{back:?}");
    assert!(back.unreadable.is_empty() && back.cannot.is_empty(), "{back:?}");
    // Undo takes back that step only.
    let vault = desk.app.vault().unwrap();
    let favourites = || {
        let filter = engine::catalog::search::Filter { favorite: true, ..Default::default() };
        vault.catalog.list_ids(&filter, Default::default(), false).unwrap().len()
    };
    let marked = favourites();
    undo_changes_back(&desk.app, back.change.unwrap()).unwrap();
    assert_eq!(favourites(), marked - 1);
    let again = plan_update(&desk.app, destination).unwrap().update.unwrap();
    assert_eq!(again.changes_back.unwrap().favourites, 0);

    // Played there, then a title edited here: Undo of what came back is refused, and the edit
    // stays.
    let played = text.replacen("</game>", "<playcount>2</playcount></game>", 1);
    fs::write(&list, played).unwrap();
    let back = plan_update(&desk.app, destination).unwrap().update.unwrap().changes_back.unwrap();
    assert_eq!(back.played, 1, "{back:?}");
    let games = vault.catalog.list_ids(&Default::default(), Default::default(), false).unwrap();
    let title = engine::catalog::edits::Edit::Set("Renamed".into());
    vault.catalog.edit(&games[..1], formats::model::Field::Title, &title).unwrap();
    let refused = undo_changes_back(&desk.app, back.change.unwrap()).unwrap_err();
    assert_eq!(refused.kind, "refused", "{refused:?}");
    let renamed = vault.catalog.releases(&games[..1]).unwrap()[0].title().to_string();
    assert_eq!(renamed, "Renamed");

    // A damaged list is named, and nothing comes back from it.
    fs::write(&list, "<gameList><game><path>./Broken").unwrap();
    let damaged = plan_update(&desk.app, destination).unwrap().update.unwrap();
    let unreadable = &damaged.changes_back.unwrap().unreadable;
    assert!(unreadable.len() == 1 && unreadable[0].ends_with("gamelist.xml"), "{unreadable:?}");
}

#[test]
fn an_update_review_backs_up_the_saves_on_the_card_and_shows_them_in_game_details() {
    let (desk, destination) = card_with_two_apps("retroarch-linux");
    let card = desk.path("card");
    // RetroArch names a battery save after the game's file.
    let consoles = fs::read_dir(card.join("ROMs")).unwrap().map(|entry| entry.unwrap().path());
    let mut games: Vec<PathBuf> = consoles
        .flat_map(|console| fs::read_dir(console).unwrap().map(|entry| entry.unwrap().path()))
        .filter(|path| path.is_file() && path.extension().is_some_and(|e| e != "xml"))
        .collect();
    games.sort();
    let stem = games[0].file_stem().unwrap().to_string_lossy().into_owned();
    fixtures::write(&card, &format!(".config/retroarch/saves/{stem}.srm"), b"a battery save");
    let before = Snapshot::take(&card);

    let update = plan_update(&desk.app, destination).unwrap().update.unwrap();
    assert!(before.diff(&Snapshot::take(&card)).is_empty(), "the card changed");
    let saves = update.saves.unwrap();
    assert_eq!((saves.found, saves.copies.len(), saves.states), (1, 1, true));
    let game = saves.copies[0].game_id.unwrap();
    assert!(saves.copies[0].title.is_some());
    let copies = crate::details::game_details(&desk.app, game).unwrap().saves;
    assert_eq!((copies.len(), copies[0].name.as_str()), (1, format!("{stem}.srm").as_str()));
    super::shapes::check("BackedUp", &saves.copies[0]);
    super::shapes::check("SaveCopy", &copies[0]);

    // Nothing new the next time, so nothing to undo.
    let again = plan_update(&desk.app, destination).unwrap().update.unwrap();
    assert_eq!(again.saves.unwrap().backup_id, None);
    let changes = desk.app.changes.load(Ordering::Relaxed);
    // Only the latest backup can be undone. The engine's tests take one back, with a bin.
    let later = saves.backup_id.unwrap() + 1;
    assert!(crate::saves::undo_save_backup(&desk.app, later).is_err());
    // The review stays good: no plan holds copies of saves.
    assert_eq!(desk.app.changes.load(Ordering::Relaxed), changes);
    assert_eq!(crate::details::game_details(&desk.app, game).unwrap().saves.len(), 1);
    assert!(before.diff(&Snapshot::take(&card)).is_empty(), "the card changed");
}

#[test]
fn a_save_put_back_to_an_older_copy_is_a_question_in_needs_attention() {
    let (desk, destination) = card_with_two_apps("retroarch-linux");
    let card = desk.path("card");
    let saves = card.join(".config/retroarch/saves");
    let games = fs::read_dir(card.join("ROMs")).unwrap().map(|entry| entry.unwrap().path());
    let games = games.flat_map(|console| fs::read_dir(console).unwrap().map(|e| e.unwrap().path()));
    let mut games: Vec<PathBuf> = games
        .filter(|path| path.is_file() && path.extension().is_some_and(|e| e != "xml"))
        .collect();
    games.sort();
    let save = saves.join(format!("{}.srm", games[0].file_stem().unwrap().to_string_lossy()));
    let mut game = None;
    for bytes in [&b"level 1"[..], b"level 2", b"level 1"] {
        fixtures::write(&saves, save.file_name().unwrap().to_str().unwrap(), bytes);
        let update = plan_update(&desk.app, destination).unwrap().update.unwrap();
        game = game.or(update.saves.unwrap().copies.first().and_then(|copy| copy.game_id));
    }
    let game = game.unwrap();
    let newest = || {
        let copies = crate::details::game_details(&desk.app, game).unwrap().saves;
        copies.iter().map(|copy| copy.newest).collect::<Vec<bool>>()
    };
    assert_eq!(newest(), [true, false]);

    let attention = crate::attention::attention(&desk.app, false).unwrap();
    let group = attention.questions.iter().find(|group| group.kind == "save").unwrap();
    let question = &group.questions[0];
    assert_eq!(question.game.as_ref().map(|game| game.id), Some(game));
    let sources =
        (question.current.as_ref().unwrap().source.as_deref(), question.incoming.source.as_deref());
    assert_eq!(sources, (Some("Card"), Some("Card")));
    assert!(
        question
            .current
            .as_ref()
            .unwrap()
            .text
            .starts_with(save.file_name().unwrap().to_str().unwrap())
    );
    // A much smaller save is told from the one that was played.
    assert!(question.incoming.text.ends_with(", 7 bytes"), "{}", question.incoming.text);
    super::shapes::check("Question", question);

    let accept = crate::attention::Answer::Accept;
    crate::attention::answer_questions(&desk.app, vec![question.id], accept, None).unwrap();
    assert_eq!(newest(), [false, true]);
}

/// The card of `remembered_card` with a second app beside ES-DE.
fn card_with_two_apps(second: &str) -> (Desk, i64) {
    let (desk, destination) = remembered_card();
    let vault = desk.app.vault().unwrap();
    let mut apps = vault.catalog.destination(destination).unwrap().apps;
    // The root as the device names it, for the paths in the playlists.
    let root_on_device = Some("/home/ada".into());
    let target = second.into();
    apps.push(engine::export::Request { target, root_on_device, ..apps[0].clone() });
    vault.catalog.set_apps(destination, &apps).unwrap();
    (desk, destination)
}

/// The same request with a yes to every warning of its review, and of the reviews of its other
/// apps.
fn accepting(review: &crate::export::ExportPlan) -> ExportRequest {
    let ids = |review: &crate::export::ExportPlan| {
        review.warnings.iter().map(|warning| warning.id.clone()).collect::<Vec<_>>()
    };
    let mut request = review.request.clone();
    request.accepted_risks = ids(review);
    for (app, its) in request.apps.iter_mut().zip(&review.apps) {
        app.accepted_risks = ids(its);
    }
    request
}

#[test]
fn an_update_of_two_apps_brings_back_once_and_writes_both_after_one_review() {
    let (desk, destination) = card_with_two_apps("retroarch-linux");
    let list = first_list(&desk.path("card"));
    let text = fs::read_to_string(&list).unwrap();
    fs::write(&list, text.replacen("</game>", "<favorite>true</favorite></game>", 1)).unwrap();
    let favourites = |desk: &Desk| {
        let query = GameQuery { favorites: true, ..every_game() };
        list_games(&desk.app, query, 0, 10).unwrap().total
    };
    let had = favourites(&desk);

    let review = plan_update(&desk.app, destination).unwrap();
    assert_eq!(review.target.id, "es-de-linux");
    let [retroarch] = &review.apps[..] else { panic!("{:?}", review.apps.len()) };
    assert_eq!(retroarch.target.id, "retroarch-linux");
    assert_eq!(review.request.apps[0].target_id, "retroarch-linux");
    assert!(retroarch.request.apps.is_empty());
    // What came back is the destination's, once, and only in the first app's review.
    let back = review.update.as_ref().unwrap().changes_back.as_ref().unwrap();
    assert_eq!((back.favourites, back.played), (1, 0), "{back:?}");
    assert!(retroarch.update.as_ref().unwrap().changes_back.is_none());
    let vault = desk.app.vault().unwrap();
    let change = vault.catalog.last_change().unwrap().unwrap();
    assert_eq!((change.action.as_str(), change.games), ("changes_back", 1));
    assert_eq!(favourites(&desk), had + 1);
    // Each app's files can be looked at in its own review.
    let files = planned_files(&desk.app, retroarch.id.clone(), State::New, 0, 100).unwrap();
    assert!(files.rows.iter().all(|file| file.path.starts_with(".config/retroarch/")));
    assert!(!files.rows.is_empty());

    let review = plan_export(&desk.app, accepting(&review)).unwrap();
    let all = std::iter::once(&review).chain(&review.apps);
    let blockers: Vec<_> = all.flat_map(|one| &one.blockers).collect();
    assert!(blockers.is_empty(), "{blockers:?}");
    let started = start_export(&desk.app, review.id.clone()).unwrap();
    desk.finished(started.id);
    let exports: Vec<_> = operations::operations(&desk.app)
        .unwrap()
        .into_iter()
        .filter(|one| one.kind == OperationKind::Export)
        .collect();
    // The first export to the card, then one for each app.
    assert_eq!(exports.len(), 3, "{exports:?}");
    assert!(exports.iter().all(|one| one.state == OperationState::Done), "{exports:?}");
    assert!(exports.iter().all(|one| one.done_bytes == one.total_bytes), "{exports:?}");
    let playlists = desk.path("card/.config/retroarch/playlists");
    assert!(fs::read_dir(playlists).unwrap().count() > 0);
    // The card is the destination's, and the next review has nothing to do.
    let again = plan_update(&desk.app, destination).unwrap();
    assert!(all_up_to_date(&again), "{:?} {:?}", again.files, again.apps[0].files);
}

/// D-113, on a card with two apps, by the commands that the window calls.
#[test]
fn an_update_with_only_new_saves_offers_them_and_an_update_that_stops_and_goes_on_keeps_them() {
    let (desk, destination) = card_with_two_apps("retroarch-linux");
    let card = desk.path("card");
    let update = |desk: &Desk| {
        let review = plan_update(&desk.app, destination).unwrap();
        let start = plan_export(&desk.app, accepting(&review)).unwrap();
        (review, start_export(&desk.app, start.id).unwrap().id)
    };
    let (_, first) = update(&desk);
    desk.finished(first);
    let waiting = || crate::destinations::destinations_waiting(&desk.app).unwrap();
    assert_eq!(waiting(), 0);

    let games = fs::read_dir(card.join("ROMs/gba")).unwrap().map(|entry| entry.unwrap().path());
    let mut games: Vec<PathBuf> =
        games.filter(|path| path.is_file() && path.extension().unwrap() != "xml").collect();
    games.sort();
    let stem = games[0].file_stem().unwrap().to_string_lossy().into_owned();
    let save = format!(".config/retroarch/saves/{stem}.srm");
    fixtures::write(&card, &save, b"level 1");
    let before = Snapshot::take(&card);
    let review = plan_update(&desk.app, destination).unwrap();
    assert!(all_up_to_date(&review));
    let saves = review.update.unwrap().saves.unwrap();
    assert_eq!((saves.copies.len(), saves.backup_id.is_some()), (1, true));
    // The copies are the destination's, once.
    assert!(review.apps[0].update.as_ref().unwrap().saves.is_none());
    assert_eq!(waiting(), 0);
    assert!(before.diff(&Snapshot::take(&card)).is_empty(), "the card changed");

    // A new save and a changed title: Stop as it begins, then Continue.
    let vault = desk.app.vault().unwrap();
    let all = vault.catalog.list_ids(&Default::default(), Default::default(), false).unwrap();
    let title = engine::catalog::edits::Edit::Set("Renamed".into());
    vault.catalog.edit(&all, formats::model::Field::Title, &title).unwrap();
    fixtures::write(&card, &save, b"level 2");
    // Another thread presses Stop, as the window does, because Stop waits for the copy to end.
    let (starts, started) = channel();
    let app = desk.app.clone();
    let stopper = std::thread::spawn(move || {
        started.recv().unwrap();
        app.stop_copying();
    });
    let first = std::sync::atomic::AtomicBool::new(true);
    desk.on_event(move |_, name, _| {
        if name == "operation" && first.swap(false, Ordering::SeqCst) {
            starts.send(()).unwrap();
            sleep(Duration::from_millis(200));
        }
    });
    let (review, id) = update(&desk);
    let saves = review.update.unwrap().saves.unwrap();
    assert_eq!(saves.copies.len(), 1);
    let game = saves.copies[0].game_id.unwrap();
    stopper.join().unwrap();
    assert_eq!(desk.finished(id).state, OperationState::Interrupted);
    continue_operation(&desk.app, id).unwrap();
    assert_eq!(desk.finished(id).state, OperationState::Done);
    let copies = || crate::details::game_details(&desk.app, game).unwrap().saves;
    assert_eq!(copies().len(), 2);
    assert_eq!(fs::read(card.join(&save)).unwrap(), b"level 2");
    let again = plan_update(&desk.app, destination).unwrap().update.unwrap().saves.unwrap();
    assert_eq!((again.backup_id, copies().len()), (None, 2));
}

/// Whether no app has a file to write.
fn all_up_to_date(review: &crate::export::ExportPlan) -> bool {
    let is_written = |one: &crate::export::ExportPlan| one.files["new"] + one.files["updated"] > 0;
    !std::iter::once(review).chain(&review.apps).any(is_written)
}

#[test]
fn an_update_refused_for_another_mark_on_the_card_offers_this_is_the_card() {
    let (desk, destination) = remembered_card();
    let card = desk.path("card");
    let other_mark = |mark: &str| {
        let vault = desk.app.vault().unwrap();
        let token = vault.catalog.destination(destination).unwrap().token.unwrap();
        let record = card.join(".retro-vault-sync/manifest.tsv");
        let text = fs::read_to_string(&record).unwrap();
        assert!(text.contains(&token));
        fs::write(&record, text.replace(&token, mark)).unwrap();
    };
    other_mark("0123456789abcdef");
    let refused = plan_update(&desk.app, destination).unwrap_err();
    assert_eq!(refused.kind, "other_card", "{refused:?}");
    super::shapes::check("ApiError", &refused);
    let question = refused.card.clone().unwrap();
    super::shapes::check("CardQuestion", &question);
    assert_eq!((question.destination_id, &question.path), (destination, &card));
    let found = recognise_destination(&desk.app, card.clone()).unwrap();
    super::shapes::check("KnownPlace", &found);
    assert_eq!((found.found, found.destination_id), ("copy", Some(destination)));
    assert_eq!(found.name.as_deref(), Some("Card"));

    // "This is the card".
    let looked = desk.events("library-changed").len();
    let left = move_destination_here(&desk.app, destination, question.path.clone()).unwrap();
    assert_eq!(desk.events("library-changed").len(), looked + 1);
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(recognise_destination(&desk.app, card.clone()).unwrap().found, "remembered");
    let review = plan_update(&desk.app, destination).unwrap();

    // An update that stopped is asked about at once when it goes on.
    let review = plan_export(&desk.app, accepting(&review)).unwrap();
    let started = start_export(&desk.app, review.id).unwrap();
    desk.finished(started.id);
    let vault = desk.app.vault().unwrap();
    let report = engine::export::report::Report::open(&vault.catalog, started.id).unwrap();
    let report = report.unwrap();
    vault.catalog.set_operation(started.id, OperationState::Interrupted, &report).unwrap();
    other_mark("fedcba9876543210");
    let refused = continue_operation(&desk.app, started.id).unwrap_err();
    assert_eq!(refused.kind, "other_card", "{refused:?}");
    assert_eq!(refused.card.unwrap().destination_id, destination);
    assert!(!desk.app.is_copying());
}

#[test]
fn a_destination_takes_another_app_of_its_card_and_is_forgotten_without_a_change_there() {
    let (desk, destination) = remembered_card();
    // RetroArch is exported to the same card.
    let mut request = everything(&desk, "retroarch-linux", "card");
    request.device_root = Some("/home/ada".into());
    let plan = plan_export(&desk.app, request.clone()).unwrap();
    request.accepted_risks = plan.warnings.into_iter().map(|warning| warning.id).collect();
    let conflicts = plan.conflicts.into_iter();
    let keep = conflicts.map(|one| ConflictAnswer { path: one.path, answer: Answer::Keep });
    request.answers = keep.collect();
    let plan = plan_export(&desk.app, request).unwrap();
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    let done = desk.finished(start_export(&desk.app, plan.id).unwrap().id);
    // The header counts again after each of these.
    let told = || desk.events("library-changed").len();
    let looked = told();
    add_destination_app(&desk.app, destination, done.id).unwrap();
    assert_eq!(told(), looked + 1);
    let review = plan_update(&desk.app, destination).unwrap();
    assert_eq!(review.apps.len(), 1);

    let before = Snapshot::take(&desk.path("card"));
    let looked = told();
    forget_destination(&desk.app, destination).unwrap();
    assert_eq!(told(), looked + 1);
    assert!(before.diff(&Snapshot::take(&desk.path("card"))).is_empty());
    assert!(plan_update(&desk.app, destination).is_err());
    let found = recognise_destination(&desk.app, desk.path("card")).unwrap();
    assert_eq!((found.found, found.destination_id), ("new", None));
}

#[test]
fn an_update_review_never_takes_a_change_made_meanwhile_as_reviewed() {
    let (desk, destination) = remembered_card();
    // An edit in another window while the review plans.
    desk.on_event(|app, name, payload| {
        if is_update(name, payload) {
            app.library_changed();
        }
    });
    let plan = plan_update(&desk.app, destination).unwrap();
    let refused = start_export(&desk.app, plan.id).unwrap_err();
    assert!(refused.message.contains("library changed"), "{refused:?}");
}

#[test]
fn an_update_review_stopped_after_changes_came_back_says_that_the_library_changed() {
    let (desk, destination) = remembered_card();
    let list = first_list(&desk.path("card"));
    let text = fs::read_to_string(&list).unwrap();
    fs::write(&list, text.replacen("</game>", "<favorite>true</favorite></game>", 1)).unwrap();
    let before = desk.app.changes.load(Ordering::Relaxed);
    // Stop is pressed once the changes are in the vault, while it plans again.
    desk.on_event(|app, name, payload| {
        if !is_update(name, payload) {
            return;
        }
        // So that the next step tells how it goes on, too.
        sleep(EVENT_PAUSE + Duration::from_millis(50));
        let last = app.read(|vault| Ok(vault.catalog.last_change()?)).unwrap();
        if last.is_some_and(|last| last.action == "changes_back") {
            app.task.cancel();
        }
    });
    assert!(plan_update(&desk.app, destination).is_err());
    assert!(desk.app.changes.load(Ordering::Relaxed) > before);
}

/// A program that the list of running programs shows as Ludo, until it is dropped.
struct Open(std::process::Child);

impl Open {
    fn ludo(folder: &Path) -> Open {
        Open(fixtures::program(folder, "ludo"))
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        _ = self.0.kill();
        _ = self.0.wait();
    }
}

#[test]
fn an_update_of_two_apps_with_a_launcher_open_starts_nothing() {
    let (desk, destination) = card_with_two_apps("ludo");
    let review = plan_update(&desk.app, destination).unwrap();
    let review = plan_export(&desk.app, accepting(&review)).unwrap();
    let vault = desk.app.vault().unwrap();
    let token = vault.catalog.destination(destination).unwrap().token;
    let count = operations::operations(&desk.app).unwrap().len();
    let before = Snapshot::take(&desk.path("card"));
    fs::create_dir(desk.path("programs")).unwrap();
    // The second app's launcher is opened after the review. Tests that run at the same time see it
    // too, so it is one that no other test here exports to.
    let refused = {
        let _open = Open::ludo(&desk.path("programs"));
        start_export(&desk.app, review.id.clone())
    };
    let refused = refused.unwrap_err();
    assert!(refused.message.contains("ludo"), "{refused:?}");
    assert!(!desk.app.is_copying());
    assert_eq!(operations::operations(&desk.app).unwrap().len(), count);
    assert!(before.diff(&Snapshot::take(&desk.path("card"))).is_empty());
    assert_eq!(vault.catalog.destination(destination).unwrap().token, token);

    // Closed, the same review writes both.
    let started = start_export(&desk.app, review.id).unwrap();
    desk.finished(started.id);
    let all = operations::operations(&desk.app).unwrap();
    assert_eq!(all.len(), count + 2);
    assert!(all.iter().all(|one| one.state == OperationState::Done), "{all:?}");
}

#[test]
fn a_remembered_destination_says_what_waits_and_what_is_at_its_place() {
    let desk = Desk::with_games();
    let card = desk.path("card");
    fs::create_dir(&card).unwrap();
    let done = export(&desk, "es-de-linux", "card");

    // Not while something copies, which may pass the mark on.
    let begin = |vault: &Vault| {
        let place = card.to_string_lossy();
        let id = vault.catalog.start_operation(OperationKind::Import, &place, "es-de", &())?;
        Ok((id, Reached::default()))
    };
    let copies = |vault: &Vault, id: i64, copy: &Copy| {
        while !copy.cancelled() {
            sleep(Duration::from_millis(1));
        }
        vault.catalog.set_operation(id, OperationState::Interrupted, &())?;
        Err(engine::Error::Cancelled.into())
    };
    let started = operations::start(&desk.app, begin, copies).unwrap();
    let refused = remember_destination(&desk.app, done.id, "Card".into()).unwrap_err();
    assert_eq!(refused.kind, "refused", "{refused:?}");
    stop_operation(&desk.app, started.id).unwrap();
    desk.finished(started.id);

    let told = || desk.events("library-changed").len();
    let looked = told();
    let id = remember_destination(&desk.app, done.id, " Card ".into()).unwrap();
    assert_eq!(told(), looked + 1);
    let again = remember_destination(&desk.app, done.id, "Again".into()).unwrap_err();
    assert_eq!(again.kind, "refused", "{again:?}");
    let shown = || remembered_destinations(&desk.app).unwrap().remove(0);
    let one = shown();
    super::shapes::check("Remembered", &one);
    assert_eq!((one.id, &*one.name, &one.path, one.card), (id, "Card", &card, "ready"));
    assert_eq!(one.apps, ["es-de-linux"]);
    assert_eq!(one.systems.len(), 2);
    assert_eq!((one.waiting.added, one.waiting.gone, one.waiting.changed), (0, 0, 0));
    assert_eq!(destinations_waiting(&desk.app).unwrap(), 0);

    // A changed title waits, counted from the vault alone.
    let vault = desk.app.vault().unwrap();
    let games = vault.catalog.list_ids(&Default::default(), Default::default(), false).unwrap();
    let title = engine::catalog::edits::Edit::Set("Renamed".into());
    vault.catalog.edit(&games[..1], formats::model::Field::Title, &title).unwrap();
    assert_eq!(shown().waiting.changed, 1);
    assert_eq!(destinations_waiting(&desk.app).unwrap(), 1);

    // A clone of the card, while the card is there.
    let record = ".retro-vault-sync/manifest.tsv";
    fs::create_dir_all(desk.path("clone/.retro-vault-sync")).unwrap();
    fs::copy(card.join(record), desk.path("clone").join(record)).unwrap();
    let clone = recognise_destination(&desk.app, desk.path("clone")).unwrap();
    assert_eq!((clone.found, clone.destination_id), ("twin", Some(id)));

    // Another card at the place, then none.
    fs::rename(&card, desk.path("away")).unwrap();
    fs::create_dir(&card).unwrap();
    assert_eq!(shown().card, "no_record");
    fs::remove_dir(&card).unwrap();
    assert_eq!(shown().card, "away");
    assert_eq!(shown().waiting.changed, 1);
}

#[test]
fn a_report_for_a_launcher_that_takes_only_games_starts_with_what_stays() {
    let desk = Desk::with_games();
    for (target, is_first) in [("lemuroid", true), ("trimui", false)] {
        fs::create_dir(desk.path(target)).unwrap();
        let done = export(&desk, target, target);
        for anonymous in [false, true] {
            let path = desk.path("report.txt");
            save_report(&desk.app, done.id, path.clone(), anonymous).unwrap();
            let text = fs::read_to_string(&path).unwrap();
            let line = "Titles and artwork stay in your vault.\n";
            assert_eq!(text.starts_with(line), is_first, "{target}: {text}");
        }
    }
}

/// A launcher writes its settings when it first starts, which can be after the second export.
#[test]
fn a_folder_that_was_just_exported_to_takes_the_next_export() {
    let desk = Desk::with_games();
    let mut seen = Vec::new();
    for target in formats::rules::all() {
        let card = desk.path(&target.id);
        fs::create_dir(&card).unwrap();
        let plan = plan_export(&desk.app, everything(&desk, &target.id, &target.id)).unwrap();
        // These first ask where their files will be on the device.
        if plan.blockers.iter().any(|blocker| matches!(blocker, Blocker::DeviceRoot { .. })) {
            continue;
        }
        is_done(&export(&desk, &target.id, &target.id));
        let place = inspect_destination(&desk.app, card).unwrap();
        assert_eq!(place.problem, None, "{}", target.id);
        if let Some(detected) = place.detected {
            assert_eq!(detected.product, target.product, "{}", target.id);
            seen.push(&*target.product);
        }
    }
    assert!(seen.contains(&"es-de") && seen.contains(&"retrodeck"), "{seen:?}");

    // ES-DE before version 3 kept its lists elsewhere, and the app can't write those.
    let old = desk.path("old");
    fixtures::write(&old, ".emulationstation/settings/es_settings.xml", b"");
    assert_eq!(inspect_destination(&desk.app, old).unwrap().problem, Some("unsupported"));
}
