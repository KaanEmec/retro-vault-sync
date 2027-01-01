use super::*;
use crate::catalog::edits::Edit;
use crate::catalog::questions::{Question, QuestionState};
use crate::export::destinations::remember_export;
use crate::export::testing::{on_device, one_file, planned, whole, write};
use crate::testing::vault;
use fixtures::Snapshot;
use rusqlite::Connection;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const LIST: &str = "roms/gba/gamelist.xml";

struct Card {
    /// Goes before the folder, because Windows removes no vault that is open.
    vault: Vault,
    _dir: TempDir,
    card: PathBuf,
    destination: i64,
    kite: i64,
    orbit: i64,
}

/// Two games of the Game Boy Advance exported to a ROCKNIX card that the vault remembers.
fn remembered() -> Card {
    remembered_at("rocknix")
}

fn remembered_at(target: &str) -> Card {
    let (dir, vault) = vault();
    let [kite, orbit] = ["Kite", "Orbit"]
        .map(|title| vault.catalog.add_release(&one_file(&vault, "gba", title, "gba")).unwrap());
    let card = dir.path().join("card");
    let destination = export_to(&vault, &card, target, "Handheld");
    Card { vault, _dir: dir, card, destination, kite, orbit }
}

/// Exports the Game Boy Advance to a new folder and remembers it.
fn export_to(vault: &Vault, card: &Path, target: &str, name: &str) -> i64 {
    fs::create_dir_all(card).unwrap();
    let request = on_device(vault, whole(target, card, &["gba"]));
    let (operation, _) = write(vault, planned(vault, &request), &()).unwrap();
    remember_export(vault, operation, name).unwrap()
}

impl Card {
    fn bring(&self) -> Brought {
        bring(&self.vault, self.destination, &()).unwrap()
    }

    /// Brings the changes back, then updates the card as the window does.
    fn update(&self) -> Brought {
        update_card(&self.vault, self.destination)
    }

    fn shown(&self, game: i64, field: Field) -> Option<String> {
        self.vault.catalog.field(game, field).unwrap().shown().map(String::from)
    }

    fn list(&self) -> String {
        fs::read_to_string(self.card.join(LIST)).unwrap()
    }
}

fn update_card(vault: &Vault, destination: i64) -> Brought {
    let brought = bring(vault, destination, &()).unwrap();
    let request = update::requests(vault, destination).unwrap().remove(0);
    write(vault, planned(vault, &request), &()).unwrap();
    brought
}

/// Sets a value in the entry of a game in a list, as the launcher does while playing.
fn play(card: &Path, list: &str, file: &str, tag: &str, value: &str) {
    let place = card.join(list);
    let text = fs::read_to_string(&place).unwrap();
    let mut games: Vec<String> = text.split("</game>").map(String::from).collect();
    let game = games.iter_mut().find(|game| game.contains(&format!("<path>./{file}</path>")));
    let game = game.unwrap_or_else(|| panic!("{file} isn't in {text}"));
    let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
    match game.find(&open) {
        Some(start) => {
            let end = game[start..].find(&close).unwrap() + start;
            game.replace_range(start + open.len()..end, value);
        }
        None => game.push_str(&format!("\t{open}{value}{close}\n\t")),
    }
    fs::write(place, games.join("</game>")).unwrap();
}

#[test]
fn changes_back_a_favourite_set_on_the_handheld_is_in_the_vault_after_an_update() {
    let card = remembered();
    play(&card.card, LIST, "Kite.gba", "favorite", "true");
    let brought = card.update();
    assert_eq!((brought.favourites, brought.played, brought.questions), (1, 0, 0));
    assert_eq!(card.shown(card.kite, Field::Favorite).as_deref(), Some("true"));
    assert!(card.vault.catalog.field(card.kite, Field::Favorite).unwrap().is_personal());
    assert_eq!(card.shown(card.orbit, Field::Favorite), None);
    assert!(card.list().contains("<favorite>true</favorite>"), "{}", card.list());

    // Taken off there, it is taken off in the vault. The launcher leaves out a mark that is off.
    let list = card.list().replace("<favorite>true</favorite>", "");
    fs::write(card.card.join(LIST), list).unwrap();
    assert_eq!(card.update().favourites, 1);
    assert_eq!(card.shown(card.kite, Field::Favorite).as_deref(), Some("false"));
}

