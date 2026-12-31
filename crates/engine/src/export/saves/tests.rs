use super::*;
use crate::catalog::questions::QuestionState;
use crate::catalog::saves::{SaveCopy, SaveKind};
use crate::export::destinations::remember_export;
use crate::export::testing::{on_device, one_file, planned, whole, write};
use crate::manage::{remove_save_copies, undo_backup};
use crate::testing::vault;
use fixtures::Snapshot;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

struct Card {
    dir: TempDir,
    vault: Vault,
    card: PathBuf,
    destination: i64,
    kite: i64,
    orbit: i64,
}

/// Two games of the Game Boy Advance exported to a card that the vault remembers.
fn remembered(target: &str) -> Card {
    let (dir, vault) = vault();
    let [kite, orbit] = ["Kite", "Orbit"]
        .map(|title| vault.catalog.add_release(&one_file(&vault, "gba", title, "gba")).unwrap());
    let card = dir.path().join("card");
    let destination = export_to(&vault, &card, target, "Handheld");
    Card { dir, vault, card, destination, kite, orbit }
}

fn export_to(vault: &Vault, card: &Path, target: &str, name: &str) -> i64 {
    fs::create_dir_all(card).unwrap();
    let request = on_device(vault, whole(target, card, &["gba"]));
    let (operation, _) = write(vault, planned(vault, &request), &()).unwrap();
    remember_export(vault, operation, name).unwrap()
}

impl Card {
    fn bring(&self) -> SavesBack {
        bring(&self.vault, self.destination, &()).unwrap()
    }

    fn play(&self, path: &str, bytes: &[u8]) {
        fixtures::write(&self.card, path, bytes);
    }

    fn with_app(&self, target: &str) {
        let mut apps = self.vault.catalog.destination(self.destination).unwrap().apps;
        apps.push(super::super::Request { target: target.into(), ..apps[0].clone() });
        self.vault.catalog.set_apps(self.destination, &apps).unwrap();
    }

    fn copies(&self, game: i64) -> Vec<SaveCopy> {
        self.vault.catalog.save_copies(game).unwrap()
    }

    fn newest(&self, game: i64) -> Vec<bool> {
        self.copies(game).iter().map(|copy| copy.newest).collect()
    }

    /// The bytes of a copy in the vault.
    fn bytes(&self, copy: &SaveCopy) -> Vec<u8> {
        fs::read(self.vault.resolve(&copy.path).unwrap()).unwrap()
    }
}

fn summary(copies: &[SaveCopy]) -> Vec<(&str, SaveKind, bool)> {
    let mut found: Vec<_> =
        copies.iter().map(|copy| (copy.name.as_str(), copy.kind, copy.newest)).collect();
    found.sort();
    found
}

#[test]
fn saves_of_es_de_with_retroarch_come_into_the_vault_and_the_card_stays_as_it_was() {
    let card = remembered("es-de-linux");
    card.with_app("retroarch-linux");
    card.play(".config/retroarch/saves/Orbit.srm", b"orbit battery");
    card.play(".config/retroarch/states/Orbit.state1", b"orbit state");
    card.play(".config/retroarch/states/Orbit.state1.png", b"a picture of the state");
    // A save that the app can't place.
    card.play(".config/retroarch/saves/Stranger.srm", b"someone else");
    let before = Snapshot::take(&card.card);

    let back = card.bring();
    assert!(before.diff(&Snapshot::take(&card.card)).is_empty(), "the card changed");
    let recorded = &back.backup.recorded;
    assert_eq!((back.backup.found, recorded.copies.len(), recorded.questions), (3, 3, 0));
    let copies = card.copies(card.orbit);
    assert_eq!(
        summary(&copies),
        [("Orbit.srm", SaveKind::Save, true), ("Orbit.state1", SaveKind::State, true)]
    );
    let battery = copies.iter().find(|copy| copy.kind == SaveKind::Save).unwrap();
    assert_eq!(card.bytes(battery), b"orbit battery");
    assert_eq!(battery.came_from, "Handheld");
    assert_eq!(battery.found_at, ".config/retroarch/saves/Orbit.srm");
    let sha256 = crate::hash::sha256_of(b"orbit battery");
    assert_eq!(battery.path, format!("saves/{}/{}", &sha256[..2], &sha256[..16]));
    assert!(card.copies(card.kite).is_empty());
    // Kept as one of no single game.
    let all = card.vault.catalog.backup_copies(recorded.backup.unwrap()).unwrap();
    let stranger = all.iter().find(|copy| copy.name == "Stranger.srm").unwrap();
    assert_eq!((stranger.release, stranger.system.as_str()), (None, "unknown"));

    // Nothing changed there: nothing new, and no backup to undo.
    let again = card.bring();
    assert_eq!((again.backup.found, again.backup.recorded.backup), (3, None));
    assert!(before.diff(&Snapshot::take(&card.card)).is_empty(), "the card changed");
}

