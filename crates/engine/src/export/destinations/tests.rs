use super::*;
use crate::backup;
use crate::catalog::MIGRATIONS;
use crate::catalog::destinations::Waiting;
use crate::catalog::edits::Edit;
use crate::catalog::files::{FileKind, Status};
use crate::catalog::undo::ImportChanges;
use crate::export::journal::begin;
use crate::export::place::Part;
use crate::export::testing::{on_device, planned, single, whole, write};
use crate::export::write::run;
use crate::testing::{self, vault};
use fixtures::Snapshot;
use formats::model::{Field, MediaType};
use rusqlite::Connection;
use std::fs;
use std::path::PathBuf;
use tempfile::TempDir;

/// A vault with two games of the Game Boy Advance and one of the SNES, exported in part to a card
/// in `one/card`.
fn exported() -> (TempDir, Vault, PathBuf, i64) {
    let (dir, vault) = vault();
    single(&vault, "gba", "Orbit", "gba");
    single(&vault, "gba", "Kite", "gba");
    single(&vault, "snes", "Comet", "sfc");
    let card = dir.path().join("one/card");
    fs::create_dir_all(&card).unwrap();
    let (operation, _) =
        write(&vault, planned(&vault, &whole("es-de-linux", &card, &["gba"])), &()).unwrap();
    (dir, vault, card, operation)
}

/// The card as if it were a drive of its own, mounted at the folder above it.
fn mounted(vault: &Vault, card: &Path, id: &str) -> Volume {
    let volume = Volume { id: id.into(), mount: card.parent().unwrap().into() };
    if let Some(found) = vault.catalog.destinations().unwrap().first() {
        let token = found.token.as_deref();
        vault.catalog.move_destination(found.id, &volume, card, token).unwrap();
    }
    volume
}

/// Exports the Game Boy Advance again, with a new game so that there is something to write.
fn export_again(vault: &Vault, card: &Path, title: &str) {
    single(vault, "gba", title, "gba");
    write(vault, planned(vault, &whole("es-de-linux", card, &["gba"])), &()).unwrap();
}

fn token(card: &Path) -> Option<String> {
    match header(card) {
        Header::Written { token, .. } => token,
        other => panic!("{other:?}"),
    }
}

