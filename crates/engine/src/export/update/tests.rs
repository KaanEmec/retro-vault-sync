use super::*;
use crate::catalog::files::FileKind;
use crate::catalog::operations::OperationState;
use crate::export::destinations::remember_export;
use crate::export::journal::begin;
use crate::export::place::Notice;
use crate::export::plan::build;
use crate::export::testing::{file, look, on_device, one_file, planned, restarted, whole, write};
use crate::export::write::resume;
use crate::export::{Reason, Request, State};
use crate::testing::{media, put, vault};
use fixtures::{Snapshot, png};
use formats::model::MediaType;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use tempfile::TempDir;

const KITE: &str = "ROMs/gba/Kite.gba";
const KITE_COVER: &str = "ES-DE/downloaded_media/gba/covers/Kite.png";
const ORBIT: &str = "ROMs/gba/Orbit.gba";
const SAVE: &str = "ROMs/gba/Kite.srm";
const RECORD: &str = ".retro-vault-sync/manifest.tsv";

struct Card {
    _dir: TempDir,
    vault: Vault,
    card: PathBuf,
    destination: i64,
    orbit: i64,
    kite: i64,
}

/// Two games of the Game Boy Advance with covers, exported to a card that the vault remembers
/// with the rule "all of the Game Boy Advance". Kite has a save beside it.
fn remembered(target: &str) -> Card {
    let (dir, vault) = vault();
    let [orbit, kite] = ["Orbit", "Kite"].map(|title| add(&vault, title));
    let card = dir.path().join("card");
    fs::create_dir(&card).unwrap();
    let request = on_device(&vault, whole(target, &card, &["gba"]));
    let (operation, _) = write(&vault, planned(&vault, &request), &()).unwrap();
    let destination = remember_export(&vault, operation, "Handheld").unwrap();
    fixtures::write(&card, SAVE, b"a save");
    Card { _dir: dir, vault, card, destination, orbit, kite }
}

fn add(vault: &Vault, title: &str) -> i64 {
    let mut release = one_file(vault, "gba", title, "gba");
    let cover = format!("media/gba/covers/{title}.png");
    let cover = put(vault, FileKind::Media, &cover, &png(30, 40, [title.len() as u8, 2, 3]));
    release.media = vec![media(cover, MediaType::Cover)];
    vault.catalog.add_release(&release).unwrap()
}

impl Card {
    /// The update with a yes for removing these games.
    fn request(&self, remove: &[i64]) -> Request {
        let mut request = request(&self.vault, self.destination).unwrap();
        request.update.as_mut().unwrap().remove = remove.to_vec();
        request
    }

    fn plan(&self, remove: &[i64]) -> Plan {
        planned(&self.vault, &on_device(&self.vault, self.request(remove)))
    }

    fn leave_out(&self, game: i64) {
        let mut choice = self.vault.catalog.destination(self.destination).unwrap().choice;
        choice.removed.push(game);
        self.vault.catalog.set_choice(self.destination, &choice).unwrap();
    }

    fn has(&self, path: &str) -> bool {
        self.card.join(path).exists()
    }

    fn record(&self) -> String {
        fs::read_to_string(self.card.join(RECORD)).unwrap()
    }
}

fn titles<'a>(games: impl IntoIterator<Item = &'a PlannedGame>) -> Vec<&'a str> {
    games.into_iter().map(|game| game.title.as_str()).collect()
}

#[test]
fn destination_update_without_changes_writes_nothing() {
    let card = remembered("es-de-linux");
    let before = Snapshot::take(&card.card);
    let plan = card.plan(&[]);
    assert!(plan.is_up_to_date(), "{:#?}", plan.files);
    assert_eq!((plan.gone.len(), plan.changed().len()), (0, 0));
    let (_, report) = write(&card.vault, plan, &()).unwrap();
    assert_eq!((report.files_written, report.files_updated), (0, 0));
    assert!(before.diff(&Snapshot::take(&card.card)).is_empty());
    // The card keeps its token, so it is still known as the destination.
    card.plan(&[]);
}

#[test]
fn destination_update_lists_added_changed_and_no_longer_chosen_games() {
    let card = remembered("es-de-linux");
    add(&card.vault, "Lantern");
    let cover = put(&card.vault, FileKind::Media, "media/gba/covers/New.png", &png(30, 40, [9; 3]));
    let new = card.vault.catalog.add_media(card.orbit, &media(cover, MediaType::Cover)).unwrap();
    card.vault.catalog.choose_main_media(new, MediaType::Cover).unwrap();
    card.leave_out(card.kite);

    let plan = card.plan(&[]);
    assert_eq!(titles(plan.included().filter(|game| game.is_new)), ["Lantern"]);
    assert_eq!(titles(plan.changed()), ["Orbit"]);
    let gone = Gone {
        release: card.kite,
        title: "Kite".into(),
        system: "gba".into(),
        files: vec![KITE_COVER.into(), KITE.into()],
        changed: Vec::new(),
        remove: false,
    };
    assert_eq!(plan.gone, [gone]);
    assert!(plan.removed().is_empty());
}

