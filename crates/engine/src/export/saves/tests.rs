use super::*;
use crate::catalog::questions::QuestionState;
use crate::catalog::saves::{SaveCopy, SaveKind};
use crate::drive::Space;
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
    let found = crate::saves::files_in(&card.card.join("roms"), "roms", &()).unwrap().saves;
    let names = |_| Ok(crate::saves::Names::default());
    let back_up = |free| {
        let room = Some(Space { total: 100, free, block: 1 });
        crate::saves::back_up(&card.vault, "source:1", "Card", &found, names, true, room, &())
            .unwrap()
    };
    let back = back_up(5);
    assert_eq!((back.missing_bytes, back.unreadable.len(), back.recorded.backup), (4, 2, None));
    let back = back_up(9);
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

/// The first backup came before the game was in the vault, or the game left it and came again.
#[test]
fn a_save_without_a_game_is_linked_once_its_game_is_there_though_it_didnt_change() {
    let card = remembered("rocknix");
    card.play("roms/gba/Tide.srm", b"tide 1");
    card.bring();
    card.play("roms/gba/Tide.srm", b"tide 2");
    let back = card.bring();
    let loose = card.vault.catalog.backup_copies(back.backup.recorded.backup.unwrap()).unwrap();
    assert_eq!((loose[0].release, loose[0].newest), (None, true));

    let tide = card.vault.catalog.add_release(&one_file(&card.vault, "gba", "Tide", "gba"));
    let tide = tide.unwrap();
    let back = card.bring();
    // Nothing new was copied, so there is nothing to undo.
    assert_eq!(back.backup.recorded, Default::default());
    assert_eq!(card.newest(tide), [true, false]);
    let copies = card.copies(tide);
    assert_eq!(
        (card.bytes(&copies[0]), card.bytes(&copies[1])),
        (b"tide 2".into(), b"tide 1".into())
    );
    // From now on it is the game's save like any other.
    card.play("roms/gba/Tide.srm", b"tide 3");
    assert_eq!(card.bring().backup.recorded.questions, 0);
    assert_eq!(card.newest(tide), [true, false, false]);
}

#[test]
fn a_save_whose_name_two_games_had_is_linked_to_neither_later() {
    const OLD: &str = "roms/gba/Kite.gba";
    let card = remembered("rocknix");
    // The card has another game under the name that the update gives Kite.
    let record = card.card.join(".retro-vault-sync/manifest.tsv");
    let before = fs::read_to_string(&record).unwrap();
    let kite = before.lines().find(|line| line.ends_with(OLD)).unwrap();
    let orbit = before.lines().find(|line| line.ends_with("roms/gba/Orbit.gba")).unwrap();
    let swapped = orbit.replace("Orbit.gba", "Kite.gba");
    fs::write(&record, before.replace(kite, &swapped).replace(&format!("{orbit}\n"), "")).unwrap();
    card.play("roms/gba/Kite.srm", b"played as Orbit");
    let back = card.bring();
    let copies = card.vault.catalog.backup_copies(back.backup.recorded.backup.unwrap()).unwrap();
    assert_eq!(copies[0].release, None);

    // After the update only Kite has the name, and the save is still the other game's.
    fs::write(&record, before).unwrap();
    card.bring();
    assert!(card.copies(card.kite).is_empty() && card.copies(card.orbit).is_empty());
}

#[test]
fn a_memory_card_put_back_to_an_older_copy_is_followed_again_once_it_changes() {
    let card = remembered("es-de-linux");
    card.with_app("retroarch-linux");
    let mut last = 0;
    for bytes in [&b"card 1"[..], b"card 2", b"card 1", b"card 3"] {
        card.play(".config/retroarch/saves/pcsx-card2.mcd", bytes);
        let back = card.bring();
        assert_eq!(back.backup.recorded.questions, 0);
        last = back.backup.recorded.backup.unwrap_or(last);
    }
    let copies = card.vault.catalog.backup_copies(last).unwrap();
    assert_eq!((card.bytes(&copies[0]), copies[0].newest), (b"card 3".to_vec(), true));
}

