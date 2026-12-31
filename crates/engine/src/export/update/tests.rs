use super::*;
use crate::catalog::edits::Edit;
use crate::catalog::files::FileKind;
use crate::catalog::operations::OperationState;
use crate::catalog::releases::{NewRelease, Role};
use crate::export::destinations::{EmulatorFor, choose_emulator, move_here, remember_export};
use crate::export::journal::{begin, check_card};
use crate::export::place::{Notice, Part};
use crate::export::plan::build;
use crate::export::testing::{
    file, look, on_device, one_file, planned, restarted, single, whole, write,
};
use crate::export::write::resume;
use crate::export::{Reason, Request, State};
use crate::testing::{game, media, part, put, vault};
use fixtures::{Snapshot, png};
use formats::model::{Field, MediaType};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use tempfile::TempDir;

const KITE: &str = "ROMs/gba/Kite.gba";
const KITE_COVER: &str = "ES-DE/downloaded_media/gba/covers/Kite.png";
const ORBIT: &str = "ROMs/gba/Orbit.gba";
const SAVE: &str = "ROMs/gba/Kite.srm";
const RECORD: &str = ".retro-vault-sync/manifest.tsv";

struct Card {
    /// Goes before the folder, because Windows removes no vault that is open.
    vault: Vault,
    _dir: TempDir,
    card: PathBuf,
    destination: i64,
    orbit: i64,
    kite: i64,
}

/// Two games of the Game Boy Advance with covers, exported to a card that the vault remembers
/// with the rule "all of the Game Boy Advance". Kite has a save beside it.
fn remembered(target: &str) -> Card {
    remembered_with(target, false)
}

/// The same, with the pictures in a folder of their own when `pictures_apart`.
fn remembered_with(target: &str, pictures_apart: bool) -> Card {
    let (dir, vault) = vault();
    let [orbit, kite] = ["Orbit", "Kite"].map(|title| add(&vault, title));
    let card = dir.path().join("card");
    fs::create_dir(&card).unwrap();
    let mut request = whole(target, &card, &["gba"]);
    if pictures_apart {
        let pictures = dir.path().join("pictures");
        fs::create_dir(&pictures).unwrap();
        request.folders = [(Part::Pictures, pictures)].into();
    }
    let request = on_device(&vault, request);
    let (operation, _) = write(&vault, planned(&vault, &request), &()).unwrap();
    let destination = remember_export(&vault, operation, "Handheld").unwrap();
    fixtures::write(&card, SAVE, b"a save");
    Card { vault, _dir: dir, card, destination, orbit, kite }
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
        let mut request = request_of(&self.vault, self.destination).unwrap();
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

/// The update of a destination with one app.
fn request_of(vault: &Vault, destination: i64) -> Result<Request> {
    let [app] = <[Request; 1]>::try_from(requests(vault, destination)?).unwrap();
    Ok(app)
}

/// The titles of the games at these positions.
fn titles<'a>(plan: &'a Plan, games: &[usize]) -> Vec<&'a str> {
    games.iter().map(|game| plan.games[*game].title.as_str()).collect()
}