#[test]
fn saves_of_a_handheld_named_after_the_whole_file_are_linked_to_their_game() {
    let card = remembered("minui");
    let folder = fs::read_dir(card.card.join("Roms")).unwrap().next().unwrap().unwrap();
    let console = folder.file_name().to_string_lossy().into_owned();
    // MinUI's save folder is the text in the brackets of the console's folder.
    let tag = console.rsplit_once('(').unwrap().1.trim_end_matches(')').to_string();
    card.play(&format!("Saves/{tag}/Kite.gba.sav"), b"kite battery");
    card.play(".userdata/miyoomini/gpsp/Kite.gba.st0", b"kite state");
    card.play(".userdata/miyoomini/gpsp/settings.cfg", b"not a save");
    let before = Snapshot::take(&card.card);
    card.bring();
    assert!(before.diff(&Snapshot::take(&card.card)).is_empty(), "the card changed");
    assert_eq!(
        summary(&card.copies(card.kite)),
        [("Kite.gba.sav", SaveKind::Save, true), ("Kite.gba.st0", SaveKind::State, true)]
    );
    assert!(card.copies(card.orbit).is_empty());
}

#[test]
fn saves_of_a_game_that_the_update_renames_are_linked_by_the_name_on_the_card_and_named() {
    const OLD: &str = "roms/gba/Orbit (old).gba";
    let card = remembered("rocknix");
    // The last export named the game otherwise, and the save has that name.
    fs::rename(card.card.join("roms/gba/Orbit.gba"), card.card.join(OLD)).unwrap();
    let record = card.card.join(".retro-vault-sync/manifest.tsv");
    let text = fs::read_to_string(&record).unwrap();
    fs::write(&record, text.replace("\troms/gba/Orbit.gba\n", &format!("\t{OLD}\n"))).unwrap();
    card.play("roms/gba/Orbit (old).srm", b"orbit battery");
    card.play("roms/gba/Kite.srm", b"kite battery");

    let back = card.bring();
    assert_eq!(summary(&card.copies(card.orbit)), [("Orbit (old).srm", SaveKind::Save, true)]);
    assert_eq!(back.backup.renamed, [(card.orbit, "roms/gba/Orbit (old).srm".to_string())]);
    assert_eq!(summary(&card.copies(card.kite)), [("Kite.srm", SaveKind::Save, true)]);
}

#[test]
fn saves_changed_twice_keep_every_copy_and_the_last_one_is_the_newest() {
    let card = remembered("rocknix");
    for bytes in [&b"level 1"[..], b"level 2", b"level 3"] {
        card.play("roms/gba/Orbit.srm", bytes);
        let back = card.bring();
        assert_eq!((back.backup.recorded.copies.len(), back.backup.recorded.questions), (1, 0));
    }
    let copies = card.copies(card.orbit);
    let bytes: Vec<Vec<u8>> = copies.iter().map(|copy| card.bytes(copy)).collect();
    assert_eq!(bytes, [b"level 3".to_vec(), b"level 2".to_vec(), b"level 1".to_vec()]);
    assert_eq!(card.newest(card.orbit), [true, false, false]);

    // Back to bytes of an older copy: the save was put back, or the game started over. No copy
    // is added, and a question asks whether that one is the newest now.
    card.play("roms/gba/Orbit.srm", b"level 2");
    let back = card.bring();
    assert_eq!((back.backup.recorded.copies.len(), back.backup.recorded.questions), (0, 1));
    assert_eq!(card.newest(card.orbit), [true, false, false]);
    let open = card.vault.catalog.questions(QuestionState::Open).unwrap();
    card.vault.catalog.answer(&[open[0].id], QuestionState::Accepted).unwrap();
    assert_eq!(card.newest(card.orbit), [false, true, false]);
}