fn real_id(card: &Path) -> String {
    drive::volume(card).unwrap().id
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

/// The titles of the games that the next export of a destination would take.
fn titles(vault: &Vault, id: i64) -> Vec<String> {
    let destination = vault.catalog.destination(id).unwrap();
    let scope = vault.catalog.scope_of(&destination.choice).unwrap();
    let request = Request { scope, ..destination.apps[0].clone() };
    let mut titles: Vec<String> =
        planned(vault, &request).games.into_iter().map(|game| game.title).collect();
    titles.sort();
    titles
}

#[test]
fn an_export_of_a_vault_from_before_remembered_destinations_can_be_remembered_and_asks_once() {
    let (_dir, vault, card, operation) = exported();
    // The vault, its export and the card as an earlier version left them.
    let header = format!("retro-vault-sync manifest 2\t{}", vault.id());
    let record = card.join(".retro-vault-sync/manifest.tsv");
    let text = fs::read_to_string(&record).unwrap();
    // Its lines didn't say which apps need a file.
    let lines = text.lines().skip(1).map(|line| {
        let mut cells: Vec<&str> = line.splitn(7, '\t').collect();
        cells.remove(5);
        cells.join("\t") + "\n"
    });
    fs::write(&record, format!("{header}\n{}", lines.collect::<String>())).unwrap();
    let root = vault.root().to_path_buf();
    drop(vault);
    let old = Connection::open(root.join("library.sqlite")).unwrap();
    crate::testing::back_to_before(&old, "CREATE TABLE destinations");
    old.execute_batch("UPDATE operations SET plan = json_remove(plan, '$.token');").unwrap();
    drop(old);

    let vault = Vault::open(&root).unwrap();
    let before = Snapshot::take(&card);
    let id = remember_export(&vault, operation, " Handheld ").unwrap();
    let destination = vault.catalog.destination(id).unwrap();
    assert_eq!((destination.name.as_str(), destination.root.as_path()), ("Handheld", &*card));
    assert_eq!((destination.apps[0].target.as_str(), destination.token), ("es-de-linux", None));
    assert_eq!(destination.choice.rules, [Rule::System { system: "gba".into() }]);
    assert_eq!(titles(&vault, id), ["Kite", "Orbit"]);
    // Nothing proves which card it is, so the person is asked.
    assert_eq!(recognise(&vault, &card).unwrap(), Found::Copy { of: id });
    assert_eq!(move_here(&vault, id, &card).unwrap(), Vec::<PathBuf>::new());
    assert_eq!(recognise(&vault, &card).unwrap(), Found::Copy { of: id });
    // Remembering, knowing it again and the answer wrote nothing there.
    assert!(before.diff(&Snapshot::take(&card)).is_empty());
    let again = remember_export(&vault, operation, "Again");
    assert!(matches!(again, Err(Error::Refused(_))), "{again:?}");

    // The next export gives the card a token, and one more yes makes it known.
    export_again(&vault, &card, "Lantern");
    assert_eq!(recognise(&vault, &card).unwrap(), Found::Copy { of: id });
    move_here(&vault, id, &card).unwrap();
    assert_eq!(recognise(&vault, &card).unwrap(), Found::Remembered(id));
}

#[test]
fn a_new_favourite_belongs_to_a_destination_of_favourites_only() {
    let (_dir, vault, _card, operation) = exported();
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    let choice = Choice { rules: vec![Rule::Favourites], ..Choice::default() };
    vault.catalog.set_choice(id, &choice).unwrap();
    assert_eq!(titles(&vault, id), Vec::<String>::new());

    let comet = vault.catalog.list_ids(&Default::default(), Default::default(), false).unwrap()[0];
    let later = single(&vault, "gba", "Lantern", "gba");
    let favourite = |id| vault.catalog.edit(&[id], Field::Favorite, &Edit::Set("true".into()));
    favourite(later).unwrap();
    favourite(comet).unwrap();
    assert_eq!(titles(&vault, id), ["Comet", "Lantern"]);
}

#[test]
fn a_clone_with_the_same_drive_id_stays_a_copy_after_an_export_to_it() {
    for export_to_clone in [true, false] {
        let (dir, vault, card, operation) = exported();
        let id = remember_export(&vault, operation, "Handheld").unwrap();
        let here = mounted(&vault, &card, &real_id(&card));
        // A clone made with dd, or a card flashed from one image: the same id, another mount.
        let clone = dir.path().join("two/card");
        copy_tree(&card, &clone);
        let twin = Volume { id: here.id.clone(), mount: dir.path().join("two") };
        let found = |folder: &Path, on: &Volume| recognise_on(&vault, folder, on).unwrap();
        // A clone made after the last export is told apart only while the card is there.
        assert_eq!(found(&clone, &twin), Found::Twin { of: id });
        fs::rename(&card, dir.path().join("away")).unwrap();
        assert_eq!(found(&clone, &twin), Found::Remembered(id));
        fs::rename(dir.path().join("away"), &card).unwrap();

        let (exported_to, other) = if export_to_clone { (&clone, &card) } else { (&card, &clone) };
        export_again(&vault, exported_to, "Lantern");
        // The destination stays with its own card, whichever of them the export went to.
        let is_known = || {
            assert_eq!(found(&card, &here), Found::Remembered(id));
            assert_eq!(found(&clone, &twin), Found::Copy { of: id });
            assert_eq!(card_of(&vault, id), Card::Ready);
            assert_eq!(vault.catalog.destination(id).unwrap().root, card);
        };
        is_known();
        export_again(&vault, other, "Pebble");
        is_known();
        // Also while its own card is away.
        fs::rename(&card, dir.path().join("away")).unwrap();
        assert_eq!(found(&clone, &twin), Found::Copy { of: id });
    }
}

#[test]
fn a_copy_gets_a_mark_of_its_own_and_is_remembered_beside_the_first_card() {
    for (same_id, new_game) in [(true, true), (true, false), (false, true), (false, false)] {
        let (dir, vault, card, operation) = exported();
        let id = remember_export(&vault, operation, "Handheld").unwrap();
        // The card is on a drive at `one`, and the copy of its image on another at `two`.
        let real = mounted(&vault, &card, &real_id(&card)).id;
        let clone = dir.path().join("two/card");
        copy_tree(&card, &clone);
        let mark = token(&card);
        if !same_id {
            let volume = Volume { id: "1A2B-3C4D".into(), mount: dir.path().join("one") };
            vault.catalog.move_destination(id, &volume, &card, mark.as_deref()).unwrap();
        }
        // "It's a copy": an export once, also when every game is there already.
        if new_game {
            single(&vault, "gba", "Lantern", "gba");
        }
        let plan = planned(&vault, &whole("es-de-linux", &clone, &["gba"]));
        assert!(!plan.is_up_to_date());
        let (once, _) = write(&vault, plan, &()).unwrap();
        assert_ne!(token(&clone), mark);
        assert_eq!(vault.catalog.destination(id).unwrap().token, mark);

        // "Remember this card too", with the drives as they are mounted.
        let mount = dir.path().join("two");
        let destinations = vault.catalog.destinations().unwrap();
        let here = Volume { id: real, mount };
        free(&destinations, None, &clone, &here, token(&clone).as_deref()).unwrap();
        assert!(free(&destinations, None, &clone, &here, None).is_err() || !same_id);
        let second = remember_export(&vault, once, "Second").unwrap();
        assert_eq!(recognise(&vault, &clone).unwrap(), Found::Remembered(second));
        assert_eq!(vault.catalog.destination(id).unwrap().token, mark);
        assert_eq!(vault.catalog.destination(second).unwrap().token, token(&clone));
        // The first one's games are counted as before.
        assert_eq!(vault.catalog.waiting(id).unwrap().added, usize::from(new_game));
        assert_eq!(vault.catalog.waiting(second).unwrap(), Waiting::default());

        // Now each knows its own card at a new place, too.
        let moved = dir.path().join("three/card");
        fs::create_dir_all(moved.parent().unwrap()).unwrap();
        fs::rename(&clone, &moved).unwrap();
        assert_eq!(recognise(&vault, &moved).unwrap(), Found::Remembered(second));
        move_here(&vault, second, &moved).unwrap();
        assert_eq!(vault.catalog.destination(second).unwrap().root, moved);
        assert_eq!(vault.catalog.destination(id).unwrap().root, card);
    }
}

#[test]
fn a_copy_at_the_place_of_its_card_is_asked_about_before_anything_is_written() {
    let (_dir, vault, card, operation) = exported();
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    let real = real_id(&card);
    // The destination was on a drive with another id.
    let here = mounted(&vault, &card, "1A2B-3C4D");
    single(&vault, "gba", "Lantern", "gba");
    assert_eq!(card_of(&vault, id), Card::OtherDrive);
    assert_eq!(recognise(&vault, &card).unwrap(), Found::Twin { of: id });
    let before = Snapshot::take(&card);
    let update = || {
        let request = crate::export::update::requests(&vault, id).unwrap().remove(0);
        crate::export::plan::plan(&vault, request, &())
    };
    let refused = update().map(|plan| plan.files.len());
    assert!(matches!(refused, Err(Error::OtherCard { .. })), "{refused:?}");
    assert!(before.diff(&Snapshot::take(&card)).is_empty());
    // A drive without an id of its own says nothing against it.
    for unknown in ["0000-0000", "/dev/sdb1"] {
        let volume = Volume { id: unknown.into(), mount: here.mount.clone() };
        assert_eq!(recognise_on(&vault, &card, &volume).unwrap(), Found::Remembered(id));
        // But nothing for it at another place either.
        let elsewhere = card.with_file_name("elsewhere");
        copy_tree(&card, &elsewhere);
        assert_eq!(recognise_on(&vault, &elsewhere, &volume).unwrap(), Found::Twin { of: id });
        fs::remove_dir_all(elsewhere).unwrap();
    }

    // "This is the card", and nothing is lost of what was counted.
    move_here(&vault, id, &card).unwrap();
    assert_eq!(vault.catalog.destination(id).unwrap().volume.id, real);
    assert_eq!(vault.catalog.waiting(id).unwrap(), Waiting { added: 1, gone: 0, changed: 0 });
    assert_eq!(update().unwrap().added.len(), 1);
}

#[test]
fn an_older_copy_that_is_the_card_makes_every_game_wait() {
    let (dir, vault, card, operation) = exported();
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    let older = dir.path().join("older");
    copy_tree(&card, &older);
    export_again(&vault, &card, "Lantern");
    update_all(&vault, id);
    assert_eq!(vault.catalog.waiting(id).unwrap(), Waiting::default());
    fs::remove_dir_all(&card).unwrap();
    fs::rename(&older, &card).unwrap();
    assert_eq!(card_of(&vault, id), Card::OtherMark);
    move_here(&vault, id, &card).unwrap();
    assert_eq!(vault.catalog.waiting(id).unwrap(), Waiting { added: 3, gone: 0, changed: 0 });
    update_all(&vault, id);
    assert_eq!(vault.catalog.waiting(id).unwrap(), Waiting::default());
}

/// Writes the update of a destination with one app.
fn update_all(vault: &Vault, id: i64) -> i64 {
    let request = crate::export::update::requests(vault, id).unwrap().remove(0);
    write(vault, planned(vault, &request), &()).unwrap().0
}

/// Takes the file of a game out of the vault. Returns its place and bytes.
fn without_file(vault: &Vault, release: i64) -> (PathBuf, Vec<u8>) {
    let file = vault.catalog.releases(&[release]).unwrap()[0].parts[0].file.clone().unwrap();
    let place = vault.resolve(&file.path).unwrap();
    let bytes = fs::read(&place).unwrap();
    fs::remove_file(&place).unwrap();
    (place, bytes)
}

#[test]
fn an_export_with_a_failed_file_is_remembered_with_its_games_waiting() {
    let (_dir, vault, card, _) = exported();
    let lantern = single(&vault, "gba", "Lantern", "gba");
    let plan = planned(&vault, &whole("es-de-linux", &card, &["gba"]));
    let (place, bytes) = without_file(&vault, lantern);
    let (operation, report) = write(&vault, plan, &()).unwrap();
    assert_eq!(report.failed.len(), 1);
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    assert_eq!(vault.catalog.waiting(id).unwrap(), Waiting { added: 3, gone: 0, changed: 0 });
    fs::write(place, bytes).unwrap();
    update_all(&vault, id);
    assert_eq!(vault.catalog.waiting(id).unwrap(), Waiting::default());
}

#[test]
fn a_destination_is_forgotten_after_an_update_with_a_failed_file() {
    let (_dir, vault, _card, operation) = exported();
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    let lantern = single(&vault, "gba", "Lantern", "gba");
    let request = crate::export::update::requests(&vault, id).unwrap().remove(0);
    let plan = planned(&vault, &request);
    without_file(&vault, lantern);
    let (update, _) = write(&vault, plan, &()).unwrap();
    let state = vault.catalog.operation(update).unwrap().0.state;
    assert_eq!(state, OperationState::Partial);
    forget(&vault, id).unwrap();
}

#[test]
fn an_older_update_that_goes_on_after_a_newer_one_changes_neither_its_choice_nor_its_count() {
    for partial in [true, false] {
        let (_dir, vault, _card, operation) = exported();
        let catalog = &vault.catalog;
        let id = remember_export(&vault, operation, "Handheld").unwrap();
        let lantern = single(&vault, "gba", "Lantern", "gba");
        let games = catalog.list_ids(&Default::default(), Default::default(), false).unwrap();
        let title = |id: i64| catalog.releases(&[id]).unwrap()[0].title().to_string();
        let find = |name: &str| *games.iter().find(|game| title(**game) == name).unwrap();
        let review = |out: i64| {
            let mut request = crate::export::update::requests(&vault, id).unwrap().remove(0);
            request.scope.removed = vec![out];
            planned(&vault, &request)
        };
        let removed = || catalog.destination(id).unwrap().choice.removed;
        let (orbit, kite) = (find("Orbit"), find("Kite"));
        let plan = review(orbit);
        let older = begin(&vault, &plan).unwrap();
        if partial {
            let (place, bytes) = without_file(&vault, lantern);
            run(&vault, plan, older, &()).unwrap();
            fs::write(place, bytes).unwrap();
            assert_eq!(removed(), [orbit]);
        } else {
            catalog.interrupt_operations().unwrap();
        }
        write(&vault, review(kite), &()).unwrap();
        assert_eq!((removed(), catalog.waiting(id).unwrap()), (vec![kite], Waiting::default()));
        crate::export::write::resume(&vault, older, &()).unwrap();
        assert_eq!((removed(), catalog.waiting(id).unwrap()), (vec![kite], Waiting::default()));
    }
}

#[test]
fn a_mark_on_another_drive_moves_nothing_without_a_yes() {
    let (dir, vault, card, operation) = exported();
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    let here = mounted(&vault, &card, &real_id(&card));
    // A clone, or the same card at another computer, that is mounted elsewhere.
    let elsewhere = dir.path().join("two/card");
    copy_tree(&card, &elsewhere);
    fs::rename(&card, dir.path().join("away")).unwrap();
    let other = Volume { id: "1A2B-3C4D".into(), mount: dir.path().join("two") };
    assert_eq!(recognise_on(&vault, &elsewhere, &other).unwrap(), Found::Twin { of: id });
    // The same drive at a new place, such as another drive letter, needs no question.
    let moved = Volume { id: here.id, ..other };
    assert_eq!(recognise_on(&vault, &elsewhere, &moved).unwrap(), Found::Remembered(id));
    assert_eq!(vault.catalog.destination(id).unwrap().root, card);
}

/// A drive of Windows has its folders below a letter, which has no parent.
#[cfg(windows)]
#[test]
fn a_new_drive_letter_takes_every_folder_on_the_drive_along() {
    let (_dir, vault, _card, _) = exported();
    let volume = |mount: &str| Volume { id: "1A2B3C4D".into(), mount: mount.into() };
    let catalog = &vault.catalog;
    for (root, now) in [(r"E:\", r"G:\"), (r"E:\Handheld", r"G:\Handheld")] {
        let mut app = whole("es-de-linux", Path::new(root), &[]);
        app.folders.insert(Part::Pictures, r"E:\pictures".into());
        app.folders.insert(Part::Lists, r"C:\lists".into());
        let choice = Choice::default();
        let id = catalog
            .add_destination("Card", &volume(r"E:\"), Path::new(root), None, &[app], &choice)
            .unwrap();
        let left = catalog.move_destination(id, &volume(r"G:\"), Path::new(now), None).unwrap();
        let found = catalog.destination(id).unwrap();
        assert_eq!(
            (found.root.as_path(), found.apps[0].root.as_path()),
            (now.as_ref(), now.as_ref())
        );
        let folders = &found.apps[0].folders;
        assert_eq!(folders[&Part::Pictures], Path::new(r"G:\pictures"));
        assert_eq!((&*folders[&Part::Lists], left), (Path::new(r"C:\lists"), vec![]));
        catalog.forget_destination(id).unwrap();
    }
}

#[test]
fn a_folder_apart_is_named_when_the_drive_of_an_export_was_away_as_it_was_remembered() {
    let (dir, vault, card, _) = exported();
    // The mount isn't known, so nothing says whether the pictures are on that drive.
    let away = Volume { id: "card".into(), mount: PathBuf::new() };
    let mut app = whole("es-de-linux", &card, &[]);
    app.folders.insert(Part::Pictures, dir.path().join("one/pictures"));
    let choice = Choice::default();
    let id = vault.catalog.add_destination("Card", &away, &card, None, &[app], &choice).unwrap();
    let now = Volume { mount: dir.path().join("two"), ..away };
    let left = vault.catalog.move_destination(id, &now, &now.mount.join("card"), None).unwrap();
    assert_eq!(left, [dir.path().join("one/pictures")]);
}

#[test]
fn a_copied_card_is_known_as_a_copy_and_the_person_says_which_it_is() {
    let (dir, vault, card, operation) = exported();
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    let here = mounted(&vault, &card, &real_id(&card));
    let copy = dir.path().join("two/card");
    copy_tree(&card, &copy);
    export_again(&vault, &card, "Lantern");
    let other = Volume { id: "another card".into(), mount: dir.path().join("two") };
    assert_eq!(recognise_on(&vault, &card, &here).unwrap(), Found::Remembered(id));
    assert_eq!(recognise_on(&vault, &copy, &other).unwrap(), Found::Copy { of: id });

    // "It's a copy": a destination of its own, with the same apps and games.
    let before = Snapshot::take(&copy);
    let (new, left) = remember_copy(&vault, id, &copy, "Second card").unwrap();
    let (original, second) =
        (vault.catalog.destination(id).unwrap(), vault.catalog.destination(new).unwrap());
    assert_eq!((second.root.as_path(), second.apps[0].root.as_path()), (&*copy, &*copy));
    assert_eq!(
        (&second.choice, &second.apps[0].target),
        (&original.choice, &original.apps[0].target)
    );
    assert_eq!((original.root, left), (card, vec![]));
    assert!(before.diff(&Snapshot::take(&copy)).is_empty());
}

#[test]
fn a_card_that_was_set_up_again_or_moved_to_a_new_one_is_the_same_destination_on_a_yes() {
    let (dir, vault, card, operation) = exported();
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    let here = mounted(&vault, &card, &real_id(&card));
    // A copy of the card on a new one, that the person says is the same.
    let copy = dir.path().join("two/card");
    copy_tree(&card, &copy);
    move_here(&vault, id, &copy).unwrap();
    assert_eq!(vault.catalog.destination(id).unwrap().apps[0].root, copy);
    assert_eq!(recognise(&vault, &copy).unwrap(), Found::Remembered(id));
    move_here(&vault, id, &card).unwrap();
    mounted(&vault, &card, &here.id);
    let found = |on: &Volume| recognise_on(&vault, &card, on).unwrap();

    // Another vault wrote there last, or the record can't be read: ask.
    let record = card.join(".retro-vault-sync/manifest.tsv");
    let text = fs::read_to_string(&record).unwrap();
    fs::write(&record, text.replacen(vault.id(), "another vault", 1)).unwrap();
    assert_eq!(found(&here), Found::Copy { of: id });
    fs::write(&record, b"\xff\xfe\n").unwrap();
    assert_eq!(found(&here), Found::Copy { of: id });
    // The firmware was put on again and took the app's record along.
    fs::remove_dir_all(card.join(".retro-vault-sync")).unwrap();
    assert_eq!(found(&here), Found::SetUpAgain { of: id });
    // A card that was formatted has another id and no record. The person picks the destination.
    assert_eq!(found(&Volume { id: "formatted".into(), ..here }), Found::New);
}

#[test]
fn a_renamed_card_is_known_again_and_only_folders_on_the_same_drive_move_along() {
    let (dir, vault, card, _) = exported();
    let catalog = &vault.catalog;
    let here = Volume { id: real_id(&card), mount: dir.path().join("one") };
    let mut app = whole("es-de-linux", &card, &[]);
    let lists = dir.path().join("computer/lists");
    app.folders.insert(Part::Pictures, here.mount.join("pictures"));
    app.folders.insert(Part::Lists, lists.clone());
    let token = token(&card);
    let choice = Choice::default();
    let id = catalog.add_destination("Handheld", &here, &card, token.as_deref(), &[app], &choice);
    let id = id.unwrap();

    fs::rename(&here.mount, dir.path().join("renamed")).unwrap();
    let renamed = Volume { mount: dir.path().join("renamed"), ..here.clone() };
    let now = renamed.mount.join("card");
    assert_eq!(recognise_on(&vault, &now, &renamed).unwrap(), Found::Remembered(id));
    assert_eq!(catalog.destination(id).unwrap().root, card, "only on a yes");
    let left = catalog.move_destination(id, &renamed, &now, token.as_deref()).unwrap();
    let found = catalog.destination(id).unwrap();
    assert_eq!((&found.root, &found.volume, &found.apps[0].root), (&now, &renamed, &now));
    let folders = &found.apps[0].folders;
    assert_eq!(
        (&folders[&Part::Pictures], &folders[&Part::Lists], left),
        (&renamed.mount.join("pictures"), &lists, vec![])
    );

    // On another drive only what is below the root comes along. The rest is for the person.
    let ssd = Volume { id: "ssd".into(), mount: dir.path().join("ssd") };
    let left = catalog.move_destination(id, &ssd, &ssd.mount.join("card"), None).unwrap();
    let folders = &catalog.destination(id).unwrap().apps[0].folders;
    assert_eq!(folders[&Part::Pictures], renamed.mount.join("pictures"));
    assert_eq!(left, [renamed.mount.join("pictures"), lists]);
}

#[test]
fn rules_find_the_games_of_a_console_a_tag_and_a_list_and_follow_a_renamed_tag() {
    let (_dir, vault, _card, operation) = exported();
    let catalog = &vault.catalog;
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    let ids = catalog.list_ids(&Default::default(), Default::default(), false).unwrap();
    let [comet, kite, orbit] = ids[..] else { panic!("{ids:?}") };
    catalog.tag(&[comet], "Trip", true).unwrap();
    let list = catalog.new_list("Weekend", None).unwrap();
    catalog.add_to_list(list, &[kite]).unwrap();
    let rules = vec![
        Rule::Tag { tag: "trip".into() },
        Rule::List { list },
        Rule::System { system: "gba".into() },
    ];
    let choice = Choice { rules, added: vec![], removed: vec![orbit] };
    catalog.set_choice(id, &choice).unwrap();
    assert_eq!(titles(&vault, id), ["Comet", "Kite"]);
    // What waits is counted by the same rules, against Kite and Orbit of the last export.
    let waiting = |added, gone| Waiting { added, gone, changed: 0 };
    assert_eq!(catalog.waiting(id).unwrap(), waiting(1, 1));

    catalog.rename_tag("Trip", "Holiday").unwrap();
    let rules = catalog.destination(id).unwrap().choice.rules;
    assert_eq!(rules[0], Rule::Tag { tag: "Holiday".into() });
    catalog.delete_list(list).unwrap();
    catalog
        .set_choice(id, &Choice { removed: vec![], ..catalog.destination(id).unwrap().choice })
        .unwrap();
    assert_eq!(titles(&vault, id), ["Comet", "Kite", "Orbit"]);
    assert_eq!(catalog.waiting(id).unwrap(), waiting(1, 0));
    catalog.set_choice(id, &Choice { rules: rules[..2].to_vec(), ..Choice::default() }).unwrap();
    assert_eq!(titles(&vault, id), ["Comet"], "a deleted list has no games");
    assert_eq!(catalog.waiting(id).unwrap(), waiting(1, 2));
    catalog.edit(&[kite], Field::Favorite, &Edit::Set("true".into())).unwrap();
    catalog.set_choice(id, &Choice { rules: vec![Rule::Favourites], ..Choice::default() }).unwrap();
    assert_eq!(titles(&vault, id), ["Kite"]);
    // Kite's favourite mark is written there, too.
    assert_eq!(catalog.waiting(id).unwrap(), Waiting { changed: 1, ..waiting(0, 1) });
}

#[test]
fn a_backup_from_before_a_destination_was_remembered_says_that_a_restore_forgets_it() {
    let (_dir, vault, _card, operation) = exported();
    let taken = backup::take(&vault).unwrap();
    remember_export(&vault, operation, "Handheld").unwrap();
    let later = backup::contents(&taken, Some(&vault)).unwrap().later.unwrap();
    assert_eq!(later.changes, 1);
}

#[test]
fn a_token_belongs_to_one_destination_only() {
    let (dir, vault, card, operation) = exported();
    let catalog = &vault.catalog;
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    let here = mounted(&vault, &card, &real_id(&card));
    // The same card remembered on another computer, or picked for the wrong destination.
    let token = token(&card);
    let away = Volume { id: "1A2B-3C4D".into(), mount: dir.path().join("away") };
    let apps = catalog.destination(id).unwrap().apps;
    let other = catalog.add_destination(
        "Other",
        &away,
        &away.mount,
        token.as_deref(),
        &apps,
        &Choice::default(),
    );
    let other = other.unwrap();
    assert_eq!(catalog.destination(id).unwrap().token, None);
    assert_eq!(recognise_on(&vault, &card, &here).unwrap(), Found::Twin { of: other });

    catalog.move_destination(id, &here, &card, token.as_deref()).unwrap();
    assert_eq!(catalog.destination(other).unwrap().token, None);
    assert_eq!(recognise_on(&vault, &card, &here).unwrap(), Found::Remembered(id));
}

#[test]
fn an_export_with_nothing_to_write_is_remembered_with_the_token_of_the_card() {
    let (_dir, vault, card, _) = exported();
    let before = Snapshot::take(&card);
    let (operation, _) =
        write(&vault, planned(&vault, &whole("es-de-linux", &card, &["gba"])), &()).unwrap();
    assert!(before.diff(&Snapshot::take(&card)).is_empty());
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    assert_eq!(recognise(&vault, &card).unwrap(), Found::Remembered(id));
}

#[test]
fn forgetting_a_destination_changes_nothing_at_its_place_and_keeps_the_other_destinations() {
    let (dir, vault, card, operation) = exported();
    let id = remember_export(&vault, operation, "Card").unwrap();
    let other = dir.path().join("two/card");
    fs::create_dir_all(&other).unwrap();
    let (second, _) =
        write(&vault, planned(&vault, &whole("es-de-linux", &other, &["gba"])), &()).unwrap();
    let kept = remember_export(&vault, second, "Other card").unwrap();
    let seen = |destination: i64| {
        let catalog = Connection::open(vault.root().join("library.sqlite")).unwrap();
        let sql = "SELECT count(*) FROM destination_seen WHERE destination_id = ?1";
        catalog.query_row(sql, [destination], |row| row.get::<_, i64>(0)).unwrap()
    };
    let (ours, theirs) = (seen(id), seen(kept));
    assert!(ours > 0 && theirs > 0);
    let other_before = vault.catalog.destination(kept).unwrap();

    let before = Snapshot::take(&card);
    forget(&vault, id).unwrap();
    assert!(before.diff(&Snapshot::take(&card)).is_empty());
    assert_eq!(seen(id), 0);
    assert_eq!(seen(kept), theirs);
    let left = vault.catalog.destinations().unwrap();
    assert_eq!(left, [other_before]);
    assert_eq!(recognise(&vault, &card).unwrap(), Found::New);
    assert!(forget(&vault, id).is_err());
}

#[test]
fn a_destination_with_an_update_that_stopped_is_forgotten_only_once_the_update_is_given_up() {
    let (_dir, vault, card, operation) = exported();
    let id = remember_export(&vault, operation, "Card").unwrap();
    single(&vault, "gba", "Lantern", "gba");
    let request = crate::export::update::requests(&vault, id).unwrap().remove(0);
    let plan = planned(&vault, &request);
    let stopped = begin(&vault, &plan).unwrap();
    assert!(run(&vault, plan, stopped, &StopAtOnce).is_err());
    let refused = forget(&vault, id);
    assert!(matches!(&refused, Err(Error::Refused(why)) if why.contains("stopped")), "{refused:?}");
    crate::export::journal::discard(&vault, stopped).unwrap();
    forget(&vault, id).unwrap();
    assert!(card.join("ROMs/gba/Orbit.gba").exists());
}

/// Stops an export at once.
struct StopAtOnce;

impl crate::progress::Progress for StopAtOnce {
    fn cancelled(&self) -> bool {
        true
    }
}

#[test]
fn an_app_joins_a_remembered_destination_only_at_the_card_with_its_latest_mark() {
    let (_dir, vault, card, operation) = exported();
    let id = remember_export(&vault, operation, "Card").unwrap();
    // RetroArch is exported to the same card.
    let retroarch = on_device(&vault, whole("retroarch-linux", &card, &["gba"]));
    let (other, _) = write(&vault, planned(&vault, &retroarch), &()).unwrap();
    let targets = || {
        let apps = vault.catalog.destination(id).unwrap().apps;
        apps.into_iter().map(|app| app.target).collect::<Vec<_>>()
    };

    // A card with another mark may be a copy.
    let record = card.join(".retro-vault-sync/manifest.tsv");
    let text = fs::read_to_string(&record).unwrap();
    let latest = token(&card).unwrap();
    fs::write(&record, text.replace(&latest, "0123456789abcdef")).unwrap();
    assert!(matches!(add_app(&vault, id, other), Err(Error::OtherCard { .. })));
    assert_eq!(targets(), ["es-de-linux"]);

    fs::write(&record, text).unwrap();
    // Only the export that finished, and on the destination's drive.
    let running = begin(&vault, &planned(&vault, &retroarch)).unwrap();
    assert!(matches!(add_app(&vault, id, running), Err(Error::Refused(_))));
    mounted(&vault, &card, "another drive");
    assert!(matches!(add_app(&vault, id, other), Err(Error::Refused(_))));
    let token = vault.catalog.destination(id).unwrap().token;
    let here = drive::volume(&card).unwrap();
    vault.catalog.move_destination(id, &here, &card, token.as_deref()).unwrap();
    add_app(&vault, id, other).unwrap();
    assert_eq!(targets(), ["es-de-linux", "retroarch-linux"]);
    assert!(matches!(add_app(&vault, id, other), Err(Error::Refused(_))));
    assert_eq!(
        vault.catalog.destination(id).unwrap().apps[1].root_on_device,
        retroarch.root_on_device
    );
}

#[test]
fn what_waits_for_a_destination_is_counted_from_the_vault_and_its_update_ends_it() {
    let (dir, vault, card, operation) = exported();
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    let waiting = |added, gone, changed| Waiting { added, gone, changed };
    assert_eq!(vault.catalog.waiting(id).unwrap(), waiting(0, 0, 0));
    assert_eq!(card_of(&vault, id), Card::Ready);

    let lantern = single(&vault, "gba", "Lantern", "gba");
    let games = vault.catalog.list_ids(&Default::default(), Default::default(), false).unwrap();
    let title = |id: i64| vault.catalog.releases(&[id]).unwrap()[0].title().to_string();
    let kite = *games.iter().find(|game| title(**game) == "Kite").unwrap();
    let orbit = *games.iter().find(|game| title(**game) == "Orbit").unwrap();
    vault.catalog.edit(&[kite], Field::Title, &Edit::Set("Kite DX".into())).unwrap();
    assert_eq!(vault.catalog.waiting(id).unwrap(), waiting(1, 0, 1));
    // A game that isn't there yet only counts as one to add.
    vault.catalog.edit(&[lantern], Field::Favorite, &Edit::Set("true".into())).unwrap();
    assert_eq!(vault.catalog.waiting(id).unwrap(), waiting(1, 0, 1));

    // D-116: the review took Orbit out, and the destination keeps that.
    let mut request = crate::export::update::requests(&vault, id).unwrap().remove(0);
    request.scope.removed.push(orbit);
    write(&vault, planned(&vault, &request), &()).unwrap();
    let destination = vault.catalog.destination(id).unwrap();
    assert_eq!(destination.choice.removed, [orbit]);
    assert!(destination.exported_at >= destination.remembered_at);
    // Orbit stays on the card without a yes, and isn't counted again.
    assert!(card.join("ROMs/gba/Orbit.gba").exists());
    assert_eq!(vault.catalog.waiting(id).unwrap(), waiting(0, 0, 0));
    assert_eq!(titles(&vault, id), ["Kite DX", "Lantern"]);

    // An older copy of the card carries another mark, and a card away isn't there.
    let older = dir.path().join("older");
    copy_tree(&card, &older);
    export_again(&vault, &card, "Meteor");
    fs::rename(&card, dir.path().join("away")).unwrap();
    assert_eq!(card_of(&vault, id), Card::Away);
    fs::rename(&older, &card).unwrap();
    assert_eq!(card_of(&vault, id), Card::OtherMark);
}

#[test]
fn a_kept_choice_keeps_rules_other_than_consoles_and_what_the_person_took_out_of_them() {
    let (_dir, vault, _card, operation) = exported();
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    let games = vault.catalog.list_ids(&Default::default(), Default::default(), false).unwrap();
    let title = |id: i64| vault.catalog.releases(&[id]).unwrap()[0].title().to_string();
    let find = |name: &str| *games.iter().find(|game| title(**game) == name).unwrap();
    let (comet, kite, orbit) = (find("Comet"), find("Kite"), find("Orbit"));
    vault.catalog.edit(&[comet, kite], Field::Favorite, &Edit::Set("true".into())).unwrap();
    let choice = Choice { rules: vec![Rule::Favourites], ..Choice::default() };
    vault.catalog.set_choice(id, &choice).unwrap();

    // Comet unticked, Orbit ticked, and every game of the SNES besides.
    let scope = Scope { systems: vec!["snes".into()], added: vec![kite, orbit], removed: vec![] };
    let keep = |scope: &Scope| {
        let choice = vault.catalog.choice_with(id, scope).unwrap();
        vault.catalog.keep_choice(id, choice).unwrap();
        vault.catalog.destination(id).unwrap().choice
    };
    let kept = keep(&scope);
    let snes = Rule::System { system: "snes".into() };
    assert_eq!(
        kept,
        Choice { rules: vec![snes, Rule::Favourites], added: vec![orbit], removed: vec![] }
    );
    let scope = Scope { systems: vec![], added: vec![kite], removed: vec![] };
    let kept = keep(&scope);
    assert_eq!(kept, Choice { rules: vec![Rule::Favourites], added: vec![], removed: vec![comet] });
    assert_eq!(titles(&vault, id), ["Kite"]);
}

fn card_of(vault: &Vault, id: i64) -> Card {
    card(vault, &vault.catalog.destination(id).unwrap())
}

#[test]
fn a_destination_remembered_before_waiting_was_counted_starts_with_the_games_that_it_showed() {
    let (_dir, vault, _card, operation) = exported();
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    let root = vault.root().to_path_buf();
    drop(vault);
    let at = MIGRATIONS.iter().position(|step| step.contains("TABLE destination_games")).unwrap();
    let old = Connection::open(root.join("library.sqlite")).unwrap();
    old.execute_batch("DROP TABLE destination_games; DROP TABLE destination_exports;").unwrap();
    old.execute_batch(MIGRATIONS[at]).unwrap();
    drop(old);

    let vault = Vault::open(&root).unwrap();
    assert_eq!(vault.catalog.waiting(id).unwrap(), Waiting::default());
    let destination = vault.catalog.destination(id).unwrap();
    assert_eq!(destination.exported_at, destination.remembered_at);
}

#[test]
fn an_update_of_two_apps_waits_until_the_last_app_finished() {
    let (_dir, vault, card, operation) = exported();
    let id = remember_export(&vault, operation, "Card").unwrap();
    let retroarch = on_device(&vault, whole("retroarch-linux", &card, &["gba"]));
    let (other, _) = write(&vault, planned(&vault, &retroarch), &()).unwrap();
    let waiting = || vault.catalog.waiting(id).unwrap().added;
    assert_eq!(waiting(), 0);
    add_app(&vault, id, other).unwrap();
    assert_eq!(waiting(), 2, "the new app may lack some of them");
    single(&vault, "gba", "Lantern", "gba");
    assert_eq!(waiting(), 3);

    let requests = crate::export::update::requests(&vault, id).unwrap();
    let together = crate::export::apps::plan(&vault, requests, &()).unwrap();
    let begun = crate::export::apps::begin_all(&vault, &together).unwrap();
    let mut plans = together.plans.into_iter().zip(begun);
    let (plan, first) = plans.next().unwrap();
    run(&vault, plan, first, &()).unwrap();
    assert_eq!(waiting(), 3);
    let (plan, second) = plans.next().unwrap();
    run(&vault, plan, second, &()).unwrap();
    assert_eq!(waiting(), 0);
}

#[test]
fn only_what_an_export_writes_marks_a_game_changed_and_not_where_it_came_back_from() {
    let (dir, vault, _card, operation) = exported();
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    let second = dir.path().join("two");
    fs::create_dir_all(&second).unwrap();
    let (copy, _) = remember_copy(&vault, id, &second, "Travel").unwrap();
    let waiting = |added, gone, changed| Waiting { added, gone, changed };
    let games = vault.catalog.list_ids(&Default::default(), Default::default(), false).unwrap();
    let title = |id: i64| vault.catalog.releases(&[id]).unwrap()[0].title().to_string();
    let find = |name: &str| *games.iter().find(|game| title(**game) == name).unwrap();
    let (kite, orbit) = (find("Kite"), find("Orbit"));

    // A derived index and the condition of a file write nothing new.
    vault.catalog.rebuild_search().unwrap();
    let file = vault.catalog.releases(&[kite]).unwrap()[0].parts[0].file.clone().unwrap();
    vault.catalog.set_status(&[file.id], Status::Missing).unwrap();
    assert_eq!(vault.catalog.waiting(id).unwrap(), waiting(0, 0, 0));
    assert_eq!(vault.catalog.destinations_waiting().unwrap(), 0);

    // What came back from the Handheld is there already, and goes only to Travel.
    let back = [(kite, Field::Favorite, "true".into())];
    vault.catalog.bring_back(id, &back, &[], &[]).unwrap();
    assert_eq!(vault.catalog.waiting(id).unwrap(), waiting(0, 0, 0));
    assert_eq!(vault.catalog.waiting(copy).unwrap(), waiting(0, 0, 1));
    assert_eq!(vault.catalog.destinations_waiting().unwrap(), 1);

    // A game deleted from the vault is one to take away.
    vault.catalog.remove(&[orbit], &[]).unwrap();
    assert_eq!(vault.catalog.waiting(id).unwrap(), waiting(0, 1, 0));
    assert_eq!(vault.catalog.destinations_waiting().unwrap(), 2);
}

#[test]
fn a_removed_or_chosen_picture_waits_for_the_remembered_card() {
    let (_dir, vault, card, _) = exported();
    let orbit = vault.catalog.list_ids(&Default::default(), Default::default(), false).unwrap()[0];
    let picture = |name: &str, number: u8| {
        let bytes = fixtures::png(30, 40, [number, 0, 0]);
        let file = testing::put(&vault, FileKind::Media, name, &bytes);
        vault.catalog.add_media(orbit, &testing::media(file, MediaType::Cover)).unwrap()
    };
    let (first, second) = (picture("media/one.png", 1), picture("media/two.png", 2));
    let request = whole("es-de-linux", &card, &["gba", "snes"]);
    let (operation, _) = write(&vault, planned(&vault, &request), &()).unwrap();
    let id = remember_export(&vault, operation, "Card").unwrap();
    let waiting = || vault.catalog.waiting(id).unwrap().changed;
    assert_eq!(waiting(), 0);
    vault.catalog.choose_main_media(second, MediaType::Cover).unwrap();
    assert_eq!(waiting(), 1);
    let update = || {
        let request = crate::export::update::requests(&vault, id).unwrap().remove(0);
        write(&vault, planned(&vault, &request), &()).unwrap();
        assert_eq!(waiting(), 0);
    };
    update();
    vault.catalog.remove_media(first).unwrap();
    assert_eq!(waiting(), 1);
    update();

    // An import brought the second one, and a third is there beside it.
    let third = picture("media/three.png", 3);
    update();
    let changes = ImportChanges { added_media: vec![second], ..Default::default() };
    vault.catalog.keep_import_changes(operation, &changes).unwrap();
    vault.catalog.undo_import_changes(operation).unwrap();
    assert_eq!(waiting(), 1);
    assert_eq!(vault.catalog.main_media(orbit, MediaType::Cover).unwrap(), Some((third, false)));
}

#[test]
fn an_update_with_a_failed_file_keeps_its_choice_and_goes_on_waiting() {
    let (_dir, vault, _card, operation) = exported();
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    let lantern = single(&vault, "gba", "Lantern", "gba");
    let games = vault.catalog.list_ids(&Default::default(), Default::default(), false).unwrap();
    let title = |id: i64| vault.catalog.releases(&[id]).unwrap()[0].title().to_string();
    let orbit = *games.iter().find(|game| title(**game) == "Orbit").unwrap();
    let removed = || vault.catalog.destination(id).unwrap().choice.removed;

    // The review took Orbit out. Begun, nothing is kept yet.
    let mut request = crate::export::update::requests(&vault, id).unwrap().remove(0);
    request.scope.removed.push(orbit);
    let plan = planned(&vault, &request);
    let begun = begin(&vault, &plan).unwrap();
    assert!(removed().is_empty());

    // Lantern's file left the vault meanwhile, so it fails, and Lantern still waits.
    let file = vault.catalog.releases(&[lantern]).unwrap()[0].parts[0].file.clone().unwrap();
    let place = vault.resolve(&file.path).unwrap();
    let bytes = fs::read(&place).unwrap();
    fs::remove_file(&place).unwrap();
    assert_eq!(run(&vault, plan, begun, &()).unwrap().failed.len(), 1);
    let waiting = |added, gone| Waiting { added, gone, changed: 0 };
    assert_eq!(vault.catalog.waiting(id).unwrap(), waiting(1, 1));
    assert_eq!(removed(), [orbit]);

    // Once all of it is written, nothing waits.
    fs::write(&place, bytes).unwrap();
    crate::export::write::resume(&vault, begun, &()).unwrap();
    assert_eq!(vault.catalog.waiting(id).unwrap(), Waiting::default());
    assert_eq!(removed(), [orbit]);
}

#[test]
fn this_is_the_card_in_a_report_takes_the_mark_of_that_export_not_of_the_card_there_now() {
    let (dir, vault, card, operation) = exported();
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    let older = dir.path().join("older");
    copy_tree(&card, &older);
    copy_tree(&card, &dir.path().join("oldest"));
    export_again(&vault, &card, "Meteor");
    // The older copy gets an export once, whose report asks.
    fs::rename(&card, dir.path().join("newer")).unwrap();
    fs::rename(&older, &card).unwrap();
    assert_eq!(card_of(&vault, id), Card::OtherMark);
    let (once, _) =
        write(&vault, planned(&vault, &whole("es-de-linux", &card, &["gba"])), &()).unwrap();
    let written = token(&card);

    // Before the answer, the oldest copy is plugged in at the place.
    fs::rename(&card, dir.path().join("written")).unwrap();
    fs::rename(dir.path().join("oldest"), &card).unwrap();
    move_to_export(&vault, id, once).unwrap();
    assert_eq!(vault.catalog.destination(id).unwrap().token, written);
    assert_eq!(card_of(&vault, id), Card::OtherMark);
    fs::remove_dir_all(&card).unwrap();
    fs::rename(dir.path().join("written"), &card).unwrap();
    assert_eq!(card_of(&vault, id), Card::Ready);
    // Only an export to its place.
    let elsewhere = dir.path().join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    let (there, _) =
        write(&vault, planned(&vault, &whole("es-de-linux", &elsewhere, &["gba"])), &()).unwrap();
    assert!(matches!(move_to_export(&vault, id, there), Err(Error::Refused(_))));
}

#[test]
fn what_changes_while_an_update_writes_waits_for_the_next_one() {
    let (_dir, vault, _card, operation) = exported();
    let catalog = &vault.catalog;
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    let games = catalog.list_ids(&Default::default(), Default::default(), false).unwrap();
    let title = |id: i64| catalog.releases(&[id]).unwrap()[0].title().to_string();
    let find = |name: &str| *games.iter().find(|game| title(**game) == name).unwrap();
    let (comet, kite, orbit) = (find("Comet"), find("Kite"), find("Orbit"));
    let favourite = |id| catalog.edit(&[id], Field::Favorite, &Edit::Set("true".into())).unwrap();
    favourite(orbit);
    let rules = vec![Rule::System { system: "gba".into() }, Rule::Favourites];
    catalog.set_choice(id, &Choice { rules: rules.clone(), ..Choice::default() }).unwrap();

    let request = crate::export::update::requests(&vault, id).unwrap().remove(0);
    let plan = planned(&vault, &request);
    let begun = begin(&vault, &plan).unwrap();
    // Meanwhile a new favourite, which nobody took out, and an edit to a game that is there.
    favourite(comet);
    catalog.edit(&[kite], Field::Title, &Edit::Set("Kite DX".into())).unwrap();
    run(&vault, plan, begun, &()).unwrap();
    assert_eq!(catalog.destination(id).unwrap().choice, Choice { rules, ..Choice::default() });
    assert_eq!(titles(&vault, id), ["Comet", "Kite DX", "Orbit"]);
    assert_eq!(catalog.waiting(id).unwrap(), Waiting { added: 1, gone: 0, changed: 1 });
}

#[test]
fn a_blank_card_at_the_place_is_asked_about_and_counts_from_what_its_export_wrote() {
    let (dir, vault, card, operation) = exported();
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    fs::rename(&card, dir.path().join("away")).unwrap();
    fs::create_dir(&card).unwrap();
    assert_eq!(card_of(&vault, id), Card::NoRecord);
    assert_eq!(recognise(&vault, &card).unwrap(), Found::SetUpAgain { of: id });
    // Its update writes nothing there.
    let request = crate::export::update::requests(&vault, id).unwrap().remove(0);
    assert!(crate::export::plan::plan(&vault, request, &()).is_err());
    assert_eq!(fs::read_dir(&card).unwrap().count(), 0);

    // One export of the SNES. The destination takes the Game Boy Advance, and none of it is there.
    let (once, _) =
        write(&vault, planned(&vault, &whole("es-de-linux", &card, &["snes"])), &()).unwrap();
    assert_eq!(card_of(&vault, id), Card::OtherMark);
    move_to_export(&vault, id, once).unwrap();
    assert_eq!(card_of(&vault, id), Card::Ready);
    assert_eq!(vault.catalog.waiting(id).unwrap(), Waiting { added: 2, gone: 1, changed: 0 });

    // Saying that a blank card is the one means that every game waits.
    fs::remove_dir_all(&card).unwrap();
    fs::create_dir(&card).unwrap();
    move_here(&vault, id, &card).unwrap();
    assert_eq!(vault.catalog.waiting(id).unwrap(), Waiting { added: 2, gone: 0, changed: 0 });
}

#[test]
fn a_game_added_after_an_export_waits_when_the_export_is_remembered_later() {
    let (_dir, vault, _card, operation) = exported();
    // The report is opened a day after the export, with a new game in between.
    let db = Connection::open(vault.root().join("library.sqlite")).unwrap();
    db.execute_batch(
        "UPDATE releases SET added_at = '2026-01-01T00:00:00Z';
         UPDATE operations SET started_at = '2026-01-02T00:00:00Z';",
    )
    .unwrap();
    single(&vault, "gba", "Lantern", "gba");
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    assert_eq!(vault.catalog.waiting(id).unwrap(), Waiting { added: 1, gone: 0, changed: 0 });
}