#[test]
fn destination_update_without_changes_writes_nothing() {
    let card = remembered("es-de-linux");
    let before = Snapshot::take(&card.card);
    let plan = card.plan(&[]);
    assert!(plan.is_up_to_date(), "{:#?}", plan.files);
    assert_eq!((plan.gone.len(), plan.added.len(), plan.changed.len()), (0, 0, 0));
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
    assert_eq!(titles(&plan, &plan.added), ["Lantern"]);
    assert_eq!(titles(&plan, &plan.changed), ["Orbit"]);
    let gone = Gone {
        release: card.kite,
        title: "Kite".into(),
        system: "gba".into(),
        chosen: false,
        key: game_of(&card, KITE),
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
    // An export to a clone of the card takes nothing from the destination.
    let clone = original.card.with_file_name("clone");
    copy_tree(&original.card, &clone);
    add(&original.vault, "Lantern");
    let to = |card: &Path| {
        let request = whole("es-de-linux", card, &["gba"]);
        write(&original.vault, planned(&original.vault, &request), &()).unwrap();
    };
    to(&clone);
    assert_eq!(original.plan(&[]).added.len(), 1);
    // The card gets one, and with it the destination's newest token. Then the clone takes its
    // place.
    to(&original.card);
    fs::rename(&original.card, original.card.with_file_name("away")).unwrap();
    fs::rename(&clone, &original.card).unwrap();
    let before = Snapshot::take(&original.card);
    let request = original.request(&[]);
    let refused = build(&original.vault, request.clone(), look(&request, "msdos"), &());
    assert!(matches!(refused, Err(Error::OtherCard { .. })), "{:?}", refused.map(|p| p.files));
    assert!(before.diff(&Snapshot::take(&original.card)).is_empty());

    // The card is swapped for another one after the review.
    let card = remembered("es-de-linux");
    let plan = card.plan(&[]);
    let record = card.record().replacen(&token(&card), "0123456789abcdef", 1);
    fs::write(card.card.join(RECORD), record).unwrap();
    let before = Snapshot::take(&card.card);
    assert!(matches!(begin(&card.vault, &plan), Err(Error::OtherCard { .. })));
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
    for target in ["retroarch-linux", "launchbox", "hyperspin", "attract-mode"] {
        let card = remembered(target);
        card.leave_out(card.kite);
        let plan = card.plan(&[card.kite]);
        assert_eq!((plan.gone.len(), plan.gone[0].remove), (1, false), "{target}");
        assert!(plan.notices.contains(&Notice::StayListed { games: 1 }), "{target}");
        assert!(plan.is_up_to_date(), "{target}: {:#?}", plan.files);
        let files = plan.gone[0].files.clone();
        assert!(files.iter().any(|file| file.ends_with("Kite.gba")), "{target}: {files:?}");
        write(&card.vault, plan, &()).unwrap();
        assert!(files.iter().all(|file| card.has(file)), "{target}");
    }
}

#[test]
fn destination_update_without_changes_writes_nothing_for_any_kind_of_list() {
    let targets = [
        "launchbox",
        "hyperspin",
        "retrofe",
        "attract-mode",
        "pegasus",
        "daijisho",
        "cannoli",
        "romm",
        "recalbox-9",
        "recalbox-10.1",
        "ludo",
        "openemu",
    ];
    for target in targets {
        let card = remembered(target);
        let before = Snapshot::take(&card.card);
        let plan = card.plan(&[]);
        assert!(plan.is_up_to_date(), "{target}: {:#?}", plan.files);
        assert_eq!((plan.gone.len(), plan.changed.len()), (0, 0), "{target}");
        write(&card.vault, plan, &()).unwrap();
        assert!(before.diff(&Snapshot::take(&card.card)).is_empty(), "{target}");
    }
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

/// The line that the card's record has for a path.
fn line(card: &Card, path: &str) -> String {
    let record = card.record();
    let found = record.lines().find(|line| line.ends_with(&format!("\t{path}")));
    found.unwrap_or_else(|| panic!("{path} isn't in {record}")).to_string()
}

/// How the card's record names the game of a path.
fn game_of(card: &Card, path: &str) -> String {
    line(card, path).split('\t').nth(4).unwrap().to_string()
}

fn append(card: &Card, line: &str) {
    let record = card.record() + line + "\n";
    fs::write(card.card.join(RECORD), record).unwrap();
}

#[test]
fn destination_update_offers_no_file_whose_name_a_chosen_game_takes_where_case_doesnt_count() {
    // The card is FAT32, so `KITE.gba` takes the place of `Kite.gba`.
    let card = remembered("es-de-linux");
    card.leave_out(card.kite);
    let rom = put(&card.vault, FileKind::Rom, "roms/gba/loud/KITE.gba", b"gba KITE");
    let release =
        NewRelease { parts: vec![part("KITE.gba", rom, Role::Entry)], ..game("gba", "KITE") };
    card.vault.catalog.add_release(&release).unwrap();
    let plan = card.plan(&[card.kite]);
    assert_eq!(file(&plan, "ROMs/gba/KITE.gba").state, State::Conflicting);
    // Its cover stays, because KITE has none.
    assert_eq!(plan.removed(), BTreeSet::from([KITE_COVER]), "{:?}", plan.gone);
}

#[test]
fn destination_update_removes_a_file_only_while_its_line_is_for_the_games_that_go() {
    let card = remembered("es-de-linux");
    card.leave_out(card.kite);
    let plan = card.plan(&[card.kite]);
    // Since the plan, a chosen game's file came to the same name, where case doesn't count.
    fixtures::write(&card.card, KITE, b"another game");
    let sha256 = crate::hash::sha256_of(b"another game");
    let line =
        format!("{sha256}\t12\t0\t\t{}\tes-de-linux\tROMs/gba/KITE.gba", game_of(&card, ORBIT));
    append(&card, &line);
    let (_, report) = write(&card.vault, plan, &()).unwrap();
    assert_eq!(fs::read(card.card.join(KITE)).unwrap(), b"another game");
    assert!(report.skipped.iter().any(|item| item.path.as_deref() == Some(KITE)));
    assert!(!card.has(KITE_COVER));
}

#[test]
fn destination_update_counts_a_game_with_only_a_new_title_as_changed() {
    let card = remembered("es-de-linux");
    let title = Edit::Set("Orbit Deluxe".into());
    card.vault.catalog.edit(&[card.orbit], Field::Title, &title).unwrap();
    let plan = card.plan(&[]);
    assert_eq!(titles(&plan, &plan.changed), ["Orbit Deluxe"]);
    assert!(plan.added.is_empty());
}

#[test]
fn destination_update_without_a_mark_says_to_export_once_and_confirm_the_card() {
    let card = remembered("es-de-linux");
    // As a card from before remembered destinations has it.
    let record = card.record().replacen(&format!("\t{}\n", token(&card)), "\n", 1);
    fs::write(card.card.join(RECORD), record).unwrap();
    let request = card.request(&[]);
    let Err(Error::Refused(why)) =
        build(&card.vault, request.clone(), look(&request, "msdos"), &())
    else {
        panic!("it went on")
    };
    assert!(why.contains("Export to it once"), "{why}");
}

#[test]
fn destination_update_resumed_on_a_clone_of_an_older_state_is_refused() {
    let card = remembered("es-de-linux");
    card.leave_out(card.kite);
    add(&card.vault, "Lantern");
    // Update A stops after the card got its token.
    let plan = card.plan(&[card.kite]);
    let stop = Stop { at: 0, looks: AtomicU32::new(0) };
    assert!(write(&card.vault, plan, &stop).is_err());
    let a = card.vault.catalog.operations().unwrap()[0].id;
    let clone = card.card.with_file_name("clone");
    copy_tree(&card.card, &clone);
    // Update B writes the original card.
    add(&card.vault, "Comet");
    write(&card.vault, card.plan(&[]), &()).unwrap();
    let latest = token(&card);
    // The clone takes the original's place, and A goes on.
    fs::remove_dir_all(&card.card).unwrap();
    copy_tree(&clone, &card.card);
    let resumed = resume(&card.vault, a, &());
    assert!(matches!(resumed, Err(Error::OtherCard { .. })), "{:?}", resumed.map(|r| r.games));
    assert_eq!(token(&card), latest);
}

#[test]
fn destination_update_that_stopped_before_the_card_got_its_token_asks_again() {
    let card = remembered("es-de-linux");
    let old = token(&card);
    card.leave_out(card.kite);
    let plan = card.plan(&[card.kite]);
    let stop = Stop { at: 0, looks: AtomicU32::new(0) };
    assert!(write(&card.vault, plan, &stop).is_err());
    // The vault noted the new token, and the card kept the old one.
    let record = card.record().replacen(&token(&card), &old, 1);
    fs::write(card.card.join(RECORD), record).unwrap();
    let operation = card.vault.catalog.operations().unwrap()[0].id;
    assert!(matches!(resume(&card.vault, operation, &()), Err(Error::OtherCard { .. })));
    assert!(card.has(KITE));
}

#[test]
fn destination_update_that_stopped_before_its_destination_moved_never_offers_to_move_it_back() {
    let card = remembered("es-de-linux");
    card.leave_out(card.kite);
    let stop = Stop { at: 0, looks: AtomicU32::new(0) };
    assert!(write(&card.vault, card.plan(&[card.kite]), &stop).is_err());
    let operation = card.vault.catalog.operations().unwrap()[0].id;
    // The card was renamed, and the destination went along with its mark. A copy of it is at
    // the old place.
    let renamed = card.card.with_file_name("renamed");
    fs::rename(&card.card, &renamed).unwrap();
    move_here(&card.vault, card.destination, &renamed).unwrap();
    copy_tree(&renamed, &card.card);
    let refused = check_card(&card.vault, operation);
    let Err(Error::Refused(why)) = refused else { panic!("{refused:?}") };
    assert!(why.contains("renamed"), "{why}");
}

#[test]
fn destination_update_refused_for_another_mark_goes_on_once_the_person_says_this_is_the_card() {
    let card = remembered("es-de-linux");
    let old = token(&card);
    card.leave_out(card.kite);
    let plan = card.plan(&[card.kite]);
    let stop = Stop { at: 0, looks: AtomicU32::new(0) };
    assert!(write(&card.vault, plan, &stop).is_err());
    // The card kept the old mark, as a card put back from a backup has it.
    let record = card.record().replacen(&token(&card), &old, 1);
    fs::write(card.card.join(RECORD), record).unwrap();
    let operation = card.vault.catalog.operations().unwrap()[0].id;
    let Err(Error::OtherCard { destination, folder, .. }) = check_card(&card.vault, operation)
    else {
        panic!("the card was taken")
    };
    assert_eq!((destination, &folder), (card.destination, &card.card));

    // "This is the card": the destination takes the card's mark, and the update goes on.
    move_here(&card.vault, destination, &folder).unwrap();
    assert_eq!(token(&card), old);
    check_card(&card.vault, operation).unwrap();
    resume(&card.vault, operation, &()).unwrap();
    assert!(!card.has(KITE) && card.has(ORBIT));
    write(&card.vault, card.plan(&[]), &()).unwrap();
}

#[test]
fn destination_update_counts_a_game_at_a_new_place_as_changed_and_offers_its_old_copy() {
    const OLD: &str = "ROMs/gba/Orbit (old).gba";
    let card = remembered("es-de-linux");
    // The last export named the game otherwise.
    fs::rename(card.card.join(ORBIT), card.card.join(OLD)).unwrap();
    let record = card.record().replace(&format!("\t{ORBIT}\n"), &format!("\t{OLD}\n"));
    fs::write(card.card.join(RECORD), record).unwrap();

    let plan = card.plan(&[]);
    assert_eq!((titles(&plan, &plan.added), titles(&plan, &plan.changed)), (vec![], vec!["Orbit"]));
    let gone = &plan.gone[0];
    assert_eq!((plan.gone.len(), gone.chosen, &gone.files[..]), (1, true, &[OLD.to_string()][..]));
    assert!(plan.removed().is_empty());
    write(&card.vault, plan, &()).unwrap();
    assert!(card.has(OLD) && card.has(ORBIT));

    let plan = card.plan(&[card.orbit]);
    assert_eq!(plan.removed(), BTreeSet::from([OLD]));
    write(&card.vault, plan, &()).unwrap();
    assert!(!card.has(OLD) && card.has(ORBIT) && card.has(KITE));
    assert!(card.has("ES-DE/downloaded_media/gba/covers/Orbit.png"));
    assert!(card.plan(&[card.orbit]).gone.is_empty());
}

#[test]
fn destination_update_keeps_a_file_that_a_chosen_game_shares() {
    let card = remembered("es-de-linux");
    card.leave_out(card.kite);
    let cover = line(&card, KITE_COVER);
    let both = format!("{} {}", game_of(&card, KITE), game_of(&card, ORBIT));
    let shared = cover.replacen(&game_of(&card, KITE), &both, 1);
    fs::write(card.card.join(RECORD), card.record().replace(&cover, &shared)).unwrap();
    let plan = card.plan(&[card.kite]);
    assert_eq!(plan.removed(), BTreeSet::from([KITE]));
    write(&card.vault, plan, &()).unwrap();
    assert!(!card.has(KITE) && card.has(KITE_COVER));
}

#[test]
fn destination_update_keeps_the_files_of_no_game() {
    const BIOS: &str = "bios/gba_bios.bin";
    let card = remembered("es-de-linux");
    card.leave_out(card.kite);
    fixtures::write(&card.card, BIOS, b"bios");
    append(&card, &format!("{}\t4\t0\t\t\t\t{BIOS}", crate::hash::sha256_of(b"bios")));
    let plan = card.plan(&[card.kite]);
    assert_eq!(plan.removed(), BTreeSet::from([KITE, KITE_COVER]));
    write(&card.vault, plan, &()).unwrap();
    assert!(card.has(BIOS) && card.has("ES-DE/gamelists/gba/gamelist.xml"));
}

#[test]
fn destination_update_removes_a_picture_in_a_folder_of_its_own() {
    let card = remembered_with("es-de-linux", true);
    let pictures = card.card.with_file_name("pictures");
    assert!(pictures.join("gba/covers/Kite.png").is_file());
    card.leave_out(card.kite);
    let plan = card.plan(&[card.kite]);
    assert_eq!(plan.removed(), BTreeSet::from([KITE, KITE_COVER]));
    write(&card.vault, plan, &()).unwrap();
    assert!(!pictures.join("gba/covers/Kite.png").exists() && !card.has(KITE));
    assert!(pictures.join("gba/covers/Orbit.png").is_file());
    let record = fs::read_to_string(pictures.join(RECORD)).unwrap();
    assert!(!record.contains("Kite") && record.contains("Orbit"), "{record}");
}

#[test]
fn destination_update_never_takes_a_line_of_a_folder_that_lies_apart_now() {
    let card = remembered("es-de-linux");
    // The pictures go to a folder of their own from now on. The root's record still has those
    // that it held.
    let pictures = card.card.with_file_name("pictures");
    fs::create_dir(&pictures).unwrap();
    let apart = |remove: &[i64]| {
        let request = card.request(remove);
        let request = Request { folders: [(Part::Pictures, pictures.clone())].into(), ..request };
        planned(&card.vault, &on_device(&card.vault, request))
    };
    write(&card.vault, apart(&[]), &()).unwrap();
    assert!(pictures.join("gba/covers/Orbit.png").is_file());
    let plan = apart(&[card.orbit]);
    assert!(plan.removed().is_empty(), "{:?}", plan.gone);
    write(&card.vault, plan, &()).unwrap();
    assert!(pictures.join("gba/covers/Orbit.png").is_file());
}

#[test]
fn destination_update_takes_a_removed_game_off_the_persons_game_lists() {
    const WEEKEND: &str = "ES-DE/collections/custom-Weekend.cfg";
    let card = remembered("es-de-linux");
    let list = card.vault.catalog.new_list("Weekend", None).unwrap();
    card.vault.catalog.add_to_list(list, &[card.orbit, card.kite]).unwrap();
    let with_list = |remove: &[i64]| {
        let request = Request { game_lists: vec![list], ..card.request(remove) };
        planned(&card.vault, &on_device(&card.vault, request))
    };
    let listed = || fs::read_to_string(card.card.join(WEEKEND)).unwrap();
    write(&card.vault, with_list(&[]), &()).unwrap();
    card.leave_out(card.kite);
    // Without a yes Kite stays, and so does its entry.
    write(&card.vault, with_list(&[]), &()).unwrap();
    assert!(listed().contains("Kite.gba") && card.has(KITE), "{}", listed());
    write(&card.vault, with_list(&[card.kite]), &()).unwrap();
    assert!(!card.has(KITE));
    assert!(!listed().contains("Kite") && listed().contains("Orbit.gba"), "{}", listed());
}

#[test]
fn destination_update_keeps_writing_an_emulator_choice_and_unsets_one_taken_back() {
    const CONF: &str = "system/batocera.conf";
    let (dir, vault) = vault();
    let [orbit, _] = ["Orbit", "Kite"].map(|title| single(&vault, "psx", title, "chd"));
    let card = dir.path().join("card");
    fixtures::write(&card, CONF, b"global.ratio=4/3\n");
    let mut request = whole("batocera", &card, &["psx"]);
    request.emulators.consoles.insert("psx".into(), "libretro/swanstation".into());
    let (operation, _) = write(&vault, planned(&vault, &request), &()).unwrap();
    let destination = remember_export(&vault, operation, "Handheld").unwrap();
    let conf = || fs::read_to_string(card.join(CONF)).unwrap();
    let chosen = "global.ratio=4/3\npsx.core=swanstation\npsx.emulator=libretro\n";
    assert_eq!(conf(), chosen);

    // An update that removes Orbit keeps the console's choice.
    let mut choice = vault.catalog.destination(destination).unwrap().choice;
    choice.removed.push(orbit);
    vault.catalog.set_choice(destination, &choice).unwrap();
    let mut update = request_of(&vault, destination).unwrap();
    assert_eq!(update.emulators.consoles["psx"], "libretro/swanstation");
    update.update.as_mut().unwrap().remove = vec![orbit];
    let plan = planned(&vault, &update);
    assert_eq!(plan.gone.len(), 1);
    write(&vault, plan, &()).unwrap();
    assert!(!card.join("roms/psx/Orbit.chd").exists() && card.join("roms/psx/Kite.chd").exists());
    assert_eq!(conf(), chosen);
    assert!(planned(&vault, &request_of(&vault, destination).unwrap()).is_up_to_date());

    // Taken back, the choice is unset by the next update, and nothing is left to take back.
    choose_emulator(&vault, destination, "batocera", EmulatorFor::Console("psx".into()), None)
        .unwrap();
    write(&vault, planned(&vault, &request_of(&vault, destination).unwrap()), &()).unwrap();
    assert_eq!(conf(), "global.ratio=4/3\npsx.core=auto\npsx.emulator=auto\n");
    let app = vault.catalog.destination(destination).unwrap().apps.remove(0);
    assert!(app.emulators.is_empty(), "{:?}", app.emulators);
    assert!(planned(&vault, &request_of(&vault, destination).unwrap()).is_up_to_date());
}