#[test]
fn a_blank_or_much_smaller_save_is_a_question_and_the_newest_stays() {
    let card = remembered("rocknix");
    let played: Vec<u8> = (0..64).collect();
    card.play("roms/gba/Orbit.srm", &played);
    card.play("roms/gba/Kite.srm", &played);
    card.bring();
    // Deleted on the card, and the game made a new one.
    card.play("roms/gba/Orbit.srm", &[0xFF; 64]);
    card.play("roms/gba/Kite.srm", &played[..10]);
    let back = card.bring();
    assert_eq!((back.backup.recorded.copies.len(), back.backup.recorded.questions), (2, 2));
    assert_eq!(card.newest(card.orbit), [false, true]);
    assert_eq!(card.newest(card.kite), [false, true]);
    assert_eq!(card.copies(card.orbit).iter().filter(|copy| copy.asked).count(), 1);
}

#[test]
fn a_save_in_the_folder_of_another_console_is_no_save_of_a_game_of_this_name() {
    let card = remembered("knulli");
    card.play("saves/snes/Orbit.srm", b"another orbit");
    card.play("saves/gba/Orbit.srm", b"this orbit");
    let back = card.bring();
    assert_eq!(back.backup.recorded.copies.len(), 2);
    let copies = card.copies(card.orbit);
    assert_eq!(copies.iter().map(|copy| card.bytes(copy)).collect::<Vec<_>>(), [b"this orbit"]);
    let all = card.vault.catalog.backup_copies(back.backup.recorded.backup.unwrap()).unwrap();
    let other = all.iter().find(|copy| copy.found_at == "saves/snes/Orbit.srm").unwrap();
    assert_eq!((other.release, other.system.as_str()), (None, "snes"));
}

#[test]
fn saves_of_two_cores_are_two_saves_of_the_game() {
    let card = remembered("es-de-linux");
    card.with_app("retroarch-linux");
    card.play(".config/retroarch/saves/mGBA/Orbit.srm", b"mgba 1");
    card.play(".config/retroarch/saves/gpSP/Orbit.srm", b"gpsp 1");
    let back = card.bring();
    assert_eq!((back.backup.recorded.copies.len(), back.backup.recorded.questions), (2, 0));
    assert_eq!(card.newest(card.orbit), [true, true]);
    card.play(".config/retroarch/saves/mGBA/Orbit.srm", b"mgba 2");
    let back = card.bring();
    assert_eq!((back.backup.recorded.copies.len(), back.backup.recorded.questions), (1, 0));
    let copies = card.copies(card.orbit);
    let newest: Vec<(&str, bool)> =
        copies.iter().map(|copy| (copy.found_at.as_str(), copy.newest)).collect();
    assert_eq!(
        newest,
        [
            (".config/retroarch/saves/mGBA/Orbit.srm", true),
            (".config/retroarch/saves/mGBA/Orbit.srm", false),
            (".config/retroarch/saves/gpSP/Orbit.srm", true),
        ]
    );
}

