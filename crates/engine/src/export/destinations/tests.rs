use super::*;
use crate::backup;
use crate::catalog::edits::Edit;
use crate::export::place::Part;
use crate::export::testing::{planned, single, whole, write};
use crate::testing::vault;
use fixtures::Snapshot;
use formats::model::Field;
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
        vault.catalog.move_destination(found.id, &volume, card).unwrap();
    }
    volume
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
fn an_export_of_a_vault_from_before_remembered_destinations_can_be_remembered() {
    let (_dir, vault, card, operation) = exported();
    // The vault and the card as an earlier version left them.
    let header = format!("retro-vault-sync manifest 2\t{}", vault.id());
    let record = card.join(".retro-vault-sync/manifest.tsv");
    let text = fs::read_to_string(&record).unwrap();
    let (_, lines) = text.split_once('\n').unwrap();
    fs::write(&record, format!("{header}\n{lines}")).unwrap();
    let root = vault.root().to_path_buf();
    drop(vault);
    let old = Connection::open(root.join("library.sqlite")).unwrap();
    let steps: i64 = old.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
    old.execute_batch("DROP TABLE destinations;").unwrap();
    old.pragma_update(None, "user_version", steps - 1).unwrap();
    drop(old);

    let vault = Vault::open(&root).unwrap();
    let before = Snapshot::take(&card);
    let id = remember_export(&vault, operation, " Handheld ").unwrap();
    let destination = vault.catalog.destination(id).unwrap();
    assert_eq!((destination.name.as_str(), destination.root.as_path()), ("Handheld", &*card));
    assert_eq!(destination.apps[0].target, "es-de-linux");
    assert_eq!(destination.choice.rules, [Rule::System { system: "gba".into() }]);
    assert_eq!(recognise(&vault, &card).unwrap(), Found::Remembered(id));
    assert_eq!(titles(&vault, id), ["Kite", "Orbit"]);
    // Remembering and knowing it again wrote nothing there.
    assert!(before.diff(&Snapshot::take(&card)).is_empty());

    let again = remember_export(&vault, operation, "Again");
    assert!(matches!(again, Err(Error::Refused(_))), "{again:?}");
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
fn a_copied_card_is_known_as_a_copy_and_the_person_says_which_it_is() {
    let (dir, vault, card, operation) = exported();
    let id = remember_export(&vault, operation, "Handheld").unwrap();
    let here = mounted(&vault, &card, &real_id(&card));
    let copy = dir.path().join("two/card");
    copy_tree(&card, &copy);
    let other = Volume { id: "another card".into(), mount: dir.path().join("two") };
    assert_eq!(recognise_on(&vault.catalog, &card, &here).unwrap(), Found::Remembered(id));
    assert_eq!(recognise_on(&vault.catalog, &copy, &other).unwrap(), Found::Copy { of: id });

    // "It's a copy": a destination of its own, with the same apps and games.
    let before = Snapshot::take(&copy);
    let new = remember_copy(&vault, id, &copy, "Second card").unwrap();
    let (original, second) =
        (vault.catalog.destination(id).unwrap(), vault.catalog.destination(new).unwrap());
    assert_eq!((second.root.as_path(), second.apps[0].root.as_path()), (&*copy, &*copy));
    assert_eq!(
        (&second.choice, &second.apps[0].target),
        (&original.choice, &original.apps[0].target)
    );
    assert_eq!(original.root, card);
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

    // The firmware was put on again and took the app's record along.
    move_here(&vault, id, &card).unwrap();
    mounted(&vault, &card, &here.id);
    fs::remove_dir_all(card.join(".retro-vault-sync")).unwrap();
    assert_eq!(recognise_on(&vault.catalog, &card, &here).unwrap(), Found::SetUpAgain { of: id });
    // A card that was formatted has another id and no record. The person picks the destination.
    let formatted = Volume { id: "formatted".into(), ..here };
    assert_eq!(recognise_on(&vault.catalog, &card, &formatted).unwrap(), Found::New);
}

#[test]
fn a_renamed_card_is_known_again_and_its_folders_on_it_move_along() {
    let (dir, vault, card, _) = exported();
    let catalog = &vault.catalog;
    let here = Volume { id: real_id(&card), mount: dir.path().join("one") };
    let mut app = whole("es-de-linux", &card, &[]);
    app.folders.insert(Part::Pictures, here.mount.join("pictures"));
    app.folders.insert(Part::Lists, dir.path().join("computer/lists"));
    let id = catalog.add_destination("Handheld", &here, &card, &[app], &Choice::default()).unwrap();

    fs::rename(&here.mount, dir.path().join("renamed")).unwrap();
    let renamed = Volume { mount: dir.path().join("renamed"), ..here };
    let now = renamed.mount.join("card");
    assert_eq!(recognise_on(catalog, &now, &renamed).unwrap(), Found::Remembered(id));
    let found = catalog.destination(id).unwrap();
    assert_eq!((&found.root, &found.volume, &found.apps[0].root), (&now, &renamed, &now));
    let folders = &found.apps[0].folders;
    assert_eq!(folders[&Part::Pictures], renamed.mount.join("pictures"));
    assert_eq!(folders[&Part::Lists], dir.path().join("computer/lists"), "not on the card");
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

    catalog.rename_tag("Trip", "Holiday").unwrap();
    let rules = catalog.destination(id).unwrap().choice.rules;
    assert_eq!(rules[0], Rule::Tag { tag: "Holiday".into() });
    catalog.delete_list(list).unwrap();
    catalog
        .set_choice(id, &Choice { removed: vec![], ..catalog.destination(id).unwrap().choice })
        .unwrap();
    assert_eq!(titles(&vault, id), ["Comet", "Kite", "Orbit"]);
    catalog.set_choice(id, &Choice { rules: rules[..2].to_vec(), ..Choice::default() }).unwrap();
    assert_eq!(titles(&vault, id), ["Comet"], "a deleted list has no games");
}

#[test]
fn a_backup_from_before_a_destination_was_remembered_says_that_a_restore_forgets_it() {
    let (_dir, vault, _card, operation) = exported();
    let taken = backup::take(&vault).unwrap();
    remember_export(&vault, operation, "Handheld").unwrap();
    let later = backup::contents(&taken, Some(&vault)).unwrap().later.unwrap();
    assert_eq!(later.changes, 1);
}