#[test]
fn destination_update_keeps_a_game_that_is_no_longer_chosen_until_the_person_says_yes() {
    let card = remembered("es-de-linux");
    card.leave_out(card.kite);
    // Off at first: nothing to do but the question.
    let plan = card.plan(&[]);
    assert!(plan.is_up_to_date());
    write(&card.vault, plan, &()).unwrap();
    assert!(card.has(KITE) && card.has(KITE_COVER));

    let plan = card.plan(&[card.kite]);
    assert_eq!(plan.removed(), BTreeSet::from([KITE, KITE_COVER]));
    let (_, report) = write(&card.vault, plan, &()).unwrap();
    assert!(!card.has(KITE) && !card.has(KITE_COVER));
    assert!(card.has(ORBIT) && card.has("ES-DE/downloaded_media/gba/covers/Orbit.png"));
    // Saves are never the app's.
    assert_eq!(fs::read(card.card.join(SAVE)).unwrap(), b"a save");
    assert!(!card.record().contains("Kite"));
    let text = "Kite is no longer chosen, so its files were removed.";
    assert!(report.notes.iter().any(|(_, note)| note == text), "{:?}", report.notes);

    let plan = card.plan(&[card.kite]);
    assert!(plan.is_up_to_date() && plan.gone.is_empty());
}

#[test]
fn destination_update_asks_about_a_file_that_the_person_changed_and_never_overwrites_or_removes_it()
{
    let card = remembered("es-de-linux");
    fixtures::write(&card.card, ORBIT, b"patched by the person");
    fixtures::write(&card.card, KITE_COVER, b"drawn by the person");
    card.leave_out(card.kite);

    let plan = card.plan(&[card.kite]);
    let orbit = file(&plan, ORBIT);
    assert_eq!((orbit.state, &orbit.reason), (State::Conflicting, &Some(Reason::ChangedThere)));
    assert_eq!(orbit.shown.as_ref().map(|shown| shown.size), Some(21));
    assert_eq!(
        (&*plan.gone[0].files, &*plan.gone[0].changed),
        (&[KITE.into()][..], &[KITE_COVER.into()][..])
    );
    let (_, report) = write(&card.vault, plan, &()).unwrap();
    assert_eq!(fs::read(card.card.join(ORBIT)).unwrap(), b"patched by the person");
    assert_eq!(fs::read(card.card.join(KITE_COVER)).unwrap(), b"drawn by the person");
    assert!(!card.has(KITE));
    let skipped = report.skipped.iter().find(|item| item.path.as_deref() == Some(KITE_COVER));
    assert_eq!(skipped.map(|item| &item.reason), Some(&Reason::ChangedThere));

    // Changed after the plan: it stays as well.
    let (card, plan) = {
        let card = remembered("es-de-linux");
        card.leave_out(card.kite);
        let plan = card.plan(&[card.kite]);
        fixtures::write(&card.card, KITE, b"changed since the plan");
        (card, plan)
    };
    let (_, report) = write(&card.vault, plan, &()).unwrap();
    assert_eq!(fs::read(card.card.join(KITE)).unwrap(), b"changed since the plan");
    assert!(!card.has(KITE_COVER));
    assert!(report.skipped.iter().any(|item| item.path.as_deref() == Some(KITE)));
}

#[test]
fn destination_update_removes_only_what_the_cards_own_record_lists_for_this_vaults_games() {
    let card = remembered("es-de-linux");
    card.leave_out(card.kite);
    // The record of a card that was set up again with some of the files: the vault's Activity
    // says that the app wrote Kite there, the card's record doesn't. Its cover is another
    // vault's.
    let other = format!("other-vault/{}/2026-12-30T01:02:03Z", card.kite);
    let lines: Vec<String> = card
        .record()
        .lines()
        .filter(|line| !line.ends_with(KITE))
        .map(|line| match line.ends_with(KITE_COVER) {
            true => {
                let mut cells: Vec<&str> = line.split('\t').collect();
                cells[4] = &other;
                cells.join("\t")
            }
            false => line.into(),
        })
        .collect();
    fs::write(card.card.join(RECORD), lines.join("\n") + "\n").unwrap();

    let plan = card.plan(&[card.kite]);
    assert!(plan.gone.is_empty() && plan.is_up_to_date(), "{:?}", plan.gone);
    write(&card.vault, plan, &()).unwrap();
    assert!(card.has(KITE) && card.has(KITE_COVER));
}