#[test]
fn the_newest_copy_after_a_removal_is_none_that_a_question_doubts() {
    let card = remembered("rocknix");
    let played: Vec<u8> = (0..64).collect();
    let more: Vec<u8> = (1..65).collect();
    for bytes in [&played[..], &more, &[0; 64]] {
        card.play("roms/gba/Orbit.srm", bytes);
        card.bring();
    }
    let copies = card.copies(card.orbit);
    assert_eq!(card.newest(card.orbit), [false, true, false]);
    remove_save_copies(&card.vault, &[copies[1].id]).unwrap();
    assert_eq!(card.newest(card.orbit), [false, true]);
    // The question goes with the last copy that it could be newer than.
    remove_save_copies(&card.vault, &[copies[2].id]).unwrap();
    assert_eq!(card.newest(card.orbit), [true]);
    assert!(card.vault.catalog.questions(QuestionState::Open).unwrap().is_empty());
}

#[test]
fn undo_after_the_older_copy_was_removed_leaves_the_latest_of_the_others_the_newest() {
    let card = remembered("rocknix");
    let mut backup = 0;
    for bytes in [&b"level 1"[..], b"level 2", b"level 3"] {
        card.play("roms/gba/Orbit.srm", bytes);
        backup = card.bring().backup.recorded.backup.unwrap();
    }
    remove_save_copies(&card.vault, &[card.copies(card.orbit)[1].id]).unwrap();
    undo_backup(&card.vault, backup).unwrap();
    assert_eq!(card.newest(card.orbit), [true]);
}

#[test]
fn a_copy_that_a_question_asks_about_is_not_asked_about_twice() {
    let card = remembered("rocknix");
    let decks = ["Deck", "Second deck"].map(|name| {
        let place = card.dir.path().join(name);
        (export_to(&card.vault, &place, "rocknix", name), place)
    });
    card.play("roms/gba/Orbit.srm", b"played on the handheld");
    card.bring();
    for (destination, place) in &decks {
        fixtures::write(place, "roms/gba/Orbit.srm", b"played on the decks");
        bring(&card.vault, *destination, &()).unwrap();
    }
    assert_eq!(card.vault.catalog.questions(QuestionState::Open).unwrap().len(), 1);
}

#[test]
fn a_save_of_the_last_game_of_a_console_comes_when_the_update_drops_the_game() {
    let card = remembered("rocknix");
    let tide = card.vault.catalog.add_release(&one_file(&card.vault, "gb", "Tide", "gb")).unwrap();
    let mut apps = card.vault.catalog.destination(card.destination).unwrap().apps;
    let request = on_device(&card.vault, whole("rocknix", &card.card, &["gba", "gb"]));
    write(&card.vault, planned(&card.vault, &request), &()).unwrap();
    // The person chose only the other console since.
    apps[0].scope.systems = vec!["gba".into()];
    card.vault.catalog.set_apps(card.destination, &apps).unwrap();
    card.play("roms/gb/Tide.srm", b"tide battery");
    card.bring();
    assert_eq!(summary(&card.copies(tide)), [("Tide.srm", SaveKind::Save, true)]);
}

/// RetroArch names a save after the disc when it was started without the playlist.
#[test]
fn a_save_named_after_a_disc_that_stays_is_linked_and_no_renamed_game() {
    let (dir, vault) = vault();
    let discs = ["Voyage (Disc 1).chd", "Voyage (Disc 2).chd"].map(|name| {
        let file = crate::testing::put(
            &vault,
            crate::catalog::files::FileKind::Rom,
            &format!("roms/psx/Voyage/{name}"),
            name.as_bytes(),
        );
        (name, file)
    });
    let list = crate::testing::put(
        &vault,
        crate::catalog::files::FileKind::Rom,
        "roms/psx/Voyage/Voyage.m3u",
        b"Voyage (Disc 1).chd\nVoyage (Disc 2).chd\n",
    );
    let mut release = crate::testing::game("psx", "Voyage");
    use crate::catalog::releases::Role;
    release.parts.push(crate::testing::part("Voyage.m3u", list, Role::Playlist));
    for (at, (name, file)) in discs.into_iter().enumerate() {
        let mut disc = crate::testing::part(name, file, Role::Disc);
        disc.disc = Some(at as u32 + 1);
        release.parts.push(disc);
    }
    let voyage = vault.catalog.add_release(&release).unwrap();
    let card = dir.path().join("card");
    fs::create_dir_all(&card).unwrap();
    let request = on_device(&vault, whole("rocknix", &card, &["psx"]));
    let (operation, _) = write(&vault, planned(&vault, &request), &()).unwrap();
    let destination = remember_export(&vault, operation, "Handheld").unwrap();
    let place = walk(&card).into_iter().find(|path| path.contains("(Disc 1).chd")).unwrap();
    fixtures::write(&card, &place.replace(".chd", ".srm"), b"memory card");
    let back = bring(&vault, destination, &()).unwrap();
    assert_eq!(vault.catalog.save_copies(voyage).unwrap().len(), 1);
    assert!(back.backup.renamed.is_empty(), "{:?}", back.backup.renamed);
}