#[test]
fn a_save_that_cant_be_copied_is_named_and_the_others_come_into_the_vault() {
    let card = remembered("rocknix");
    card.play("roms/gba/Orbit.srm", b"orbit");
    card.play("roms/gba/Kite.srm", b"kite");
    // The vault's drive refuses the copy's folder.
    let sha256 = crate::hash::sha256_of(b"orbit");
    let blocked = card.vault.resolve(&format!("saves/{}", &sha256[..2])).unwrap();
    fs::create_dir_all(blocked.parent().unwrap()).unwrap();
    fs::write(&blocked, b"in the way").unwrap();
    let back = card.bring();
    assert_eq!(back.backup.unreadable, ["roms/gba/Orbit.srm"]);
    assert_eq!((card.copies(card.orbit).len(), card.copies(card.kite).len()), (0, 1));

    // The next backup tries again.
    fs::remove_file(&blocked).unwrap();
    let back = card.bring();
    assert!(back.backup.unreadable.is_empty());
    assert_eq!(card.copies(card.orbit).len(), 1);
}

#[test]
fn saves_that_dont_fit_on_the_vaults_drive_are_named_and_none_is_copied() {
    let card = remembered("rocknix");
    card.play("roms/gba/Orbit.srm", b"orbit");
    card.play("roms/gba/Kite.srm", b"kite");
    let found = crate::saves::files_in(&card.card.join("roms"), "roms", &()).unwrap();
    let names = |_| Ok(crate::saves::Names::default());
    let back_up = |room| {
        crate::saves::back_up(&card.vault, "source:1", "Card", &found, names, true, room, &())
            .unwrap()
    };
    let back = back_up(Some(5));
    assert_eq!((back.missing_bytes, back.unreadable.len(), back.recorded.backup), (4, 2, None));
    let back = back_up(Some(9));
    assert_eq!((back.missing_bytes, back.recorded.copies.len()), (0, 2));
}

#[test]
fn two_games_with_the_same_bytes_share_a_file_named_after_neither() {
    let card = remembered("rocknix");
    card.play("roms/gba/Orbit.srm", &[0xFF; 32]);
    card.play("roms/gba/Kite.srm", &[0xFF; 32]);
    card.bring();
    let (orbit, kite) = (&card.copies(card.orbit)[0], &card.copies(card.kite)[0]);
    assert_eq!(orbit.path, kite.path);
    assert!(!orbit.path.contains("Orbit") && !orbit.path.contains("Kite"), "{}", orbit.path);
}

#[test]
fn a_backup_cant_be_undone_after_an_answer_about_its_saves() {
    let card = remembered("rocknix");
    let other = card.dir.path().join("other");
    let second = export_to(&card.vault, &other, "rocknix", "Deck");
    card.play("roms/gba/Orbit.srm", b"played on the handheld");
    card.bring();
    fixtures::write(&other, "roms/gba/Orbit.srm", b"played on the deck");
    let backup = bring(&card.vault, second, &()).unwrap().backup.recorded.backup.unwrap();
    let open = card.vault.catalog.questions(QuestionState::Open).unwrap();
    card.vault.catalog.answer(&[open[0].id], QuestionState::Accepted).unwrap();
    assert!(undo_backup(&card.vault, backup).is_err());
    assert_eq!(card.newest(card.orbit), [true, false]);
}

#[test]
fn saves_changed_at_two_destinations_are_a_question_and_both_copies_stay() {
    let card = remembered("rocknix");
    let other = card.dir.path().join("other");
    let second = export_to(&card.vault, &other, "rocknix", "Deck");
    card.play("roms/gba/Orbit.srm", b"played on the handheld");
    card.bring();
    // Played on the other device without the handheld's save: nothing says which is newer.
    fixtures::write(&other, "roms/gba/Orbit.srm", b"played on the deck");
    let back = bring(&card.vault, second, &()).unwrap();
    assert_eq!(back.backup.recorded.questions, 1);
    let copies = card.copies(card.orbit);
    let shown: Vec<(&str, bool, bool)> =
        copies.iter().map(|copy| (copy.came_from.as_str(), copy.newest, copy.asked)).collect();
    assert_eq!(shown, [("Deck", false, true), ("Handheld", true, false)]);

    // A yes makes the deck's copy the newest. Undo takes the answer back.
    let open = card.vault.catalog.questions(QuestionState::Open).unwrap();
    assert_eq!(open.len(), 1);
    card.vault.catalog.answer(&[open[0].id], QuestionState::Accepted).unwrap();
    assert_eq!(card.newest(card.orbit), [true, false]);
    let change = card.vault.catalog.last_change().unwrap().unwrap();
    crate::manage::undo(&card.vault, change.id).unwrap();
    assert_eq!(card.newest(card.orbit), [false, true]);
    card.vault.catalog.answer(&[open[0].id], QuestionState::Accepted).unwrap();

    // The handheld changed since, and so did the vault's newest copy: another question.
    card.play("roms/gba/Orbit.srm", b"played on the handheld again");
    assert_eq!(card.bring().backup.recorded.questions, 1);
    // Only the deck changed: its copy is the newest, without a question.
    fixtures::write(&other, "roms/gba/Orbit.srm", b"played on the deck again");
    let back = bring(&card.vault, second, &()).unwrap();
    assert_eq!(back.backup.recorded.questions, 0);
    let copies = card.copies(card.orbit);
    assert_eq!((copies.len(), copies[0].came_from.as_str(), copies[0].newest), (4, "Deck", true));
}

