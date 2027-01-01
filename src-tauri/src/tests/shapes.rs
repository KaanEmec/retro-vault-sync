//! What Rust sends has the names that `src/lib/types.ts` lists, no more and no fewer.

use super::*;
use crate::arcade::ArcadeList;
use crate::attention::{Answer, answer_questions, attention, check_files};
use crate::database::{credits, game_database};
use crate::destinations::{drives, export_targets, inspect_destination};
use crate::details::{KnownValue, Recognised, game_details};
use crate::export::covers::ChosenCover;
use crate::export::{
    ExportRequest, ExportSwitch, MissingGame, NotKnown, export_folders, export_total, plan_export,
    plan_update, planned_files,
};
use crate::library::{library_summary, list_games, removal_preview};
use crate::report::report;
use crate::system_files::{system_file_details, system_files};
use crate::vault::{open_last_vault, vault_storage};
use engine::catalog::operations::{StopReason, Stopped};
use engine::export::destinations::remember_export;
use engine::import::plan::{ArtworkExample, PlannedArtwork};
use serde::Serialize;
use serde_json::to_value;
use std::collections::BTreeSet;

const TYPES: &str = include_str!("../../../src/lib/types.ts");

/// Names of an interface with those it extends: `(needed, optional)`.
fn names(interface: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let start = [
        format!("export interface {interface} {{"),
        format!("export interface {interface} extends "),
    ];
    let at = start.iter().find_map(|start| TYPES.find(start.as_str())).expect(interface);
    let (head, rest) = TYPES[at..].split_once('{').unwrap();
    let (mut needed, mut optional) = match head.split_once(" extends ") {
        Some((_, parent)) => names(parent.trim()),
        None => Default::default(),
    };
    for line in rest.split("\n}").next().unwrap().lines() {
        // Two spaces and no more: the shape itself and not one inside it.
        let Some(line) = line.strip_prefix("  ") else { continue };
        let Some((name, _)) = line.split_once(':') else { continue };
        if name.chars().all(char::is_alphanumeric) {
            needed.insert(name.into());
        } else if let Some(name) = name.strip_suffix('?')
            && name.chars().all(char::is_alphanumeric)
        {
            optional.insert(name.into());
        }
    }
    (needed, optional)
}

pub fn check(interface: &str, value: &impl Serialize) {
    let value = to_value(value).unwrap();
    let sent: BTreeSet<String> = value.as_object().expect(interface).keys().cloned().collect();
    let (needed, optional) = names(interface);
    let missing: Vec<_> = needed.difference(&sent).collect();
    let unknown: Vec<_> =
        sent.iter().filter(|name| !needed.contains(*name) && !optional.contains(*name)).collect();
    assert!(missing.is_empty() && unknown.is_empty(), "{interface}: {missing:?} {unknown:?}");
}

#[test]
fn an_import_sends_the_shapes_of_the_border() {
    let desk = Desk::new();
    library(&desk.path("source"));
    let plan = desk.scan("source");
    check("ImportPlan", &plan);
    check("ImportSource", &plan.source);
    check("ImportChoices", &plan.choices);
    check("ImportGroup", &plan.groups[0]);
    check("ImportGroupChoice", &plan.choices.groups[0]);
    check("MediaTotal", &plan.media[0]);
    check("KindPlan", &plan.kinds[0]);
    let operation = desk.import("source", Some("vault"));
    check("Operation", &operation);
    check("Operation", &desk.events("operation")[0]);
    let progress = desk.events("task-progress");
    check("TaskProgress", &progress[0]);
    assert!(progress.iter().any(|now| now["systems"] == 2 && now["games"] == 3), "{progress:?}");
    check("Report", &report(&desk.app, operation.id).unwrap());
    let state = to_value(open_last_vault(&desk.app).unwrap()).unwrap();
    assert_eq!(state["state"], "open");
    check("Vault", &state["vault"]);
    check("VaultStorage", &vault_storage(&desk.app).unwrap());
}

#[test]
fn the_library_sends_the_shapes_of_the_border() {
    let desk = Desk::with_games();
    let app = &desk.app;
    let rule = GameQuery { favorites: true, ..every_game() };
    crate::game_lists::new_game_list(app, "Best".into(), Some(rule), Vec::new()).unwrap();
    let summary = library_summary(app).unwrap();
    check("LibrarySummary", &summary);
    check("GameList", &summary.game_lists[0]);
    check("ListRule", summary.game_lists[0].rule.as_ref().unwrap());
    check("SystemCount", &summary.systems[0]);
    let page = list_games(app, every_game(), 0, 10).unwrap();
    check("GamePage", &page);
    check("GameRow", &page.rows[0]);
    let orbit = page.rows.iter().find(|row| row.title.starts_with("Orbit")).unwrap();
    let details = game_details(app, orbit.id).unwrap();
    check("GameDetails", &details);
    check("FieldValue", &details.fields[0]);
    check("GameFile", &details.files[0]);
    check("MediaFile", &details.media[0]);
    check("RemovalPreview", &removal_preview(app, vec![orbit.id]).unwrap());
    check("CheckResult", &check_files(app, false).unwrap());
    check("Attention", &attention(app, false).unwrap());
    check("GameDatabase", &game_database(app).unwrap());
    check("Credit", &credits(app).unwrap()[0]);
    assert!(answer_questions(app, Vec::new(), Answer::Ignore, None).is_ok());
}