/// The files below a folder, with `/`.
fn walk(folder: &Path) -> Vec<String> {
    let scan = crate::scan::scan(folder, &()).unwrap();
    scan.files.into_iter().map(|file| file.path).collect()
}

/// D-119: a save that is a picture, as in a PSP's folder of a game, can have the bytes of a
/// cover.
#[test]
fn a_removed_picture_with_the_bytes_of_a_save_doesnt_take_the_save_to_the_bin() {
    let card = remembered("retroarch-linux");
    let [same, other] = [[1, 2, 3], [4, 5, 6]].map(|colour| fixtures::png(20, 20, colour).to_vec());
    card.play(".config/retroarch/saves/Kite.srm", &same);
    card.bring();
    let cover = formats::model::MediaType::Cover;
    for (name, bytes) in [("other.png", &other), ("same.png", &same)] {
        let picture = card.dir.path().join(name);
        fs::write(&picture, bytes).unwrap();
        crate::media::add(&card.vault, card.kite, cover, &picture, &()).unwrap();
    }
    let copy = card.copies(card.kite).remove(0);
    let game = card.vault.catalog.releases(&[card.kite]).unwrap().remove(0);
    let file = |link: &crate::catalog::releases::Media| {
        card.vault.catalog.files(&[link.file.id]).unwrap()[0].path.clone()
    };
    let link = game.media.iter().find(|link| file(link) == copy.path).unwrap();
    card.vault.catalog.remove_media(link.id).unwrap();
    crate::manage::bin_removed_media(&card.vault).unwrap();
    assert_eq!(card.copies(card.kite), std::slice::from_ref(&copy));
    assert_eq!(card.bytes(&copy), same);
}

/// What an export writes doesn't change with a backup, so no card waits for one.
#[test]
fn a_backup_its_answers_and_its_undo_make_no_destination_wait() {
    let card = remembered("retroarch-linux");
    let waiting = || card.vault.catalog.destinations_waiting().unwrap();
    assert_eq!(waiting(), 0);
    let save = ".config/retroarch/saves/Kite.srm";
    for bytes in [&b"level 1"[..], b"level 2", b"level 1"] {
        card.play(save, bytes);
        card.bring();
    }
    let open = card.vault.catalog.questions(QuestionState::Open).unwrap();
    assert_eq!((open.len(), waiting()), (1, 0));
    card.vault.catalog.answer(&[open[0].id], QuestionState::Accepted).unwrap();
    assert_eq!(waiting(), 0);
    card.play(save, b"level 3");
    let last = card.bring().backup.recorded.backup.unwrap();
    undo_backup(&card.vault, last).unwrap();
    assert_eq!(waiting(), 0);
}

#[test]
fn key_files_at_a_destination_stay_there_and_are_named() {
    let card = remembered("retroarch-linux");
    let saves = ".config/retroarch/saves";
    card.play(&format!("{saves}/Orbit.srm"), b"battery");
    card.play(&format!("{saves}/yuzu/keys/prod.keys"), b"master_key_00 = 00112233\n");
    let back = card.bring();
    assert_eq!((back.backup.found, back.backup.recorded.copies.len()), (1, 1));
    assert_eq!(back.keys, [format!("{saves}/yuzu/keys/prod.keys")]);
}

