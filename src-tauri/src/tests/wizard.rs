//! The import wizard through its commands: the choices as the window sends them, the games,
//! matches and differences it shows, the pictures of the source, and Undo.

use super::shapes::check;
use super::*;
use crate::import::{
    CompareAnswer, ImportLimit, ImportPlan, KindRule, Route, RuleForAll, plan_import, scan_source,
    start_import,
};
use crate::library::list_games;
use crate::pictures::answer;
use crate::report::report;
use crate::review::{
    ImportCollection, import_games, import_matches, import_questions, undo_import,
    undo_import_preview,
};
use engine::import::ImportUndo;
use engine::import::plan::GroupChoice;
use engine::import::selection::Status;
use fixtures::Snapshot;
use formats::model::{Field, MediaType};
use serde_json::{json, to_value};
use std::collections::BTreeMap;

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
    #[rustfmt::skip]
    let names = [
        "picked", "leftOut", "matched", "notSame", "answers", "rest", "limit", "kinds", "artwork",
        "keepUnmatched",
    ];
    for name in names {
        assert!(sent.get(name).is_some(), "{name} is missing in {sent}");
    }
    assert!(serde_json::from_value::<ImportChoices>(sent.clone()).is_ok());

    let mut unknown = sent.clone();
    unknown["onlyNew"] = json!(true);
    let refused = serde_json::from_value::<ImportChoices>(unknown).unwrap_err();
    assert!(refused.to_string().contains("onlyNew"), "{refused}");
    // Also one that may be `null`.
    for name in ["notSame", "limit", "picked", "newVaultPath"] {
        let mut missing = sent.clone();
        missing.as_object_mut().unwrap().remove(name);
        let refused = serde_json::from_value::<ImportChoices>(missing).unwrap_err();
        assert!(refused.to_string().contains(name), "{refused}");
    }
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
fn numbered_artwork_waits_for_an_answer_and_the_next_scan_knows_it() {
    let desk = Desk::with_games();
    let gba = "Nintendo Game Boy Advance";
    let list = "<menu><game name=\"Moss\"><description>Moss</description></game></menu>";
    tree(
        &desk.path("HyperSpin"),
        &[
            ("HyperSpin.exe", b""),
            ("Databases/Main Menu/Main Menu.xml", b"<menu></menu>"),
            (&format!("Databases/{gba}/{gba}.xml"), list.as_bytes()),
            (&format!("Roms/{gba}/Moss.gba"), &rom::gba(31)),
            (&format!("Media/{gba}/Images/Artwork2/Moss.png"), &png(80, 60, [5, 6, 7])),
        ],
    );
    let plan = desk.scan("HyperSpin");
    assert_eq!(plan.blockers, ["question"]);
    assert_eq!(plan.artwork[0].examples[0].game, "Moss");
    let artwork = [(plan.artwork[0].id.clone(), formats::model::MediaType::PhysicalMedia)].into();
    let choices = ImportChoices { artwork, ..plan.choices.clone() };
    assert!(
        plan_import(&desk.app, plan.scan_id.clone(), choices.clone()).unwrap().blockers.is_empty()
    );
    run(&desk, &plan, choices.clone());
    assert_eq!(desk.scan("HyperSpin").choices.artwork, choices.artwork);
}