#[test]
fn an_export_sends_the_shapes_of_the_border() {
    let desk = Desk::with_games();
    let app = &desk.app;
    std::fs::create_dir(desk.path("card")).unwrap();
    check("Drive", &drives(app).unwrap()[0]);
    check("ExportTarget", &export_targets(app).unwrap()[0]);
    check("Destination", &inspect_destination(app, desk.path("card")).unwrap());
    let folders = export_folders(app, "es-de-linux".into(), desk.path("card"), None).unwrap();
    check("ExportFolder", &folders[0]);
    let list = app.vault().unwrap().catalog.new_list("Weekend", None).unwrap();
    let request = ExportRequest {
        game_lists: vec![list],
        ..copying::everything(&desk, "es-de-linux", "card")
    };
    let plan = plan_export(app, request).unwrap();
    check("ExportPlan", &plan);
    check("ExportList", &plan.game_lists[0]);
    check("ExportDrive", &plan.drives[0]);
    check("ExportTotal", &export_total(app, plan.request.clone()).unwrap());
    check("ExportRequest", &plan.request);
    check("ExportSystem", &plan.systems[0]);
    check("ExportMedia", &plan.media[0]);
    let files = planned_files(app, plan.id, engine::export::State::New, 0, 1).unwrap();
    check("PlannedFile", &files.rows[0]);
    let done = copying::export(&desk, "es-de-linux", "card");
    check("Operation", &done);
    let done = report(app, done.id).unwrap();
    check("Report", &done);
    check("ExportRequest", done.request.as_ref().unwrap());

    // Remembered, and with one game no longer chosen, the card gets an update.
    let vault = app.vault().unwrap();
    let destination = remember_export(&vault, done.operation.id, "Card").unwrap();
    let mut choice = vault.catalog.destination(destination).unwrap().choice;
    let games = list_games(app, every_game(), 0, 100).unwrap().rows;
    choice.removed.push(games.iter().find(|row| row.title.starts_with("Orbit")).unwrap().id);
    vault.catalog.set_choice(destination, &choice).unwrap();
    let plan = plan_update(app, destination).unwrap();
    check("ExportPlan", &plan);
    check("ExportRequest", &plan.request);
    check("UpdateRequest", plan.request.update.as_ref().unwrap());
    let update = plan.update.unwrap();
    check("ExportUpdate", &update);
    check("ChangesBack", update.changes_back.as_ref().unwrap());
    check("SavesBackup", update.saves.as_ref().unwrap());
    check("GoneGame", &update.left_over[0]);

    // The PlayStation asks for a BIOS that this vault never had. It is known since the export.
    let rows = system_files(app, None).unwrap();
    check("SystemFileRow", &rows[0]);
    let details = system_file_details(app, rows[0].id.clone(), None).unwrap();
    check("SystemFileDetails", &details);
    check("Requirement", &details.uses[0]);

    std::fs::remove_dir_all(desk.path("vault/roms/gba")).unwrap();
    check_files(app, false).unwrap();
    let found = attention(app, false).unwrap();
    check("Problem", &found.problems[0]);
    check("FileFacts", found.problems[0].expected.as_ref().unwrap());
}

/// Shapes that need a rare situation to be sent.
#[test]
fn what_is_seldom_sent_has_the_shapes_of_the_border() {
    let text = String::new;
    let by = || "sha1".into();
    check("NotKnown", &NotKnown { text: text(), games: 1 });
    check("MissingGame", &MissingGame { id: 1, title: text(), reason: None });
    let switch = ExportSwitch { place: text(), names: Vec::new(), is_there: true };
    check("ExportSwitch", &switch);
    check("ArcadeList", &ArcadeList::default());
    let offer = crate::game_lists::ListOffer {
        source_id: 1,
        source: text(),
        name: text(),
        games: Vec::new(),
        unresolved: Vec::new(),
    };
    check("ListOffer", &offer);
    check("ChosenCover", &ChosenCover { game: text(), cover: text(), chosen: true });
    check(
        "Recognised",
        &Recognised {
            database: text(),
            list: text(),
            version: text(),
            by: by(),
            verified: true,
            differs: Vec::new(),
            lacks: None,
        },
    );
    let artwork = PlannedArtwork {
        id: text(),
        folder: text(),
        name: text(),
        files: 1,
        examples: vec![ArtworkExample { picture: 0, game: text() }],
        kind: None,
    };
    check("PlannedArtwork", &artwork);
    check("KnownValue", &KnownValue { field: formats::model::Field::Title, value: text() });
    check("Stopped", &Stopped { reason: StopReason::Person, detail: text() });
    for reason in StopReason::ALL {
        assert!(TYPES.contains(&format!("'{reason}'")), "{reason}");
    }
}

#[test]
fn the_version_of_recalbox_is_asked_for_when_the_share_does_not_tell_it() {
    let desk = Desk::with_games();
    let detected = |version: Option<&[u8]>| {
        tree(&desk.path("share"), &[("system/recalbox.conf", b""), ("roms/gba/x.gba", b"x")]);
        if let Some(version) = version {
            tree(&desk.path("share"), &[("system/.share.version", version)]);
        }
        let found = inspect_destination(&desk.app, desk.path("share")).unwrap();
        assert_eq!(found.problem, None);
        let detected = found.detected.unwrap();
        assert_eq!(detected.product, "recalbox");
        detected.target_id
    };
    assert_eq!(detected(None), None);
    assert_eq!(detected(Some(b"10.0.7")).as_deref(), Some("recalbox-10.0"));
}