#[test]
fn changes_back_a_favourite_taken_off_in_the_vault_stays_off() {
    let card = remembered();
    play(&card.card, LIST, "Kite.gba", "favorite", "true");
    card.update();
    card.vault.catalog.edit(&[card.kite], Field::Favorite, &Edit::Set("false".into())).unwrap();
    // The card keeps the mark that it had, and nothing changed there since.
    assert_eq!(card.update().favourites, 0);
    assert_eq!(card.shown(card.kite, Field::Favorite).as_deref(), Some("false"));
}

#[test]
fn changes_back_two_updates_in_a_row_count_the_same_play_time_once() {
    let card = remembered();
    play(&card.card, LIST, "Kite.gba", "playcount", "3");
    play(&card.card, LIST, "Kite.gba", "gametime", "600");
    play(&card.card, LIST, "Kite.gba", "lastplayed", "20261230T201500");
    assert_eq!(card.update().played, 1);
    let counts = |card: &Card| {
        let fields = [Field::PlayCount, Field::PlayTime, Field::LastPlayed];
        let [count, time, last] = fields.map(|field| card.shown(card.kite, field).unwrap());
        (count, time, last)
    };
    let first = ("3".to_string(), "600".to_string(), "2026-12-30T20:15:00".to_string());
    assert_eq!(counts(&card), first);
    assert_eq!(card.update().played, 0);
    assert_eq!(counts(&card), first);

    // Played again: only what was played since counts.
    play(&card.card, LIST, "Kite.gba", "playcount", "5");
    play(&card.card, LIST, "Kite.gba", "gametime", "900");
    card.update();
    assert_eq!((counts(&card).0, counts(&card).1), ("5".into(), "900".into()));

    // A reset or a card from a backup counts lower. It takes nothing away, and what is played
    // after it counts.
    play(&card.card, LIST, "Kite.gba", "playcount", "1");
    play(&card.card, LIST, "Kite.gba", "gametime", "100");
    assert_eq!(card.update().played, 0);
    assert_eq!((counts(&card).0, counts(&card).1), ("5".into(), "900".into()));
    play(&card.card, LIST, "Kite.gba", "playcount", "2");
    play(&card.card, LIST, "Kite.gba", "gametime", "160");
    card.update();
    assert_eq!((counts(&card).0, counts(&card).1), ("6".into(), "960".into()));
}

#[test]
fn changes_back_adds_up_the_plays_of_two_destinations() {
    let card = remembered();
    let other = card.card.with_file_name("other");
    let second = export_to(&card.vault, &other, "rocknix", "Second handheld");
    play(&card.card, LIST, "Kite.gba", "playcount", "3");
    play(&other, LIST, "Kite.gba", "playcount", "2");
    card.update();
    update_card(&card.vault, second);
    assert_eq!(card.shown(card.kite, Field::PlayCount).as_deref(), Some("5"));
    // Each card keeps its own count, and the next updates add nothing.
    card.update();
    update_card(&card.vault, second);
    assert_eq!(card.shown(card.kite, Field::PlayCount).as_deref(), Some("5"));

    // A game that comes to a card later starts there with the vault's count.
    let third = card.card.with_file_name("third");
    let later = export_to(&card.vault, &third, "rocknix", "Third handheld");
    assert!(fs::read_to_string(third.join(LIST)).unwrap().contains("<playcount>5</playcount>"));
    play(&third, LIST, "Kite.gba", "playcount", "6");
    update_card(&card.vault, later);
    assert_eq!(card.shown(card.kite, Field::PlayCount).as_deref(), Some("6"));
}

