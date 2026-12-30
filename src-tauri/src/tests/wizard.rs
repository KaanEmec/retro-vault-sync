//! The import wizard through its commands: the choices as the window sends them, the games,
//! matches and differences it shows, the pictures of the source, and Undo.

use super::shapes::check;
use super::*;
use crate::import::{
    ImportLimit, KindRule, Route, RuleForAll, plan_import, scan_source, start_import,
};
use crate::library::list_games;
use crate::pictures::answer;
use crate::report::report;
use crate::review::{
    import_games, import_matches, import_questions, undo_import, undo_import_preview,
};
use engine::import::ImportUndo;
use fixtures::Snapshot;
use formats::model::MediaType;
use serde_json::{json, to_value};

/// Every game of the vault by its title, with its kinds of media.
fn vault_games(desk: &Desk) -> Vec<(String, i64, Vec<MediaType>)> {
    let page = list_games(&desk.app, every_game(), 0, 100).unwrap();
    page.rows.into_iter().map(|row| (row.title, row.id, row.media)).collect()
}

fn game(desk: &Desk, title: &str) -> (i64, Vec<MediaType>) {
    let found = vault_games(desk).into_iter().find(|(name, _, _)| name.starts_with(title));
    let (_, id, media) = found.unwrap_or_else(|| panic!("no {title}"));
    (id, media)
}

/// Files of the vault's game folders.
fn game_files(desk: &Desk) -> Vec<PathBuf> {
    fn walk(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            match entry.path().is_dir() {
                true => walk(&entry.path(), found),
                false => found.push(entry.path()),
            }
        }
    }
    let mut found = Vec::new();
    walk(&desk.path("vault/roms"), &mut found);
    found.sort();
    found
}

fn run(desk: &Desk, plan: &ImportPlan, choices: ImportChoices) -> Operation {
    let started = start_import(&desk.app, plan.scan_id.clone(), choices).unwrap();
    let done = desk.finished(started.id);
    is_done(&done);
    done
}

#[test]
fn the_window_must_send_every_choice_and_nothing_else() {
    let desk = Desk::new();
    library(&desk.path("source"));
    let plan = desk.scan("source");
    let sent = to_value(&plan.choices).unwrap();
    // Nothing is left out because it is empty.
    for name in ["picked", "leftOut", "matched", "notSame", "answers", "rest", "limit", "kinds"] {
        assert!(sent.get(name).is_some(), "{name} is missing in {sent}");
    }
    assert!(serde_json::from_value::<ImportChoices>(sent.clone()).is_ok());

    let mut unknown = sent.clone();
    unknown["onlyNew"] = json!(true);
    let refused = serde_json::from_value::<ImportChoices>(unknown).unwrap_err();
    assert!(refused.to_string().contains("onlyNew"), "{refused}");
    let mut missing = sent.clone();
    missing.as_object_mut().unwrap().remove("notSame");
    assert!(serde_json::from_value::<ImportChoices>(missing).is_err());
    let mut in_a_group = sent;
    in_a_group["groups"][0]["hidden"] = json!(true);
    assert!(serde_json::from_value::<ImportChoices>(in_a_group).is_err());

    // A kind that doesn't exist, and a route that contradicts the games, are refused too.
    let per_kind = ImportChoices {
        rule: RuleForAll::PerKind,
        kinds: [("posters".to_string(), KindRule::Skip)].into(),
        ..plan.choices.clone()
    };
    let error = plan_import(&desk.app, plan.scan_id.clone(), per_kind).unwrap_err();
    assert!(error.message.contains("posters"), "{error:?}");
    let part = ImportChoices { route: Route::Part, ..plan.choices.clone() };
    assert!(plan_import(&desk.app, plan.scan_id, part).is_err());
}

#[test]
fn the_media_route_adds_no_game_and_copies_no_game_file() {
    let desk = Desk::with_games();
    let before = (vault_games(&desk).len(), game_files(&desk));
    let source = desk.path("second");
    library(&source);
    tree(
        &source,
        &[
            ("ROMs/gba/Comet (World).gba", &rom::gba(3)),
            ("ES-DE/downloaded_media/gba/covers/Kite (Europe).png", &png(60, 80, [5, 6, 7])),
        ],
    );
    let untouched = Snapshot::take(&source);
    let plan = desk.scan("second");
    assert_eq!(plan.new_games, 1, "Comet");
    let media = ImportChoices { route: Route::Media, ..plan.choices.clone() };
    let planned = plan_import(&desk.app, plan.scan_id.clone(), media.clone()).unwrap();
    assert_eq!((planned.new_games, planned.not_in_vault), (0, 1));

    let done = run(&desk, &planned, media);
    assert_eq!((vault_games(&desk).len(), game_files(&desk)), before, "no game, no game file");
    assert!(game(&desk, "Kite").1.contains(&MediaType::Cover), "the missing cover came");
    assert!(untouched.diff(&Snapshot::take(&source)).is_empty(), "the source is untouched");
    let report = report(&desk.app, done.id).unwrap();
    assert_eq!((report.games_added, report.games_updated), (0, 1));
}