#[test]
fn destination_update_needs_the_card_with_the_destinations_latest_token() {
    let original = remembered("es-de-linux");
    // A clone of the card gets an export, and with it the destination's newest token. The
    // destination's place still names the original card.
    let clone = original.card.with_file_name("clone");
    copy_tree(&original.card, &clone);
    add(&original.vault, "Lantern");
    let to_clone = whole("es-de-linux", &clone, &["gba"]);
    write(&original.vault, planned(&original.vault, &to_clone), &()).unwrap();
    let before = Snapshot::take(&original.card);
    let request = original.request(&[]);
    let refused = build(&original.vault, request.clone(), look(&request, "msdos"), &());
    assert!(matches!(refused, Err(Error::Refused(_))), "{:?}", refused.map(|plan| plan.files));
    assert!(before.diff(&Snapshot::take(&original.card)).is_empty());

    // The card is swapped for another one after the review.
    let card = remembered("es-de-linux");
    let plan = card.plan(&[]);
    let record = card.record().replacen(&token(&card), "0123456789abcdef", 1);
    fs::write(card.card.join(RECORD), record).unwrap();
    let before = Snapshot::take(&card.card);
    assert!(matches!(begin(&card.vault, &plan), Err(Error::Refused(_))));
    assert!(before.diff(&Snapshot::take(&card.card)).is_empty());
}

fn token(card: &Card) -> String {
    card.vault.catalog.destination(card.destination).unwrap().token.unwrap()
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            copy_tree(&path, &to.join(entry.file_name()));
        } else {
            fs::copy(&path, to.join(entry.file_name())).unwrap();
        }
    }
}

/// Stops the export at its `n`th look whether to go on.
struct Stop {
    at: u32,
    looks: AtomicU32,
}

impl Progress for Stop {
    fn cancelled(&self) -> bool {
        self.looks.fetch_add(1, Ordering::Relaxed) == self.at
    }
}

#[test]
fn destination_update_that_stops_anywhere_goes_on_and_removes_only_what_it_was_told() {
    let mut finished = false;
    for at in 0..60 {
        let card = remembered("es-de-linux");
        card.leave_out(card.kite);
        add(&card.vault, "Lantern");
        let plan = card.plan(&[card.kite]);
        let stop = Stop { at, looks: AtomicU32::new(0) };
        let stopped = write(&card.vault, plan, &stop).is_err();
        let vault = restarted(card.vault);
        if stopped {
            let operation = vault.catalog.operations().unwrap()[0].clone();
            assert_eq!(operation.state, OperationState::Interrupted, "step {at}");
            resume(&vault, operation.id, &()).unwrap_or_else(|error| panic!("step {at}: {error}"));
        }
        let card = Card { vault, ..card };
        assert!(!card.has(KITE) && !card.has(KITE_COVER), "step {at}");
        assert!(card.has(ORBIT) && card.has("ROMs/gba/Lantern.gba"), "step {at}");
        assert_eq!(fs::read(card.card.join(SAVE)).unwrap(), b"a save", "step {at}");
        let plan = card.plan(&[card.kite]);
        assert!(plan.is_up_to_date() && plan.gone.is_empty(), "step {at}");
        if !stopped {
            finished = true;
            break;
        }
    }
    assert!(finished, "the last step has to be behind the end");
}

#[test]
fn destination_update_keeps_the_games_that_a_launchers_menu_list_would_still_show() {
    let card = remembered("retroarch-linux");
    card.leave_out(card.kite);
    let plan = card.plan(&[card.kite]);
    assert_eq!((plan.gone.len(), plan.gone[0].remove), (1, false));
    assert!(plan.notices.contains(&Notice::StayListed { games: 1 }));
    assert!(plan.is_up_to_date());
    write(&card.vault, plan, &()).unwrap();
    assert!(card.has(KITE));
}

#[test]
fn destination_update_leaves_the_files_of_a_game_that_left_the_vault() {
    let card = remembered("es-de-linux");
    crate::manage::remove(&card.vault, &[card.kite]).unwrap();
    // The card may hold the last copy.
    let plan = card.plan(&[card.kite]);
    assert!(plan.gone.is_empty() && plan.is_up_to_date(), "{:?}", plan.gone);
    write(&card.vault, plan, &()).unwrap();
    assert!(card.has(KITE) && card.has(KITE_COVER));
}