#[test]
fn changes_back_an_edited_title_in_the_vault_is_never_replaced_without_a_question() {
    let card = remembered();
    card.vault.catalog.edit(&[card.kite], Field::Title, &Edit::Set("My Kite".into())).unwrap();
    // The card still shows the title from before the edit. The export made it, so it is no
    // change.
    assert_eq!(card.bring().questions, 0);
    card.update();
    assert!(card.list().contains("<name>My Kite</name>"), "{}", card.list());

    play(&card.card, LIST, "Kite.gba", "name", "Kite DX");
    play(&card.card, LIST, "Orbit.gba", "name", "Orbit Deluxe");
    assert_eq!(card.bring().questions, 2);
    assert_eq!(card.shown(card.kite, Field::Title).as_deref(), Some("My Kite"));
    assert_eq!(card.shown(card.orbit, Field::Title).as_deref(), Some("Orbit"));
    // The same title is asked about once.
    assert_eq!(card.bring().questions, 0);

    let asked = card.vault.catalog.questions(QuestionState::Open).unwrap();
    let kite = asked.iter().find(|question| question.release == Some(card.kite)).unwrap();
    assert_eq!(kite.group, DESTINATION_CHANGE);
    card.vault.catalog.answer(&[kite.id], QuestionState::Accepted).unwrap();
    let title = card.vault.catalog.field(card.kite, Field::Title).unwrap();
    assert_eq!((title.shown(), title.imported.as_deref()), (Some("Kite DX"), Some("Kite")));
}

#[test]
fn changes_back_a_title_that_the_export_shortened_is_no_change() {
    let card = remembered_at("minui");
    let long = "Kite ".repeat(60);
    let long = long.trim();
    card.vault.catalog.edit(&[card.kite], Field::Title, &Edit::Set(long.into())).unwrap();
    card.update();
    let map = fs::read_to_string(card.card.join("Roms/Game Boy Advance (GBA)/map.txt"));
    assert!(map.as_ref().is_ok_and(|map| map.contains("Kite") && !map.contains(long)), "{map:?}");
    let brought = card.bring();
    assert_eq!(brought.questions, 0);
    let cannot = [Field::Favorite, Field::PlayCount, Field::PlayTime, Field::LastPlayed];
    assert_eq!(brought.cannot, cannot);
}

#[test]
fn changes_back_says_that_lists_of_another_kind_give_nothing_back() {
    for target in ["launchbox", "hyperspin", "retrofe", "attract-mode", "pegasus", "ludo"] {
        let card = remembered_at(target);
        let brought = card.bring();
        assert_eq!(brought.cannot, BACK, "{target}");
        assert!(brought.unreadable.is_empty() && brought.change.is_none(), "{target}");
    }
}

#[test]
fn changes_back_never_takes_a_game_that_the_cards_record_doesnt_name_for_this_vault() {
    let card = remembered();
    // The record names Kite's file for another vault, as after an export from it.
    let record = card.card.join(".retro-vault-sync/manifest.tsv");
    let text = fs::read_to_string(&record).unwrap();
    let kite = format!("{}/{}/", card.vault.id(), card.kite);
    let other = "00000000-0000-0000-0000-000000000000/1/";
    fs::write(&record, text.replace(&kite, other)).unwrap();
    play(&card.card, LIST, "Kite.gba", "favorite", "true");
    play(&card.card, LIST, "Kite.gba", "playcount", "4");
    play(&card.card, LIST, "Orbit.gba", "favorite", "true");
    let brought = card.bring();
    assert_eq!((brought.favourites, brought.played), (1, 0));
    assert_eq!(card.shown(card.kite, Field::Favorite), None);
    assert_eq!(card.shown(card.kite, Field::PlayCount), None);
    assert_eq!(card.shown(card.orbit, Field::Favorite).as_deref(), Some("true"));
}

