//! The person's game lists at the destination. What ES-DE reads comes from its research card:
//! `custom-<name>.cfg` with `%ROMPATH%` lines, and `CollectionSystemsCustom` in its settings.

use super::*;
use crate::catalog::edits::Edit;
use crate::export::report::Report;
use crate::export::testing::{file, paths, planned, replace, restarted, single, whole, write};
use crate::export::write::resume;
use crate::testing::vault;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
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

#[test]
fn game_lists_name_the_games_that_an_earlier_export_left_there() {
    let (_dir, vault, card, [_, kite, _], list) = weekend();
    let mut request = snes_with(&card, list);
    request.scope.systems.push("gba".into());
    export(&vault, &request);
    assert_eq!(text(&card, WEEKEND).lines().count(), 3);

    // Only the SNES this time: Kite is still on the card, as the app left it.
    let request = snes_with(&card, list);
    let plan = planned(&vault, &request);
    assert_eq!((plan.game_lists[0].entries, plan.game_lists[0].missing.len()), (3, 0));
    assert!(plan.is_up_to_date(), "{:?}", paths(&plan));
    export(&vault, &request);
    assert!(text(&card, WEEKEND).contains("%ROMPATH%/gba/Kite.gba\n"));

    // Someone changed it since, so the list no longer vouches for it.
    fs::write(card.join("ROMs/gba/Kite.gba"), "another game").unwrap();
    let plan = planned(&vault, &request);
    let missing = Missing { release: kite, title: "Kite".into(), reason: None };
    assert_eq!((plan.game_lists[0].entries, &plan.game_lists[0].missing), (2, &vec![missing]));
    export(&vault, &request);
    assert!(!text(&card, WEEKEND).contains("Kite"));
}

#[test]
fn game_lists_go_alone_and_name_only_the_games_already_there() {
    let (_dir, vault, card, [_, kite, _], list) = weekend();
    export(&vault, &whole("es-de-linux", &card, &["snes"]));
    let before = walk(&card);

    // No game is chosen: the list names the two that the last export left there.
    let request = Request { game_lists: vec![list], ..whole("es-de-linux", &card, &[]) };
    let plan = planned(&vault, &request);
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    let missing = Missing { release: kite, title: "Kite".into(), reason: None };
    assert_eq!((plan.game_lists[0].entries, &plan.game_lists[0].missing), (2, &vec![missing]));
    export(&vault, &request);
    assert_eq!(text(&card, WEEKEND), "%ROMPATH%/snes/Star Otter.sfc\n%ROMPATH%/snes/Salt.sfc\n");
    let mut after = walk(&card);
    after.retain(|path| !before.contains(path));
    assert_eq!(after, [card.join(WEEKEND)]);

    // Without a list there is still nothing to export.
    let blockers = planned(&vault, &whole("es-de-linux", &card, &[])).blockers;
    assert!(blockers.contains(&Blocker::NothingChosen), "{blockers:?}");
}

#[test]
fn game_lists_alone_that_would_name_no_game_are_nothing_to_export() {
    let (_dir, vault, card, _, list) = weekend();
    let request = Request { game_lists: vec![list], ..whole("es-de-linux", &card, &[]) };
    let plan = planned(&vault, &request);
    assert_eq!((plan.game_lists[0].entries, plan.game_lists[0].missing.len()), (0, 3));
    assert!(plan.blockers.contains(&Blocker::NothingChosen), "{:?}", plan.blockers);
}

#[test]
fn game_lists_say_why_es_de_would_skip_a_name() {
    let (_dir, vault, card, [otter, ..], _) = weekend();
    for (name, why) in [
        (
            "Mr. Driller",
            "The launcher skips a list whose name has '.'. Rename the list to send it.",
        ),
        ("RPG/Action", "The launcher skips a list whose name has '/'. Rename the list to send it."),
        (
            "snes",
            "The launcher skips a list with the name of a console. Rename the list to send it.",
        ),
    ] {
        let list = vault.catalog.new_list(name, None).unwrap();
        vault.catalog.add_to_list(list, &[otter]).unwrap();
        let plan = planned(&vault, &snes_with(&card, list));
        assert_eq!(
            (plan.game_lists[0].path.as_deref(), plan.game_lists[0].why.as_deref()),
            (None, Some(why))
        );
        assert!(plan.notes.contains(&(name.to_string(), why.to_string())), "{:?}", plan.notes);
        assert!(!plan.files.iter().any(|file| file.what == What::GameList));
    }
}

#[test]
fn game_lists_leave_out_a_line_longer_than_minui_reads() {
    let (_dir, vault, card, _, list) = weekend();
    let long = single(&vault, "snes", &format!("{}End", "Long Title ".repeat(22)), "sfc");
    vault.catalog.add_to_list(list, &[long]).unwrap();
    let request = Request { game_lists: vec![list], ..whole("minui", &card, &["snes", "gba"]) };
    let plan = planned(&vault, &request);
    let weekend = &plan.game_lists[0];
    assert_eq!(weekend.entries, 3);
    let reasons: Vec<_> = weekend.missing.iter().map(|game| (game.release, &game.reason)).collect();
    assert_eq!(reasons, [(long, &Some(Reason::LineTooLong))]);
    assert!(plan.notes.iter().any(|(_, text)| text.contains("longer than the launcher reads")));
    export(&vault, &request);
    let text = text(&card, "Collections/Weekend.txt");
    assert_eq!(text.lines().count(), 3, "{text}");
    assert!(
        text.lines().all(|line| line.len() <= 254 && card.join(&line[1..]).is_file()),
        "{text}"
    );
}