/// Undo of a backup takes the file away, and an older catalog that is put back knows it again.
#[test]
fn a_copy_whose_file_is_gone_gets_it_back_with_the_next_backup() {
    let card = remembered("rocknix");
    card.play("roms/gba/Orbit.srm", b"level 1");
    let backup = card.bring().backup.recorded.backup.unwrap();
    crate::backup::take(&card.vault).unwrap();
    undo_backup(&card.vault, backup).unwrap();
    let root = card.vault.root().to_path_buf();
    let Card { dir, vault, card: place, destination, kite, orbit } = card;
    drop(vault);
    let taken = crate::backup::list(&root).unwrap().remove(0);
    let mut vault = crate::backup::restore(&root, &taken).unwrap();
    vault.bin = fixtures::bin;
    let card = Card { dir, vault, card: place, destination, kite, orbit };

    let copy = card.copies(orbit).remove(0);
    assert!(!card.vault.resolve(&copy.path).unwrap().exists());
    let back = card.bring().backup;
    assert_eq!((back.found, back.in_vault, back.recorded.copies.len()), (1, 1, 0));
    assert_eq!(card.bytes(&copy), b"level 1");
}

#[test]
fn a_save_whose_copy_the_person_removed_stays_out_and_doesnt_count_as_in_the_vault() {
    let card = remembered("rocknix");
    card.play("roms/gba/Orbit.srm", b"level 1");
    card.play("roms/gba/Kite.srm", b"kite");
    assert_eq!(card.bring().backup.in_vault, 2);
    remove_save_copies(&card.vault, &[card.copies(card.orbit)[0].id]).unwrap();
    let back = card.bring().backup;
    assert_eq!((back.found, back.in_vault), (2, 1));
    assert!(card.copies(card.orbit).is_empty());
}

/// Without a playlist, RetroArch gives each disc a memory card of its own.
#[test]
fn the_memory_cards_of_two_discs_are_two_saves() {
    let card = remembered("rocknix");
    let discs = ["Voyage (Disc 1)", "Voyage (Disc 2)"];
    for disc in discs {
        fixtures::write(card.dir.path(), &format!("cards/{disc}.srm"), disc.as_bytes());
    }
    let found = saves::files_in(&card.dir.path().join("cards"), "cards", &()).unwrap().saves;
    let names = |_| {
        let mut names = Names::default();
        for disc in discs {
            names.add(GameName {
                release: card.orbit,
                system: "psx".into(),
                name: format!("{disc}.chd"),
                hints: vec!["psx".into()],
                current: true,
            });
        }
        Ok(names)
    };
    let back = saves::back_up(&card.vault, "source:9", "x", &found, names, true, None, &());
    assert_eq!(back.unwrap().recorded.questions, 0);
    assert_eq!(card.newest(card.orbit), [true, true]);
}

#[test]
fn saves_of_recalbox_come_from_its_console_folders_and_those_of_other_emulators_are_named() {
    let card = remembered("recalbox-10.1");
    card.play("saves/gba/Orbit.srm", b"battery");
    card.play("saves/gba/Orbit.state1", b"state");
    card.play("saves/psp/PPSSPP/SYSTEM/keys.srm", b"standalone");
    let back = card.bring();
    assert_eq!((back.backup.found, back.no_place), (2, false));
    assert_eq!(back.left_out, ["saves/psp/PPSSPP"]);
    assert_eq!(
        summary(&card.copies(card.orbit)),
        [("Orbit.srm", SaveKind::Save, true), ("Orbit.state1", SaveKind::State, true)]
    );
}

/// Cannoli keeps the states of a game in a folder with the game's name.
#[test]
fn saves_and_states_of_cannoli_are_linked_to_their_game() {
    let card = remembered("cannoli");
    card.play("Saves/GBA/Orbit.srm", b"battery");
    card.play("Save States/GBA/Orbit/Orbit.state", b"state");
    card.play("Save States/GBA/Orbit/Orbit.state.png", b"a picture of the state");
    card.bring();
    assert_eq!(
        summary(&card.copies(card.orbit)),
        [("Orbit.srm", SaveKind::Save, true), ("Orbit.state", SaveKind::State, true)]
    );
}

/// Its emulators lie anywhere, or a server has the saves. A folder that looks like one of saves
/// may be anybody's.
#[test]
fn a_launcher_whose_saves_no_rule_knows_is_not_searched_and_the_backup_says_so() {
    for target in ["launchbox", "attract-mode", "hyperspin", "retrofe", "romm", "daijisho"] {
        let card = remembered(target);
        for folder in ["saves", "Saves/gba", "roms/gba", "ROMs/gba"] {
            card.play(&format!("{folder}/Orbit.srm"), b"battery");
        }
        let back = card.bring();
        assert_eq!((back.backup.found, back.no_place), (0, true), "{target}");
    }
}