#[test]
fn changes_back_reads_the_card_and_never_writes_there() {
    let card = remembered();
    play(&card.card, LIST, "Kite.gba", "favorite", "true");
    let before = Snapshot::take(&card.card);
    card.bring();
    assert!(before.diff(&Snapshot::take(&card.card)).is_empty());
}

#[test]
fn changes_back_never_reads_a_clone_as_the_destination() {
    let card = remembered();
    // The record at the place names another export: a clone of the card from before.
    let record = card.card.join(".retro-vault-sync/manifest.tsv");
    let token = card.vault.catalog.destination(card.destination).unwrap().token.unwrap();
    let text = fs::read_to_string(&record).unwrap().replacen(&token, "0123456789abcdef", 1);
    fs::write(&record, text).unwrap();
    play(&card.card, LIST, "Kite.gba", "favorite", "true");
    let refused = bring(&card.vault, card.destination, &());
    assert!(matches!(refused, Err(Error::OtherCard { .. })), "{refused:?}");
    assert_eq!(card.shown(card.kite, Field::Favorite), None);
}

#[test]
fn changes_back_is_one_change_that_undo_takes_back() {
    let card = remembered();
    play(&card.card, LIST, "Kite.gba", "favorite", "true");
    play(&card.card, LIST, "Orbit.gba", "playcount", "2");
    card.bring();
    let change = card.vault.catalog.last_change().unwrap().unwrap();
    assert_eq!((change.action.as_str(), change.games), ("changes_back", 2));
    crate::manage::undo(&card.vault, change.id).unwrap();
    assert_eq!(card.shown(card.kite, Field::Favorite), None);
    assert_eq!(card.shown(card.orbit, Field::PlayCount), None);
    // What was taken back doesn't come again by itself.
    card.bring();
    assert_eq!(card.shown(card.kite, Field::Favorite), None);
    assert_eq!(card.shown(card.orbit, Field::PlayCount), None);
}

impl Card {
    /// Adds an app that reads the same place to the destination, after the first.
    fn with_app(&self, target: &str) {
        let mut apps = self.vault.catalog.destination(self.destination).unwrap().apps;
        apps.push(Request { target: target.into(), ..apps[0].clone() });
        self.vault.catalog.set_apps(self.destination, &apps).unwrap();
    }
}

#[test]
fn changes_back_from_two_apps_that_read_one_list_count_its_plays_once() {
    let card = remembered();
    // Batocera reads ROCKNIX's list first.
    card.with_app("batocera");
    play(&card.card, LIST, "Kite.gba", "playcount", "3");
    play(&card.card, LIST, "Orbit.gba", "favorite", "true");
    let brought = card.bring();
    assert_eq!((brought.favourites, brought.played, brought.cannot.len()), (1, 1, 0));
    assert_eq!(card.shown(card.kite, Field::PlayCount).as_deref(), Some("3"));
    assert_eq!(card.shown(card.orbit, Field::Favorite).as_deref(), Some("true"));
    // One change for the whole destination.
    let change = card.vault.catalog.last_change().unwrap().unwrap();
    assert_eq!((change.action.as_str(), change.games), ("changes_back", 2));
    assert_eq!(card.bring(), Brought::default());
    assert_eq!(card.shown(card.kite, Field::PlayCount).as_deref(), Some("3"));
}

#[test]
fn changes_back_from_two_apps_with_lists_of_their_own_reads_each_game_in_one_of_them() {
    let card = remembered();
    card.with_app("es-de-linux");
    // ES-DE keeps a count of its own, which is never added to ROCKNIX's.
    let list = "ES-DE/gamelists/gba/gamelist.xml";
    let entry = "<game><path>./Kite.gba</path><playcount>5</playcount></game>";
    fixtures::write(&card.card, list, format!("<gameList>{entry}</gameList>").as_bytes());
    play(&card.card, LIST, "Kite.gba", "playcount", "3");
    assert_eq!(card.bring().played, 1);
    assert_eq!(card.shown(card.kite, Field::PlayCount).as_deref(), Some("3"));
    play(&card.card, list, "Kite.gba", "playcount", "9");
    assert_eq!(card.bring().played, 0);
    assert_eq!(card.shown(card.kite, Field::PlayCount).as_deref(), Some("3"));
}