#[test]
fn an_import_from_selected_games_touches_only_those() {
    let desk = Desk::with_games();
    let (orbit, kite) = (game(&desk, "Orbit"), game(&desk, "Kite"));
    let source = desk.path("second");
    library(&source);
    tree(
        &source,
        &[
            ("ES-DE/downloaded_media/gba/covers/Kite (Europe).png", &png(60, 80, [5, 6, 7])),
            ("ES-DE/downloaded_media/gba/marquees/Orbit (USA).png", &png(90, 30, [8, 9, 1])),
        ],
    );
    let plan = desk.scan("second");
    let limited = ImportChoices {
        route: Route::Media,
        limit: Some(ImportLimit::Games([orbit.0].into())),
        ..plan.choices.clone()
    };
    let planned = plan_import(&desk.app, plan.scan_id.clone(), limited.clone()).unwrap();
    run(&desk, &planned, limited);
    let now = game(&desk, "Orbit");
    assert_eq!(now.0, orbit.0);
    assert_eq!(now.1.len(), orbit.1.len() + 1, "the marquee came: {:?}", now.1);
    assert_eq!(game(&desk, "Kite"), kite, "Kite stays as it was");
}

#[test]
fn matches_differences_and_pictures_of_the_source_have_the_shapes_of_the_border() {
    let desk = Desk::with_games();
    let source = desk.path("second");
    library(&source);
    tree(
        &source,
        &[
            // The same cover file name with other pixels, and Orbit with another file.
            ("ES-DE/downloaded_media/gba/covers/Orbit (USA).png", &png(60, 80, [200, 1, 1])),
            ("ROMs/gba/Orbit (Europe).gba", &rom::gba(9)),
            ("ES-DE/downloaded_media/gba/covers/Orbit (Europe).png", &png(50, 70, [1, 200, 1])),
        ],
    );
    let plan = scan_source(&desk.app, request(&source)).unwrap();
    check("ImportPlan", &plan);
    check("PlannedList", &plan.lists[0]);
    let collection = import_games(&desk.app, plan.scan_id.clone()).unwrap();
    check("ImportCollection", &collection);
    check("ImportGame", &collection.games[0]);
    check("ImportList", &collection.lists[0]);

    let matches = import_matches(&desk.app, plan.scan_id.clone()).unwrap();
    let [found] = &matches[..] else { panic!("{matches:?}") };
    check("ImportMatch", found);
    check("MatchSide", &found.theirs);
    assert_eq!(
        (found.verdict, found.theirs.file.as_deref()),
        ("title_only", Some("Orbit (Europe).gba"))
    );
    let cover = found.theirs.cover.unwrap();
    let served = answer(&desk.app, &format!("source-{}-{cover}", plan.scan_id), None);
    assert_eq!((served.status, served.content_type), (200, "image/png"));
    for wrong in [format!("source-{}-999", plan.scan_id), format!("source-0-{cover}")] {
        assert_eq!(answer(&desk.app, &wrong, None).status, 404, "{wrong}");
    }

    let ask = ImportChoices { rule: RuleForAll::Ask, ..plan.choices.clone() };
    let planned = plan_import(&desk.app, plan.scan_id.clone(), ask.clone()).unwrap();
    assert!(planned.questions > 0 && planned.unanswered == planned.questions, "{planned:?}");
    let questions = import_questions(&desk.app, plan.scan_id.clone(), ask).unwrap();
    let question = questions.iter().find(|q| q.kind == "cover").expect("the other cover");
    check("ImportQuestion", question);
    check("CompareSide", &question.theirs);
    assert!(question.mine.picture.is_some());
    let picture = question.theirs.picture.unwrap();
    let served = answer(&desk.app, &format!("/source-{}-{picture}", plan.scan_id), None);
    assert_eq!(served.status, 200);
}

#[test]
fn not_the_same_is_remembered_for_those_two_files() {
    let desk = Desk::with_games();
    let before = vault_games(&desk);
    let source = desk.path("second");
    library(&source);
    tree(&source, &[("ROMs/gba/Orbit (Europe).gba", &rom::gba(9))]);
    let plan = desk.scan("second");
    let [found] = &import_matches(&desk.app, plan.scan_id.clone()).unwrap()[..] else { panic!() };
    let not_same = [(found.game.clone(), found.vault_game.id)].into();
    run(&desk, &plan, ImportChoices { not_same, ..plan.choices.clone() });
    assert_eq!(vault_games(&desk).len(), before.len() + 1, "Orbit (Europe) is a game of its own");

    // A new scan no longer suggests the two as one game.
    let again = desk.scan("second");
    assert!(import_matches(&desk.app, again.scan_id).unwrap().is_empty());
}

/// An import that only fills in a description moves no file, so no bin is needed.
#[test]
fn undo_takes_back_the_import_that_the_person_confirmed() {
    let desk = Desk::with_games();
    let source = desk.path("second");
    library(&source);
    let list = r#"<gameList><game><path>./Orbit (USA).gba</path><name>Orbit</name>
        <desc>Around a small moon.</desc></game></gameList>"#;
    tree(&source, &[("ES-DE/gamelists/gba/gamelist.xml", list.as_bytes())]);
    let plan = desk.scan("second");
    let media = ImportChoices { route: Route::Media, ..plan.choices.clone() };
    let planned = plan_import(&desk.app, plan.scan_id.clone(), media.clone()).unwrap();
    assert!(planned.filled_details > 0, "{planned:?}");
    let done = run(&desk, &planned, media);
    let finished = report(&desk.app, done.id).unwrap();
    assert_eq!((finished.games_updated, finished.undo), (1, Some("possible")));

    let preview = undo_import_preview(&desk.app, done.id).unwrap();
    check("UndoImportPreview", &preview);
    assert_eq!((preview.games_added, preview.games_changed), (0, 1));
    let stale = ImportUndo { operation: done.id + 1, ..preview.clone() };
    assert!(undo_import(&desk.app, stale).is_err(), "only what the person saw");
    undo_import(&desk.app, preview).unwrap();
    assert_eq!(report(&desk.app, done.id).unwrap().undo, Some("undone"));
    assert!(undo_import_preview(&desk.app, done.id).is_err());
}