#[test]
fn game_lists_say_that_es_de_may_leave_out_a_hidden_game() {
    let (_dir, vault, card, [otter, ..], list) = weekend();
    let hidden = Edit::Set("true".into());
    vault.catalog.edit(&[otter], formats::model::Field::Hidden, &hidden).unwrap();
    let plan = planned(&vault, &snes_with(&card, list));
    let text = "Star Otter is hidden there, so the launcher may leave it out of the list.";
    assert!(plan.notes.contains(&(WEEKEND.into(), text.into())), "{:?}", plan.notes);
}

#[test]
fn game_lists_are_written_again_with_the_games_that_arrived() {
    let (_dir, vault, card, _, list) = weekend();
    let request = snes_with(&card, list);
    let plan = planned(&vault, &request);
    assert_eq!(plan.game_lists[0].entries, 2);
    // After the plan, a folder comes where Salt goes, so its copy fails.
    fs::create_dir_all(card.join("ROMs/snes/Salt.sfc")).unwrap();
    let report = write(&vault, plan, &()).unwrap().1;
    assert!(!report.failed.is_empty());
    assert_eq!(text(&card, WEEKEND), "%ROMPATH%/snes/Star Otter.sfc\n");
}

/// Stops at its step.
struct Stop {
    at: u32,
    steps: AtomicU32,
}

impl Progress for Stop {
    fn report(&self, _: &str, _: u64, _: u64, _: &str) {
        if self.steps.fetch_add(1, Ordering::Relaxed) == self.at {
            panic!("stopped");
        }
    }
}

#[test]
fn game_lists_stopped_anywhere_name_only_files_that_are_there_and_finish_when_continued() {
    let mut finished = false;
    for step in 0..40 {
        let (_dir, vault, card, _, list) = weekend();
        fs::create_dir_all(card.join("ES-DE/settings")).unwrap();
        fs::write(card.join(SETTINGS), SETTINGS_TEXT).unwrap();
        let mut request = snes_with(&card, list);
        request.scope.systems.push("gba".into());
        request.switch_on_lists = true;
        let plan = planned(&vault, &request);
        let stop = Stop { at: step, steps: AtomicU32::new(0) };
        let ended = catch_unwind(AssertUnwindSafe(|| write(&vault, plan, &stop)));
        finished |= ended.is_ok();
        if let Ok(collection) = fs::read_to_string(card.join(WEEKEND)) {
            for line in collection.lines() {
                let path = card.join(line.replace("%ROMPATH%", "ROMs"));
                assert!(path.is_file(), "step {step}: {line}");
            }
        }
        let vault = restarted(vault);
        if ended.is_err() {
            let operation = vault.catalog.operations().unwrap()[0].clone();
            resume(&vault, operation.id, &()).unwrap();
        }
        assert_eq!(text(&card, WEEKEND).lines().count(), 3, "step {step}");
        assert!(text(&card, SETTINGS).contains("\"Harbour,Weekend\""), "step {step}");
        assert!(planned(&vault, &request).is_up_to_date(), "step {step}");
    }
    assert!(finished);
}

#[test]
fn game_lists_name_the_file_that_a_renamed_or_deleted_list_left_behind() {
    let (_dir, vault, card, _, list) = weekend();
    fs::create_dir_all(card.join("ES-DE/settings")).unwrap();
    fs::write(card.join(SETTINGS), SETTINGS_TEXT).unwrap();
    let request = Request { switch_on_lists: true, ..snes_with(&card, list) };
    export(&vault, &request);
    let notes = planned(&vault, &request).notes;
    assert!(!notes.iter().any(|(_, text)| text.contains("until you remove it")), "{notes:?}");

    vault.catalog.rename_list(list, "Sunday").unwrap();
    let plan = planned(&vault, &request);
    let text = "The app wrote this file for the game list that is called Sunday now. It stays \
                until you remove it. The launcher's settings still switch it on.";
    assert!(plan.notes.contains(&(WEEKEND.into(), text.into())), "{:?}", plan.notes);
    export(&vault, &request);
    assert!(
        card.join(WEEKEND).is_file() && card.join("ES-DE/collections/custom-Sunday.cfg").is_file()
    );

    vault.catalog.delete_list(list).unwrap();
    let notes = planned(&vault, &whole("es-de-linux", &card, &["snes"])).notes;
    let deleted =
        notes.iter().filter(|(_, text)| text.contains("a game list that is deleted since"));
    let paths: Vec<&str> = deleted.map(|(path, _)| path.as_str()).collect();
    assert_eq!(paths, ["ES-DE/collections/custom-Sunday.cfg", WEEKEND]);
}

#[test]
fn game_lists_leave_a_settings_file_alone_that_isnt_plain_text() {
    let (_dir, vault, card, _, list) = weekend();
    fs::create_dir_all(card.join("ES-DE/settings")).unwrap();
    let latin1 = b"<string name=\"CollectionSystemsCustom\" value=\"Caf\xe9\" />\n";
    fs::write(card.join(SETTINGS), latin1).unwrap();
    let request = Request { switch_on_lists: true, ..snes_with(&card, list) };
    let plan = planned(&vault, &request);
    assert_eq!(plan.switch, None);
    assert!(
        plan.notes.iter().any(|(_, text)| text.contains("isn't plain text")),
        "{:?}",
        plan.notes
    );
    export(&vault, &request);
    assert_eq!(fs::read(card.join(SETTINGS)).unwrap(), latin1);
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