#[test]
fn changes_back_from_another_app_than_last_time_takes_no_plays() {
    let card = remembered();
    card.with_app("es-de-linux");
    let list = "ES-DE/gamelists/gba/gamelist.xml";
    let entry = "<game><path>./Kite.gba</path><playcount>9</playcount></game>";
    fixtures::write(&card.card, list, format!("<gameList>{entry}</gameList>").as_bytes());
    play(&card.card, LIST, "Kite.gba", "playcount", "3");
    card.bring();
    let count = |card: &Card| card.shown(card.kite, Field::PlayCount).unwrap();
    assert_eq!(count(&card), "3");
    // ROCKNIX is taken off, and ES-DE's own count says nothing about what was played since.
    let apps = card.vault.catalog.destination(card.destination).unwrap().apps;
    card.vault.catalog.set_apps(card.destination, &apps[1..]).unwrap();
    assert_eq!(card.bring().played, 0);
    assert_eq!(count(&card), "3");
    card.vault.catalog.set_apps(card.destination, &apps).unwrap();
    assert_eq!(card.bring().played, 0);
    assert_eq!(count(&card), "3");
    // What is played from now on counts.
    play(&card.card, LIST, "Kite.gba", "playcount", "5");
    assert_eq!(card.bring().played, 1);
    assert_eq!(count(&card), "5");
}

#[test]
fn changes_back_says_only_what_no_app_of_a_destination_can_give_back() {
    let card = remembered();
    // Onion gives back titles only, and ROCKNIX everything.
    card.with_app("onion");
    assert_eq!(card.bring().cannot, []);
}

#[test]
fn changes_back_says_what_a_destination_cant_give_back() {
    let all = BACK.to_vec();
    assert_eq!(remembered().bring().cannot, []);
    assert_eq!(remembered_at("onion").bring().cannot, &all[..4]);
    assert_eq!(remembered_at("retroarch-linux").bring().cannot, all);
}

#[test]
fn changes_back_names_a_list_that_cant_be_read_and_takes_nothing_from_it() {
    let card = remembered();
    fs::write(card.card.join(LIST), "<gameList><game><path>./Kite.gba").unwrap();
    let brought = card.bring();
    assert_eq!(brought.unreadable.len(), 1, "{brought:?}");
    assert!(brought.unreadable[0].ends_with("gamelist.xml"), "{brought:?}");
    assert_eq!(card.vault.catalog.last_change().unwrap(), None);
}

impl Card {
    fn open_questions(&self) -> Vec<Question> {
        self.vault.catalog.questions(QuestionState::Open).unwrap()
    }

    /// The catalog as another program sees it.
    fn catalog(&self) -> Connection {
        Connection::open(self.vault.root().join("library.sqlite")).unwrap()
    }

    fn undo(&self) {
        let change = self.vault.catalog.last_change().unwrap().unwrap();
        crate::manage::undo(&self.vault, change.id).unwrap();
    }
}

#[test]
fn changes_back_a_title_edited_again_after_the_export_is_no_question() {
    let card = remembered();
    let edit = |title: &str| {
        card.vault.catalog.edit(&[card.kite], Field::Title, &Edit::Set(title.into())).unwrap()
    };
    edit("Kite B");
    card.update();
    edit("Kite C");
    card.bring();
    assert_eq!(card.open_questions(), []);
    // The same without an update in between: the card still shows what the export wrote first.
    edit("Kite D");
    card.bring();
    assert_eq!(card.open_questions(), []);
    assert_eq!(card.shown(card.kite, Field::Title).as_deref(), Some("Kite D"));
}

