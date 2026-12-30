//! The person's game lists at the destination. What ES-DE reads comes from its research card:
//! `custom-<name>.cfg` with `%ROMPATH%` lines, and `CollectionSystemsCustom` in its settings.

use super::*;
use crate::export::report::Report;
use crate::export::testing::{file, paths, planned, replace, single, whole, write};
use crate::testing::vault;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

const WEEKEND: &str = "ES-DE/collections/custom-Weekend.cfg";
const SETTINGS: &str = "ES-DE/settings/es_settings.xml";
/// The card's fixture: the flat list of elements that ES-DE writes.
const SETTINGS_TEXT: &str = "<?xml version=\"1.0\"?>\n\
    <string name=\"ROMDirectory\" value=\"\" />\n\
    <string name=\"CollectionSystemsCustom\" value=\"Harbour\" />\n";

/// Two SNES games and one for the GBA, all three in the list Weekend, in this order.
fn weekend() -> (TempDir, Vault, PathBuf, [i64; 3], i64) {
    let (dir, vault) = vault();
    let kite = single(&vault, "gba", "Kite", "gba");
    let otter = single(&vault, "snes", "Star Otter", "sfc");
    let salt = single(&vault, "snes", "Salt", "sfc");
    let list = vault.catalog.new_list("Weekend", None).unwrap();
    vault.catalog.add_to_list(list, &[otter, kite, salt]).unwrap();
    let card = dir.path().join("card");
    fs::create_dir(&card).unwrap();
    (dir, vault, card, [otter, kite, salt], list)
}

fn snes_with(card: &Path, list: i64) -> Request {
    Request { game_lists: vec![list], ..whole("es-de-linux", card, &["snes"]) }
}

fn export(vault: &Vault, request: &Request) -> Report {
    write(vault, planned(vault, request), &()).unwrap().1
}

fn text(card: &Path, path: &str) -> String {
    fs::read_to_string(card.join(path)).unwrap_or_else(|_| panic!("no {path}"))
}

#[test]
fn game_lists_three_games_with_two_at_the_destination_give_two_entries_and_name_the_third() {
    let (_dir, vault, card, [otter, kite, _], list) = weekend();
    let request = snes_with(&card, list);
    let plan = planned(&vault, &request);
    let weekend = &plan.game_lists[0];
    assert_eq!((weekend.name.as_str(), weekend.path.as_deref()), ("Weekend", Some(WEEKEND)));
    assert_eq!(weekend.entries, 2);
    let missing = Missing { release: kite, title: "Kite".into(), reason: None };
    assert_eq!(weekend.missing, [missing]);
    assert!(
        plan.notes.iter().any(|(_, text)| text.starts_with("Kite won't be")),
        "{:?}",
        plan.notes
    );

    let report = export(&vault, &request);
    assert_eq!(text(&card, WEEKEND), "%ROMPATH%/snes/Star Otter.sfc\n%ROMPATH%/snes/Salt.sfc\n");
    assert!(report.notes.iter().any(|(_, text)| text.starts_with("Kite")), "{:?}", report.notes);

    // The game that is offered comes along once it is added, in the list's order.
    let mut request = request;
    request.scope.added.push(kite);
    let plan = planned(&vault, &request);
    assert_eq!((plan.game_lists[0].entries, plan.game_lists[0].missing.len()), (3, 0));
    export(&vault, &request);
    let lines: Vec<String> = text(&card, WEEKEND).lines().map(String::from).collect();
    assert_eq!(lines[1], "%ROMPATH%/gba/Kite.gba");
    assert!(otter > 0);
}

#[test]
fn game_lists_every_line_of_the_collection_leads_to_a_file_that_is_there() {
    let (_dir, vault, card, _, list) = weekend();
    // A folder stands where Salt goes, so Salt stays behind.
    fs::create_dir_all(card.join("ROMs/snes/Salt.sfc")).unwrap();
    let mut request = snes_with(&card, list);
    request.scope.systems.push("gba".into());
    let plan = planned(&vault, &request);
    let salt = &plan.game_lists[0].missing;
    assert_eq!(salt.len(), 1);
    assert_eq!((salt[0].title.as_str(), &salt[0].reason), ("Salt", &Some(Reason::FolderThere)));
    export(&vault, &request);
    let collection = text(&card, WEEKEND);
    assert_eq!(collection.lines().count(), 2, "{collection}");
    for line in collection.lines() {
        let path = card.join(line.replace("%ROMPATH%", "ROMs"));
        assert!(path.is_file(), "{line} leads nowhere");
    }
}

#[test]
fn game_lists_leave_the_gamelist_as_it_is() {
    let (dir, vault, card, _, list) = weekend();
    let without = dir.path().join("without");
    fs::create_dir(&without).unwrap();
    export(&vault, &whole("es-de-linux", &without, &["snes", "gba"]));
    let mut request = snes_with(&card, list);
    request.scope.systems.push("gba".into());
    export(&vault, &request);
    for console in ["snes", "gba"] {
        let gamelist = format!("ES-DE/gamelists/{console}/gamelist.xml");
        assert_eq!(text(&card, &gamelist), text(&without, &gamelist), "{console}");
    }
    assert!(card.join(WEEKEND).is_file() && !without.join("ES-DE/collections").exists());
}