#[test]
fn saves_of_one_backup_leave_the_vault_with_undo_and_come_back_with_the_next() {
    let card = remembered("rocknix");
    card.play("roms/gba/Orbit.srm", b"level 1");
    card.bring();
    card.play("roms/gba/Orbit.srm", b"level 2");
    card.play("roms/gba/Kite.srm", b"kite");
    let back = card.bring();
    let backup = back.backup.recorded.backup.unwrap();
    let path = card.copies(card.kite)[0].path.clone();
    let before = Snapshot::take(&card.card);

    // An older backup can't be taken back while a later one stands.
    let first = card.copies(card.orbit)[1].backup;
    assert!(undo_backup(&card.vault, first).is_err());
    undo_backup(&card.vault, backup).unwrap();
    assert!(before.diff(&Snapshot::take(&card.card)).is_empty(), "the card changed");
    assert!(card.copies(card.kite).is_empty());
    assert_eq!(summary(&card.copies(card.orbit)), [("Orbit.srm", SaveKind::Save, true)]);
    assert!(!card.vault.resolve(&path).unwrap().exists());
    assert!(card.dir.path().join("bin").exists());

    // The saves are still on the card, so the next backup copies them again.
    assert_eq!(card.bring().backup.recorded.copies.len(), 2);
    assert_eq!(card.copies(card.orbit).len(), 2);
}

#[test]
fn saves_stay_in_the_vault_until_the_person_removes_a_copy() {
    let card = remembered("rocknix");
    card.play("roms/gba/Orbit.srm", b"level 1");
    card.bring();
    card.play("roms/gba/Orbit.srm", b"level 2");
    card.bring();
    // The save leaves the card, and the destination is forgotten: the copies stay.
    fs::remove_file(card.card.join("roms/gba/Orbit.srm")).unwrap();
    card.bring();
    card.vault.catalog.forget_destination(card.destination).unwrap();
    let copies = card.copies(card.orbit);
    assert_eq!(copies.len(), 2);

    remove_save_copies(&card.vault, &[copies[0].id]).unwrap();
    let left = card.copies(card.orbit);
    assert_eq!((left.len(), left[0].newest), (1, true));
    assert!(!card.vault.resolve(&copies[0].path).unwrap().exists());
    assert_eq!(card.bytes(&left[0]), b"level 1");
}

#[test]
fn saves_states_stay_out_when_the_person_says_so_and_unconfirmed_folders_are_named() {
    let card = remembered("knulli");
    card.vault.catalog.set_save_states(card.destination, false).unwrap();
    card.play("saves/gba/Orbit.srm", b"battery");
    card.play("saves/gba/Orbit.state1", b"state");
    // Where a standalone emulator keeps its saves is unconfirmed.
    card.play("saves/gba/mgba/Orbit.sav", b"standalone");
    let back = card.bring();
    assert_eq!((back.backup.found, back.backup.states_left), (1, 1));
    assert_eq!(back.left_out, ["saves/gba/mgba"]);
    assert_eq!(summary(&card.copies(card.orbit)), [("Orbit.srm", SaveKind::Save, true)]);
}