#[test]
fn changes_back_undone_takes_back_the_last_time_played_and_its_questions() {
    let card = remembered();
    play(&card.card, LIST, "Kite.gba", "lastplayed", "20261230T201500");
    play(&card.card, LIST, "Orbit.gba", "name", "Orbit Deluxe");
    card.bring();
    assert_eq!(card.open_questions().len(), 1);
    card.undo();
    assert_eq!(card.shown(card.kite, Field::LastPlayed), None);
    assert_eq!(card.open_questions(), []);
    card.bring();
    assert_eq!(card.shown(card.kite, Field::LastPlayed), None);
}

#[test]
fn changes_back_asks_once_when_two_cards_bring_the_same_new_title() {
    let card = remembered();
    let other = card.card.with_file_name("other");
    let second = export_to(&card.vault, &other, "rocknix", "Second handheld");
    play(&card.card, LIST, "Kite.gba", "name", "Kite DX");
    play(&other, LIST, "Kite.gba", "name", "Kite DX");
    card.bring();
    bring(&card.vault, second, &()).unwrap();
    assert_eq!(card.open_questions().len(), 1);
}

#[test]
fn changes_back_asks_about_a_favourite_against_an_edit_where_nothing_was_seen_before() {
    let card = remembered();
    // As a destination remembered before the vault noted what destinations show.
    card.catalog().execute_batch("DELETE FROM destination_seen").unwrap();
    card.vault.catalog.edit(&[card.kite], Field::Favorite, &Edit::Set("false".into())).unwrap();
    play(&card.card, LIST, "Kite.gba", "favorite", "true");
    play(&card.card, LIST, "Orbit.gba", "favorite", "true");
    let brought = card.bring();
    assert_eq!((brought.favourites, brought.questions), (1, 1));
    assert_eq!(card.shown(card.kite, Field::Favorite).as_deref(), Some("false"));
    assert_eq!(card.shown(card.orbit, Field::Favorite).as_deref(), Some("true"));
    let asked = card.open_questions();
    assert_eq!((asked.len(), asked[0].release), (1, Some(card.kite)));
}

#[test]
fn changes_back_without_changes_writes_nothing_to_the_catalog() {
    let card = remembered();
    play(&card.card, LIST, "Kite.gba", "playcount", "2");
    card.bring();
    let other = card.catalog();
    let version =
        || -> i64 { other.pragma_query_value(None, "data_version", |r| r.get(0)).unwrap() };
    let before = version();
    card.bring();
    assert_eq!(version(), before);
}

#[test]
fn changes_back_refuses_to_read_a_list_larger_than_any_real_one() {
    let card = remembered();
    let list = fs::File::options().write(true).open(card.card.join(LIST)).unwrap();
    list.set_len(300 << 20).unwrap();
    let request = update::requests(&card.vault, card.destination).unwrap().remove(0);
    let plan = planned(&card.vault, &request);
    assert!(lists::read(&plan.places, LIST).is_err());
}

#[test]
fn changes_back_wait_only_for_the_other_destination_until_they_are_undone() {
    let card = remembered();
    let second = export_to(&card.vault, &card.card.with_file_name("second"), "rocknix", "Travel");
    let changed = |id| card.vault.catalog.waiting(id).unwrap().changed;
    play(&card.card, LIST, "Kite.gba", "favorite", "true");
    play(&card.card, LIST, "Orbit.gba", "playcount", "2");
    card.bring();
    // The card shows them already, and the other one doesn't.
    assert_eq!((changed(card.destination), changed(second)), (0, 2));
    update_card(&card.vault, second);
    assert_eq!((changed(card.destination), changed(second)), (0, 0));

    // Undone, the vault differs from both.
    card.undo();
    assert_eq!((changed(card.destination), changed(second)), (2, 2));
}