#[test]
fn game_lists_change_the_settings_only_after_a_yes_of_their_own() {
    let (_dir, vault, card, _, list) = weekend();
    fs::create_dir_all(card.join("ES-DE/settings")).unwrap();
    fs::write(card.join(SETTINGS), SETTINGS_TEXT).unwrap();
    let mut request = snes_with(&card, list);
    let plan = planned(&vault, &request);
    let switch = Switch { path: SETTINGS.into(), names: vec!["Weekend".into()], is_there: true };
    assert_eq!(plan.switch, Some(switch));
    export(&vault, &request);
    assert_eq!(text(&card, SETTINGS), SETTINGS_TEXT);
    assert!(card.join(WEEKEND).is_file());

    request.switch_on_lists = true;
    export(&vault, &request);
    let switched = SETTINGS_TEXT.replace("\"Harbour\"", "\"Harbour,Weekend\"");
    assert_eq!(text(&card, SETTINGS), switched);
    // Nothing is left to ask, and nothing changes again.
    let plan = planned(&vault, &request);
    assert_eq!(plan.switch, None);
    assert!(plan.is_up_to_date(), "{:?}", paths(&plan));
}

#[test]
fn game_lists_say_when_the_settings_file_is_not_there_yet() {
    let (_dir, vault, card, _, list) = weekend();
    let request = Request { switch_on_lists: true, ..snes_with(&card, list) };
    let plan = planned(&vault, &request);
    let switch = Switch { path: SETTINGS.into(), names: vec!["Weekend".into()], is_there: false };
    assert_eq!(plan.switch, Some(switch));
    export(&vault, &request);
    assert!(!card.join(SETTINGS).exists());
}

#[test]
fn game_lists_keep_those_only_the_destination_has_and_ask_about_a_taken_name() {
    let (_dir, vault, card, _, list) = weekend();
    let collections = card.join("ES-DE/collections");
    fs::create_dir_all(&collections).unwrap();
    fs::write(collections.join("custom-Harbour.cfg"), "%ROMPATH%/psx/Sea/Voyage.chd\n").unwrap();
    fs::write(collections.join("custom-Weekend.cfg"), "%ROMPATH%/nes/Theirs.nes\n").unwrap();
    let mut request = snes_with(&card, list);
    let plan = planned(&vault, &request);
    let weekend = file(&plan, WEEKEND);
    assert_eq!(weekend.state, State::Conflicting);
    let by = "A list that the app didn't write".to_string();
    assert_eq!(weekend.reason, Some(Reason::NameTaken { by }));
    assert!(!plan.is_written(weekend));
    export(&vault, &request);
    assert_eq!(text(&card, "ES-DE/collections/custom-Weekend.cfg"), "%ROMPATH%/nes/Theirs.nes\n");

    replace(&vault, &mut request, WEEKEND);
    export(&vault, &request);
    assert!(text(&card, WEEKEND).starts_with("%ROMPATH%/snes/Star Otter.sfc\n"));
    assert_eq!(
        text(&card, "ES-DE/collections/custom-Harbour.cfg"),
        "%ROMPATH%/psx/Sea/Voyage.chd\n"
    );
    let kept = walk(&card.join(".retro-vault-sync/kept"));
    assert!(kept.iter().any(|path| path.ends_with("custom-Weekend.cfg")), "{kept:?}");

    // Ours from now on, until someone changes it.
    request.answers.clear();
    assert_eq!(file(&planned(&vault, &request), WEEKEND).state, State::Identical);
    fs::write(card.join(WEEKEND), "%ROMPATH%/snes/Salt.sfc\n").unwrap();
    let plan = planned(&vault, &request);
    assert_eq!(file(&plan, WEEKEND).reason, Some(Reason::ChangedThere));
}

#[test]
fn game_lists_follow_their_games_and_leave_a_console_list_alone() {
    let (_dir, vault, card, [otter, ..], list) = weekend();
    let request = snes_with(&card, list);
    export(&vault, &request);
    vault.catalog.remove_from_list(list, &[otter]).unwrap();
    let plan = planned(&vault, &request);
    assert_eq!(file(&plan, WEEKEND).state, State::Updated);
    export(&vault, &request);
    assert_eq!(text(&card, WEEKEND), "%ROMPATH%/snes/Salt.sfc\n");

    // RetroArch's playlist of a console has the name of this list.
    let console = vault.catalog.new_list("Nintendo - Super Nintendo Entertainment System", None);
    let console = console.unwrap();
    let request = Request {
        game_lists: vec![console],
        root_on_device: Some("/home/ada".into()),
        ..whole("retroarch-linux", &card, &["snes"])
    };
    let plan = planned(&vault, &request);
    assert_eq!(plan.game_lists[0].path, None);
    assert!(plan.game_lists[0].why.is_some());
}

#[test]
fn game_lists_say_why_a_target_takes_none() {
    let (_dir, vault, card, _, list) = weekend();
    let request = Request { game_lists: vec![list], ..whole("onion", &card, &["snes"]) };
    let plan = planned(&vault, &request);
    assert_eq!(plan.game_lists[0].why.as_deref(), Some("Onion has no collections of its own."));
    assert!(!plan.files.iter().any(|file| file.what == What::GameList));
    // RetroPie's lines need the home folder on the device.
    let request = Request { game_lists: vec![list], ..whole("retropie", &card, &["snes"]) };
    let blockers = planned(&vault, &request).blockers;
    assert!(blockers.iter().any(|b| matches!(b, Blocker::DeviceRoot { .. })), "{blockers:?}");
    assert!(planned(&vault, &whole("retropie", &card, &["snes"])).blockers.is_empty());
}

fn walk(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        match entry.path().is_dir() {
            true => found.extend(walk(&entry.path())),
            false => found.push(entry.path()),
        }
    }
    found
}