#[test]
fn artwork_of_missing_games_waits_for_a_yes_and_the_next_scan_knows_it() {
    let desk = Desk::with_games();
    tree(
        &desk.path("Shelf"),
        &[("nes/Reef.nes", &rom::gba(41)), ("nes/media/covers/Comet.png", &png(80, 60, [5, 6, 7]))],
    );
    let plan = desk.scan("Shelf");
    assert_eq!((plan.unmatched.files, plan.media.len(), plan.blockers.len()), (1, 0, 0));
    let first = run(&desk, &plan, plan.choices.clone());
    let about = report(&desk.app, first.id).unwrap();
    assert_eq!((about.artwork_left_out, about.later), (1, 0));
    let choices = ImportChoices { keep_unmatched: true, ..plan.choices.clone() };
    let second = run(&desk, &plan, choices);
    let about = report(&desk.app, second.id).unwrap();
    assert_eq!((about.artwork_left_out, about.later), (0, 1));
    assert!(desk.scan("Shelf").choices.keep_unmatched);

    // Pictures alone can come too, for games that come later.
    tree(&desk.path("Pictures"), &[("nes/covers/Tide.png", &png(80, 60, [7, 6, 5]))]);
    let plan = desk.scan("Pictures");
    assert_eq!((plan.unmatched.files, &plan.blockers[..]), (1, &["nothing_new".to_string()][..]));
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
    let collection =
        import_games(&desk.app, plan.scan_id.clone(), plan.choices.groups.clone()).unwrap();
    check("ImportCollection", &collection);
    check("ImportGame", &collection.games[0]);
    check("ImportList", &collection.lists[0]);

    let matches =
        import_matches(&desk.app, plan.scan_id.clone(), plan.choices.groups.clone()).unwrap();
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
    let covers = |plan: &ImportPlan| {
        let covers = &plan.kinds.iter().find(|one| one.kind == "cover").unwrap().count;
        (covers.differ, covers.planned, covers.questions, covers.unanswered)
    };
    assert_eq!(covers(&planned), (1, 1, 1, 1), "the new Orbit brings its own, the other waits");
    let asked: usize = planned.kinds.iter().map(|one| one.count.unanswered).sum();
    assert_eq!(asked, planned.unanswered);
    let rest = [("cover".to_string(), CompareAnswer::Both)].into();
    let both = ImportChoices { rest, ..ask.clone() };
    let both = plan_import(&desk.app, plan.scan_id.clone(), both).unwrap();
    assert_eq!(covers(&both), (1, 2, 1, 0));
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
    let [found] =
        &import_matches(&desk.app, plan.scan_id.clone(), plan.choices.groups.clone()).unwrap()[..]
    else {
        panic!()
    };
    let not_same = [(found.game.clone(), found.vault_game.id)].into();
    run(&desk, &plan, ImportChoices { not_same, ..plan.choices.clone() });
    assert_eq!(vault_games(&desk).len(), before.len() + 1, "Orbit (Europe) is a game of its own");

    // A new scan no longer suggests the two as one game.
    let again = desk.scan("second");
    assert!(import_matches(&desk.app, again.scan_id, again.choices.groups).unwrap().is_empty());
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

/// Stands for the background reading that hasn't stored the checksums of the vault's file yet.
fn forget_checksums(desk: &Desk, game: i64) -> impl FnOnce() {
    let id = desk
        .app
        .read(|vault| {
            let release = vault.catalog.releases(&[game])?.remove(0);
            Ok(release.parts.iter().find_map(|part| part.file.as_ref()).unwrap().id)
        })
        .unwrap();
    // The background reading may not have begun when the import counted as finished.
    desk.wait(|| {
        desk.app.read(|vault| Ok(vault.catalog.hashes(&[id])?.contains_key(&id))).unwrap()
    });
    let (file, hashes) = desk
        .app
        .read(|vault| {
            let file = vault.catalog.files(&[id])?.remove(0);
            let hashes = vault.catalog.hashes(&[id])?.remove(&id).unwrap();
            vault.catalog.set_content(id, file.size, file.mtime, &"0".repeat(64))?;
            Ok((file, hashes))
        })
        .unwrap();
    let app = desk.app.clone();
    move || {
        let sha256 = file.sha256.clone().unwrap();
        app.read(|vault| {
            vault.catalog.set_content(file.id, file.size, file.mtime, &sha256)?;
            Ok(vault.catalog.set_hashes(file.id, &hashes)?)
        })
        .unwrap();
        app.library_changed();
    }
}

#[test]
fn an_import_brings_only_what_check_matches_showed_also_once_the_checksums_are_known() {
    let desk = Desk::new();
    let hopper = rom::snes(1, false);
    library(&desk.path("source"));
    tree(&desk.path("source"), &[("ROMs/snes/Star Hopper (USA).sfc", &hopper)]);
    desk.import("source", Some("vault"));
    let star = game(&desk, "Star Hopper").0;
    let learn = forget_checksums(&desk, star);

    // A list without the file, with the checksum of the vault's file.
    let second = desk.path("second");
    library(&second);
    let list = format!(
        "<gameList><game><path>./Star Hopper (Europe).sfc</path><name>Star Hopper</name>\
         <desc>Hops between stars.</desc><developer>Hop Soft</developer>\
         <crc32>{:08X}</crc32></game></gameList>",
        crc32fast::hash(&hopper)
    );
    let lamp = rom::snes(5, false);
    let files =
        [("ES-DE/gamelists/snes/gamelist.xml", list.as_bytes()), ("ROMs/snes/Lamp.sfc", &lamp)];
    tree(&second, &files);
    let plan = desk.scan("second");
    let groups = plan.choices.groups.clone();
    let matches = import_matches(&desk.app, plan.scan_id.clone(), groups).unwrap();
    let found = matches.iter().find(|found| found.vault_game.id == star);
    let rows = import_games(&desk.app, plan.scan_id.clone(), plan.choices.groups.clone()).unwrap();
    let found = found.unwrap_or_else(|| panic!("{matches:?} {:?}", rows.games));
    assert_ne!(found.verdict, "same_file", "{found:?}");

    // Meanwhile the background reading stored them: now it is the very same file.
    learn();
    let matched = [(found.game.clone(), star)].into();
    let choices = ImportChoices { route: Route::Media, matched, ..plan.choices.clone() };
    let planned = plan_import(&desk.app, plan.scan_id.clone(), choices.clone()).unwrap();
    assert_eq!(planned.filled_details, 1, "the description, as for another edition");
    let done = run(&desk, &planned, choices);
    assert_eq!(report(&desk.app, done.id).unwrap().filled_details, 1);
    let release = desk.app.read(|vault| Ok(vault.catalog.releases(&[star])?.remove(0))).unwrap();
    assert_eq!(release.shown(Field::Description), Some("Hops between stars."));
    assert_eq!(release.shown(Field::Developer), None, "the summary didn't show it");
}

#[test]
fn games_and_matches_follow_the_system_that_the_person_gives_a_folder() {
    let desk = Desk::with_games();
    let kite = game(&desk, "Kite").0;
    let source = desk.path("second");
    layout_a(&source);
    tree(
        &source,
        &[
            // A folder that names no system, and the vault's Kite in the wrong one.
            ("ROMs/unsorted/Orbit (Europe).gba", &rom::gba(9)),
            ("ROMs/gb/Kite (Europe).gba", &rom::gba(2)),
        ],
    );
    let plan = desk.scan("second");
    let id = plan.scan_id.clone();
    let status = |collection: &ImportCollection, name: &str| {
        let row = collection.games.iter().find(|row| row.file.starts_with(name)).unwrap();
        (row.status, row.vault_game)
    };
    // As long as the folder has no system.
    let mut unknown = plan.choices.groups.clone();
    let is_unsorted = |group: &&mut GroupChoice| group.id.starts_with("unsorted");
    unknown.iter_mut().filter(is_unsorted).for_each(|group| group.system = None);
    let before = import_games(&desk.app, id.clone(), unknown.clone()).unwrap();
    assert_eq!(status(&before, "Kite"), (Status::New, None));
    let matches = import_matches(&desk.app, id.clone(), unknown.clone()).unwrap();
    let [found] = &matches[..] else { panic!("{matches:?}") };
    assert_eq!((found.game.as_str(), found.verdict), ("gb/Kite (Europe).gba", "other_system"));

    // The answer for the unknown folder, and Change system for the other one.
    let mut groups = unknown;
    for group in &mut groups {
        if group.id.starts_with("unsorted") || group.id == "gb" {
            (group.system, group.included) = (Some("gba".into()), true);
        }
    }
    let after = import_games(&desk.app, id.clone(), groups.clone()).unwrap();
    assert_eq!(status(&after, "Kite"), (Status::InVault, Some(kite)));
    assert_eq!(status(&after, "Orbit").0, Status::Familiar);
    let matches = import_matches(&desk.app, id.clone(), groups.clone()).unwrap();
    let [found] = &matches[..] else { panic!("{matches:?}") };
    assert_eq!((found.vault_game.title.as_str(), found.verdict), ("Orbit", "title_only"));

    let choices = ImportChoices { groups, ..plan.choices.clone() };
    let planned = plan_import(&desk.app, id, choices.clone()).unwrap();
    assert!(planned.blockers.is_empty(), "{:?}", planned.blockers);
    let before = vault_games(&desk).len();
    let done = run(&desk, &planned, choices);
    assert_eq!(report(&desk.app, done.id).unwrap().games_added, planned.new_games);
    assert_eq!(vault_games(&desk).len(), before + planned.new_games);
    assert_eq!(planned.new_games, 1, "Orbit (Europe), and Kite only once");
}

#[test]
fn not_the_same_is_remembered_only_for_a_match_that_was_shown_and_an_import_that_began() {
    let desk = Desk::with_games();
    let (orbit, kite) = (game(&desk, "Orbit").0, game(&desk, "Kite").0);
    let source = desk.path("second");
    library(&source);
    tree(&source, &[("ROMs/gba/Orbit (Europe).gba", &rom::gba(9))]);
    let plan = desk.scan("second");
    let start = |not_same: BTreeMap<String, i64>, matched: BTreeMap<String, i64>| {
        let choices = ImportChoices { not_same, matched, ..plan.choices.clone() };
        start_import(&desk.app, plan.scan_id.clone(), choices)
    };
    let key = plan_import(&desk.app, plan.scan_id.clone(), plan.choices.clone()).unwrap();
    assert!(key.blockers.is_empty());
    let orbit_key = || {
        let groups = plan.choices.groups.clone();
        let matches = import_matches(&desk.app, plan.scan_id.clone(), groups).unwrap();
        matches[0].game.clone()
    };
    // Before Check matches there is nothing to answer.
    let collection =
        import_games(&desk.app, plan.scan_id.clone(), plan.choices.groups.clone()).unwrap();
    let europe = collection.games.iter().find(|row| row.file.contains("Europe")).unwrap();
    let error = start([(europe.id.clone(), orbit)].into(), BTreeMap::new()).unwrap_err();
    assert!(error.message.contains("Check matches"), "{error:?}");

    let game = orbit_key();
    let both = [(game.clone(), orbit)];
    assert!(start(both.clone().into(), both.into()).is_err(), "the same and not the same");
    assert!(start([(game.clone(), kite)].into(), BTreeMap::new()).is_err(), "not shown together");

    // An import that can't begin, because the source is gone, remembers nothing.
    std::fs::rename(&source, desk.path("away")).unwrap();
    assert!(start([(game.clone(), orbit)].into(), BTreeMap::new()).is_err());
    std::fs::rename(desk.path("away"), &source).unwrap();
    let again = desk.scan("second");
    let groups = again.choices.groups;
    assert_eq!(import_matches(&desk.app, again.scan_id, groups).unwrap().len(), 1);
}

#[test]
fn only_pictures_inside_the_folders_of_the_scan_are_served() {
    let desk = Desk::new();
    let source = desk.path("source");
    library(&source);
    let outside = desk.path("outside");
    tree(&outside, &[("Kite (Europe).png", &png(60, 80, [9, 9, 9]))]);
    let covers = source.join("ES-DE/downloaded_media/gba/covers");
    tree(&covers, &[("Kite (Europe).png", b"<!doctype html><script></script>")]);
    let titles = source.join("ES-DE/downloaded_media/gba/titlescreens");
    fixtures::link(&outside, &titles);
    let plan = desk.scan("source");
    let scan = crate::import::scan(&desk.app, &plan.scan_id).unwrap();
    let at = |path: PathBuf| {
        let found = scan.pictures.iter().position(|picture| *picture == path);
        let index = found.unwrap_or_else(|| panic!("{path:?} in {:?}", scan.pictures));
        answer(&desk.app, &format!("source-{}-{index}", plan.scan_id), None).status
    };
    assert_eq!(at(covers.join("Orbit (USA).png")), 200);
    assert_eq!(at(covers.join("Kite (Europe).png")), 404, "not a picture");
    assert_eq!(at(titles.join("Kite (Europe).png")), 404, "a link to outside the source");
}

/// The vault's Orbit, and the key of Orbit (Europe) as Check matches showed it with it.
fn orbit_shown(desk: &Desk) -> (ImportPlan, String, i64) {
    let orbit = game(desk, "Orbit").0;
    let source = desk.path("second");
    library(&source);
    tree(&source, &[("ROMs/gba/Orbit (Europe).gba", &rom::gba(9))]);
    let plan = desk.scan("second");
    let groups = plan.choices.groups.clone();
    let matches = import_matches(&desk.app, plan.scan_id.clone(), groups).unwrap();
    let found = matches.iter().find(|found| found.vault_game.id == orbit).unwrap();
    let key = found.game.clone();
    (plan, key, orbit)
}

fn refused_to_check_again(started: crate::error::Result<Operation>) {
    let error = started.map(|operation| operation.id).unwrap_err();
    assert!(error.message.contains("Check matches again"), "{error:?}");
}

#[test]
fn answers_about_a_game_that_left_the_vault_since_check_matches_are_refused() {
    let desk = Desk::with_games();
    let (plan, key, orbit) = orbit_shown(&desk);
    let mut vault = desk.app.vault().unwrap();
    vault.bin = fixtures::bin;
    engine::manage::remove(&vault, &[orbit]).unwrap();
    desk.app.library_changed();
    let before = crate::operations::operations(&desk.app).unwrap().len();
    let answer: BTreeMap<String, i64> = [(key, orbit)].into();
    let not_same = ImportChoices { not_same: answer.clone(), ..plan.choices.clone() };
    refused_to_check_again(start_import(&desk.app, plan.scan_id.clone(), not_same));
    let matched = ImportChoices { matched: answer, ..plan.choices.clone() };
    refused_to_check_again(start_import(&desk.app, plan.scan_id.clone(), matched));
    assert_eq!(crate::operations::operations(&desk.app).unwrap().len(), before);
    // Nothing is stuck: the import without the answers goes ahead.
    run(&desk, &plan, plan.choices.clone());
}

#[test]
fn answers_about_the_open_vault_dont_go_into_a_new_one() {
    let desk = Desk::with_games();
    let (plan, key, orbit) = orbit_shown(&desk);
    let fresh = Some(desk.path("fresh"));
    let answer: BTreeMap<String, i64> = [(key, orbit)].into();
    for (not_same, matched) in [(answer.clone(), BTreeMap::new()), (BTreeMap::new(), answer)] {
        let new_vault_path = fresh.clone();
        let choices = ImportChoices { not_same, matched, new_vault_path, ..plan.choices.clone() };
        refused_to_check_again(start_import(&desk.app, plan.scan_id.clone(), choices));
        assert!(!desk.path("fresh").exists(), "no vault folder is made");
    }
    let choices = ImportChoices { new_vault_path: fresh, ..plan.choices.clone() };
    run(&desk, &plan, choices);
}

#[test]
fn answers_about_one_vault_dont_go_into_another_that_opened_since() {
    let desk = Desk::new();
    library(&desk.path("source"));
    // Two vaults with the same games, and so the same numbers for them.
    desk.import("source", Some("other"));
    desk.import("source", Some("vault"));
    let (plan, key, orbit) = orbit_shown(&desk);
    crate::vault::open_vault(&desk.app, desk.path("other")).unwrap();
    assert_eq!(game(&desk, "Orbit").0, orbit);
    let not_same = ImportChoices { not_same: [(key, orbit)].into(), ..plan.choices.clone() };
    refused_to_check_again(start_import(&desk.app, plan.scan_id.clone(), not_same));
    let again = desk.scan("second");
    let groups = again.choices.groups;
    assert_eq!(import_matches(&desk.app, again.scan_id, groups).unwrap().len(), 1);
}

#[test]
fn a_match_counts_only_as_check_matches_showed_it() {
    let desk = Desk::with_games();
    let (plan, key, _) = orbit_shown(&desk);
    let kite = game(&desk, "Kite").0;
    let collection =
        import_games(&desk.app, plan.scan_id.clone(), plan.choices.groups.clone()).unwrap();
    let usa = collection.games.iter().find(|row| row.file.contains("Orbit (USA)")).unwrap();
    for matched in [[(usa.id.clone(), kite)].into(), [(key, kite)].into()] {
        let choices = ImportChoices { matched, ..plan.choices.clone() };
        let error = start_import(&desk.app, plan.scan_id.clone(), choices).unwrap_err();
        assert!(error.message.contains("Check matches again"), "{error:?}");
    }
}

#[test]
fn a_new_vault_is_made_only_for_an_import_that_can_begin() {
    let desk = Desk::with_games();
    let source = desk.path("second");
    library(&source);
    let plan = desk.scan("second");
    std::fs::rename(&source, desk.path("away")).unwrap();
    let choices = ImportChoices { new_vault_path: Some(desk.path("fresh")), ..plan.choices };
    let error = start_import(&desk.app, plan.scan_id, choices).unwrap_err();
    assert_eq!(error.kind, "source_unreadable", "{error:?}");
    assert!(!desk.path("fresh").exists());
    assert_eq!(desk.app.vault().unwrap().root(), desk.path("vault"), "the vault stays open");
}

/// Check matches that ends after another vault opened stores what it found for the vault before.
#[test]
fn matches_found_for_a_vault_that_closed_meanwhile_dont_count() {
    let desk = Desk::new();
    library(&desk.path("source"));
    desk.import("source", Some("other"));
    desk.import("source", Some("vault"));
    let (plan, key, orbit) = orbit_shown(&desk);
    let scan = crate::import::scan(&desk.app, &plan.scan_id).unwrap();
    let found = lock(&scan.candidates).clone();
    crate::vault::open_vault(&desk.app, desk.path("other")).unwrap();
    // The late store of the Check matches that began with the vault before.
    *lock(&scan.candidates) = found;
    assert_eq!(game(&desk, "Orbit").0, orbit);
    let not_same = ImportChoices { not_same: [(key, orbit)].into(), ..plan.choices.clone() };
    refused_to_check_again(start_import(&desk.app, plan.scan_id.clone(), not_same));
}

const LAUNCHBOX_GAMES: &str = r#"<?xml version="1.0" standalone="yes"?>
<LaunchBox>
  <Game><ID>a1</ID><Title>Star Hopper</Title><Platform>My SNES</Platform>
    <ApplicationPath>E:\Games\Star Hopper (USA).sfc</ApplicationPath><Favorite>true</Favorite></Game>
  <Game><ID>a2</ID><Title>Comet Run</Title><Platform>My SNES</Platform>
    <ApplicationPath>e:\Games\Comet (USA).sfc</ApplicationPath></Game>
</LaunchBox>"#;

/// LaunchBox on a drive copied from Windows: its games on a drive E that isn't here.
#[test]
fn launchbox_asks_once_for_a_drive_and_brings_its_titles_and_favourites() {
    let desk = Desk::new();
    let drive = desk.path("drive");
    let platforms = "<LaunchBox><Platform><Name>My SNES</Name>\
                     <ScrapeAs>Super Nintendo Entertainment System</ScrapeAs></Platform></LaunchBox>";
    tree(
        &drive,
        &[
            ("LaunchBox/Data/Platforms.xml", platforms.as_bytes()),
            ("LaunchBox/Data/Platforms/My SNES.xml", LAUNCHBOX_GAMES.as_bytes()),
            ("Games/Star Hopper (USA).sfc", &rom::snes(1, false)),
            ("Games/Comet (USA).sfc", &rom::snes(2, false)),
        ],
    );
    let before = Snapshot::take(&drive);
    let chosen = drive.join("LaunchBox");
    let error = scan_source(&desk.app, request(&chosen)).unwrap_err();
    assert_eq!(error.kind, "source_folder_missing");
    let question = error.folder.unwrap();
    assert_eq!((question.holds, question.configured.as_str()), ("games", "E:\\"));
    assert_eq!(question.games, Some(2));
    assert_eq!(question.suggestion, Some(drive.clone()));

    let folders = [(question.configured, drive.clone())].into_iter().collect();
    let plan = scan_source(&desk.app, ScanRequest { folders, ..request(&chosen) }).unwrap();
    assert_eq!((plan.source.support, plan.new_games), ("full", 2));
    let systems: Vec<Option<&str>> =
        plan.groups.iter().map(|g| g.group.system.as_deref()).collect();
    assert_eq!(systems, [Some("snes")]);
    let choices = ImportChoices { new_vault_path: Some(desk.path("vault")), ..plan.choices };
    let started = start_import(&desk.app, plan.scan_id, choices).unwrap();
    desk.finished(started.id);
    let mut titles: Vec<String> = vault_games(&desk).into_iter().map(|(title, ..)| title).collect();
    titles.sort();
    assert_eq!(titles, ["Comet Run", "Star Hopper"]);
    let favourites = list_games(&desk.app, GameQuery { favorites: true, ..every_game() }, 0, 10);
    let favourites: Vec<String> =
        favourites.unwrap().rows.into_iter().map(|row| row.title).collect();
    assert_eq!(favourites, ["Star Hopper"]);
    assert!(before.diff(&Snapshot::take(&drive)).is_empty(), "the source is unchanged");
}

/// Every step of the wizard for a library whose other games are on a drive that is away: the
/// question, the systems, the summary, the copy, its report, and a second look at the source.
#[test]
fn launchbox_comes_in_without_the_games_of_a_drive_that_is_away() {
    let desk = Desk::new();
    let chosen = desk.path("LaunchBox");
    let disc = |number: u32, name: &str| {
        format!(
            "<AdditionalApplication><GameID>b1</GameID><ApplicationPath>Games\\Quest {name}.sfc\
             </ApplicationPath><UseEmulator>true</UseEmulator><Disc>{number}</Disc>\
             </AdditionalApplication>"
        )
    };
    let own = [
        "<Game><ID>b1</ID><Title>Quest</Title><Platform>My SNES</Platform><StarRating>5</StarRating>\
         <ApplicationPath>Games\\Quest one.sfc</ApplicationPath></Game>",
        &disc(1, "one"),
        &disc(2, "two"),
        "</LaunchBox>",
    ];
    let list = LAUNCHBOX_GAMES.replace("</LaunchBox>", &own.concat());
    let platforms = "<LaunchBox><Platform><Name>My SNES</Name>\
                     <ScrapeAs>Super Nintendo Entertainment System</ScrapeAs></Platform></LaunchBox>";
    let playlist = "<LaunchBox><Playlist><Name>Best</Name></Playlist>\
                    <PlaylistGame><GameId>b1</GameId><GameTitle>Quest</GameTitle></PlaylistGame>\
                    <PlaylistGame><GameId>a2</GameId><GameTitle>Comet</GameTitle></PlaylistGame>\
                    </LaunchBox>";
    tree(
        &chosen,
        &[
            ("Data/Platforms.xml", platforms.as_bytes()),
            ("Data/Platforms/My SNES.xml", list.as_bytes()),
            ("Data/Playlists/Best.xml", playlist.as_bytes()),
            ("Games/Quest one.sfc", &rom::snes(1, false)),
            ("Games/Quest two.sfc", &rom::snes(2, false)),
            ("Images/My SNES/Box - Front/Japan/Quest-01.png", &png(60, 80, [9, 9, 9])),
        ],
    );
    let before = Snapshot::take(&chosen);
    let question = scan_source(&desk.app, request(&chosen)).unwrap_err().folder.unwrap();
    assert_eq!((question.holds, question.games, question.suggestion), ("games", Some(2), None));

    let folders: BTreeMap<_, _> = [(question.configured, PathBuf::new())].into();
    let without = || ScanRequest { folders: folders.clone(), ..request(&chosen) };
    let plan = scan_source(&desk.app, without()).unwrap();
    assert_eq!((plan.new_games, plan.blockers.len()), (1, 1), "only the vault is missing");
    let collection =
        import_games(&desk.app, plan.scan_id.clone(), plan.choices.groups.clone()).unwrap();
    let lists: Vec<(&str, usize)> =
        collection.lists.iter().map(|list| (list.name.as_str(), list.games.len())).collect();
    assert_eq!(lists, [("Best", 1)]);

    let choices = ImportChoices { new_vault_path: Some(desk.path("vault")), ..plan.choices };
    let started = start_import(&desk.app, plan.scan_id, choices).unwrap();
    let done = desk.finished(started.id);
    assert_eq!(done.state, OperationState::Done, "{done:?}");
    assert_eq!(game(&desk, "Quest").1, [MediaType::Cover]);
    assert_eq!((vault_games(&desk).len(), game_files(&desk).len()), (1, 2));
    let report = report(&desk.app, started.id).unwrap();
    let text = format!("{report:?}");
    assert!(text.contains("Star Hopper") && text.contains("which was left out"), "{text}");
    assert!(before.diff(&Snapshot::take(&chosen)).is_empty(), "the source is unchanged");

    // The same source again has nothing new, and the answer is still needed.
    assert!(scan_source(&desk.app, request(&chosen)).unwrap_err().folder.is_some());
    assert_eq!(scan_source(&desk.app, without()).unwrap().new_games, 0);
}
