//! Games of one console with one title, whose versions tell them apart on a device (D-140). The
//! app's own longer title must never come back as an edit made there.

use super::changes_back::{Brought, bring};
use super::destinations::remember_export;
use super::place::Notice;
use super::testing::{on_device, one_file, paths, planned, whole, write};
use super::{Plan, Request, update};
use crate::catalog::edits::Edit;
use crate::catalog::files::FileKind;
use crate::catalog::questions::{Proposal, QuestionState};
use crate::import::{self, Choices, Lists, Overwrite, Rule, Source};
use crate::reference::Reference;
use crate::testing::{details, media, put, vault};
use crate::vault::Vault;
use fixtures::{Snapshot, png};
use formats::detect::detect;
use formats::model::{Field, MediaType};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const LIST: &str = "roms/fbneo/gamelist.xml";
const SETS: [(&str, &str); 4] = [
    ("okite", "World, set 1"),
    ("okitea", "World, set 2"),
    ("okiteb", "bootleg"),
    ("okiteh", "hack"),
];

struct Card {
    /// Goes before the folder, because Windows removes no vault that is open.
    vault: Vault,
    dir: TempDir,
    root: PathBuf,
    destination: i64,
    sets: Vec<i64>,
}

/// A game called Orbit Kite, with a cover.
fn add(vault: &Vault, system: &str, set: &str, version: &str) -> i64 {
    let mut release = one_file(vault, system, set, "zip");
    let version = [(Field::Title, "Orbit Kite"), (Field::Revision, version)];
    let has_version = if version[1].1.is_empty() { 1 } else { 2 };
    release.details = details(None, &version[..has_version]);
    let colour = set.bytes().last().unwrap();
    let cover = format!("media/{system}/covers/{set}.png");
    let cover = put(vault, FileKind::Media, &cover, &png(30, 40, [colour, set.len() as u8, 3]));
    release.media = vec![media(cover, MediaType::Cover)];
    vault.catalog.add_release(&release).unwrap()
}

fn filled(system: &str) -> (TempDir, Vault, Vec<i64>) {
    let (dir, vault) = vault();
    let sets = SETS.iter().map(|(set, version)| add(&vault, system, set, version)).collect();
    (dir, vault, sets)
}

/// Exports four arcade sets to a card that the vault remembers.
fn remembered(target: &str) -> Card {
    remembered_with(target, "fbneo")
}

fn remembered_with(target: &str, system: &str) -> Card {
    let (dir, vault, sets) = filled(system);
    let root = dir.path().join("card");
    fs::create_dir(&root).unwrap();
    let request = on_device(&vault, whole(target, &root, &[system]));
    let (operation, _) = write(&vault, planned(&vault, &request), &()).unwrap();
    let destination = remember_export(&vault, operation, "Handheld").unwrap();
    Card { vault, dir, root, destination, sets }
}

impl Card {
    fn bring(&self) -> Brought {
        bring(&self.vault, self.destination, &()).unwrap()
    }

    fn plan(&self) -> Plan {
        let request = update::requests(&self.vault, self.destination).unwrap().remove(0);
        planned(&self.vault, &on_device(&self.vault, request))
    }

    /// Brings the changes back, which asks nothing, and updates the card.
    fn update(&self) {
        assert_eq!(self.bring().questions, 0);
        write(&self.vault, self.plan(), &()).unwrap();
    }

    fn edit(&self, set: usize, field: Field, value: &str) {
        self.vault.catalog.edit(&[self.sets[set]], field, &Edit::Set(value.into())).unwrap();
    }

    fn leave_out(&self, sets: &[usize]) {
        let mut choice = self.vault.catalog.destination(self.destination).unwrap().choice;
        choice.removed = sets.iter().map(|set| self.sets[*set]).collect();
        self.vault.catalog.set_choice(self.destination, &choice).unwrap();
    }

    /// The titles in the card's list, in the order of its entries.
    fn titles(&self) -> Vec<String> {
        titles(&self.root)
    }

    /// Renames a game on the card, as its launcher does.
    fn rename(&self, from: &str, to: &str) {
        let list = fs::read_to_string(self.root.join(LIST)).unwrap();
        let name = |title: &str| format!("<name>{title}</name>");
        assert!(list.contains(&name(from)), "{list}");
        fs::write(self.root.join(LIST), list.replace(&name(from), &name(to))).unwrap();
    }

    fn asked(&self) -> Vec<(Option<i64>, String)> {
        let asked = self.vault.catalog.questions(QuestionState::Open).unwrap();
        let asked = asked.into_iter().map(|question| match question.proposal {
            Proposal::Field { field: Field::Title, value, .. } => (question.release, value),
            other => panic!("{other:?}"),
        });
        asked.collect()
    }
}

fn titles(card: &Path) -> Vec<String> {
    let list = fs::read_to_string(card.join(LIST)).unwrap();
    let names = list.split("<name>").skip(1);
    names.map(|rest| rest.split_once("</name>").unwrap().0.to_string()).collect()
}

fn longer(sets: &[usize]) -> Vec<String> {
    sets.iter().map(|set| format!("Orbit Kite ({})", SETS[*set].1)).collect()
}

#[test]
fn games_with_one_title_are_told_apart_on_the_card_and_stay_as_they_are_in_the_vault() {
    let (dir, vault, sets) = filled("fbneo");
    let tin = vault.catalog.add_release(&one_file(&vault, "fbneo", "Tin Moon", "zip")).unwrap();
    vault.catalog.edit(&[tin], Field::Revision, &Edit::Set("set 9".into())).unwrap();
    let card = dir.path().join("card");
    fs::create_dir(&card).unwrap();
    let plan = planned(&vault, &whole("rocknix", &card, &["fbneo"]));
    let files: Vec<String> = SETS.iter().map(|(set, _)| format!("roms/fbneo/{set}.zip")).collect();
    assert!(files.iter().all(|file| paths(&plan).contains(&&**file)), "{:?}", paths(&plan));
    let notice = Notice::LongerTitles { games: 4 };
    assert!(plan.notices.contains(&notice), "{:?}", plan.notices);

    let (_, report) = write(&vault, plan, &()).unwrap();
    assert!(report.notices.contains(&notice), "{:?}", report.notices);
    let mut expected = longer(&[0, 1, 2, 3]);
    expected.push("Tin Moon".into());
    let mut found = titles(&card);
    found.sort_by_key(|title| expected.iter().position(|one| one == title));
    assert_eq!(found, expected);
    for release in vault.catalog.releases(&sets).unwrap() {
        assert_eq!(release.title(), "Orbit Kite");
        assert!(!release.fields[&Field::Title].is_personal());
    }
}

#[test]
fn games_told_apart_are_no_change_in_an_update_of_any_kind_of_list() {
    let targets = [
        "rocknix",
        "es-de-linux",
        "onion",
        "minui",
        "cannoli",
        "launchbox",
        "hyperspin",
        "retrofe",
        "attract-mode",
        "pegasus",
        "daijisho",
        "retroarch-linux",
        "ludo",
        "romm",
        "steam-rom-manager",
    ];
    for target in targets {
        // Not every launcher has a folder for arcade sets.
        let card = remembered_with(target, "gba");
        let before = Snapshot::take(&card.root);
        let brought = card.bring();
        assert_eq!((brought.questions, brought.change), (0, None), "{target}");
        let plan = card.plan();
        assert!(plan.is_up_to_date(), "{target}: {:#?}", plan.files);
        let longer = Notice::LongerTitles { games: 4 };
        assert!(plan.notices.contains(&longer), "{target}: {:?}", plan.notices);
        assert_eq!((plan.added.len(), plan.changed.len(), plan.gone.len()), (0, 0, 0), "{target}");
        write(&card.vault, plan, &()).unwrap();
        assert!(before.diff(&Snapshot::take(&card.root)).is_empty(), "{target}");
    }
}

#[test]
fn a_version_added_changed_or_cleared_after_the_export_asks_nothing() {
    let card = remembered("rocknix");
    assert_eq!(card.titles(), longer(&[0, 1, 2, 3]));
    // Nothing was brought back yet, so only the notes of the first export know its titles.
    card.edit(0, Field::Revision, "Japan");
    card.edit(1, Field::Title, "Kite of Orbit");
    card.update();
    assert_eq!(card.titles()[..2], ["Orbit Kite (Japan)", "Kite of Orbit"]);
    card.vault.catalog.edit(&[card.sets[0]], Field::Revision, &Edit::Clear).unwrap();
    card.update();
    assert_eq!(card.titles()[0], "Orbit Kite");
    card.edit(0, Field::Revision, "Asia");
    // The card as it is, twice, and after the title changes too.
    card.bring();
    card.edit(0, Field::Title, "Orbit Kite DX");
    card.update();
    assert_eq!(card.titles()[0], "Orbit Kite DX");
    assert_eq!(card.asked(), []);
}

#[test]
fn a_title_that_is_shared_no_longer_or_again_asks_nothing() {
    let card = remembered("rocknix");
    card.leave_out(&[1, 2, 3]);
    card.update();
    // The entries of the games that were left out stay, as always (D-90).
    let mut expected = longer(&[0, 1, 2, 3]);
    expected[0] = "Orbit Kite".into();
    assert_eq!(card.titles(), expected);
    let plan = card.plan();
    assert!(!plan.notices.iter().any(|notice| matches!(notice, Notice::LongerTitles { .. })));
    card.leave_out(&[]);
    card.update();
    assert_eq!(card.titles(), longer(&[0, 1, 2, 3]));
    assert!(card.plan().changed.is_empty());
}

#[test]
fn an_export_of_other_games_between_two_updates_asks_nothing() {
    let card = remembered("rocknix");
    let export = |sets: &[i64]| {
        let mut request = whole("rocknix", &card.root, &[]);
        request.scope.added = sets.to_vec();
        write(&card.vault, planned(&card.vault, &request), &()).unwrap();
        // The export gave the card another mark.
        super::destinations::move_here(&card.vault, card.destination, &card.root).unwrap();
    };
    card.update();
    export(&card.sets[..1]);
    assert_eq!(card.titles()[0], "Orbit Kite");
    card.edit(0, Field::Title, "Orbit Kite DX");
    card.update();
    assert_eq!(card.titles()[0], "Orbit Kite DX");

    card.leave_out(&[1, 2, 3]);
    card.edit(0, Field::Title, "Orbit Kite");
    card.update();
    export(&card.sets);
    assert_eq!(card.titles(), longer(&[0, 1, 2, 3]));
    card.edit(0, Field::Title, "Kite");
    card.update();
    assert_eq!(card.titles()[0], "Kite");
}

#[test]
fn a_title_changed_on_the_card_comes_back_without_the_version() {
    let card = remembered("rocknix");
    card.rename("Orbit Kite (bootleg)", "Falling Kite (bootleg)");
    card.rename("Orbit Kite (hack)", "Hacked Kite");
    // Only the app's addition is gone, which is no title of the person's.
    card.rename("Orbit Kite (World, set 1)", "Orbit Kite");
    assert_eq!(card.bring().questions, 2);
    let expected = [(2, "Falling Kite"), (3, "Hacked Kite")]
        .map(|(set, title)| (Some(card.sets[set]), title.to_string()));
    let mut asked = card.asked();
    asked.sort();
    assert_eq!(asked, expected);
    assert_eq!(card.bring().questions, 0);

    // A version that the person's own title ends with belongs to it.
    card.edit(1, Field::Title, "Kite (World, set 2)");
    card.update();
    card.rename("Kite (World, set 2)", "Kites (World, set 2)");
    card.bring();
    let last = (Some(card.sets[1]), "Kites (World, set 2)".to_string());
    assert!(card.asked().contains(&last), "{:?}", card.asked());
}

#[test]
fn games_without_a_version_that_tells_them_apart_keep_their_title() {
    let (dir, vault) = vault();
    for (set, version) in [("okite", "World"), ("okitea", "World")] {
        add(&vault, "fbneo", set, version);
    }
    let card = dir.path().join("card");
    fs::create_dir(&card).unwrap();
    let request = whole("rocknix", &card, &["fbneo"]);
    let (_, report) = write(&vault, planned(&vault, &request), &()).unwrap();
    assert_eq!(titles(&card), ["Orbit Kite"; 2]);
    assert!(!report.notices.iter().any(|notice| matches!(notice, Notice::LongerTitles { .. })));
}

#[test]
fn a_person_s_list_names_the_games_as_the_consoles_list_does() {
    let (dir, vault, sets) = filled("fbneo");
    let list = vault.catalog.new_list("Arcade night", None).unwrap();
    vault.catalog.add_to_list(list, &sets).unwrap();
    let card = dir.path().join("card");
    fs::create_dir(&card).unwrap();
    let request = on_device(&vault, whole("retroarch-linux", &card, &["fbneo"]));
    write(&vault, planned(&vault, &request), &()).unwrap();
    // The list alone, whose games are there from before.
    let request = Request { scope: Default::default(), game_lists: vec![list], ..request };
    let plan = planned(&vault, &request);
    let path = plan.game_lists[0].path.clone().unwrap();
    write(&vault, plan, &()).unwrap();
    let written = fs::read_to_string(card.join(path)).unwrap();
    for title in longer(&[0, 1, 2, 3]) {
        assert!(written.contains(&title), "{written}");
    }
}

#[test]
fn an_import_of_the_apps_own_card_brings_no_longer_title() {
    let card = remembered("rocknix");
    card.edit(0, Field::Revision, "Japan");
    let choices = Choices {
        overwrite: Overwrite {
            details: [(Field::Title, Rule::Overwrite)].into(),
            ..Overwrite::default()
        },
        ..Choices::default()
    };
    let import = || {
        let request = import::Request {
            chosen: card.root.clone(),
            found: detect(&card.root).remove(0),
            media: None,
        };
        let reference = Reference::none();
        let source =
            Source::read(request, Lists { reference: &reference, arcade: &[] }, &()).unwrap();
        let id = import::begin(&card.vault, &source, &choices).unwrap();
        import::run(&card.vault, &source, &choices, &reference, id, &()).unwrap()
    };
    let shown = || {
        let releases = card.vault.catalog.releases(&card.sets).unwrap();
        releases.iter().map(|release| release.title().to_string()).collect::<Vec<_>>()
    };
    let report = import();
    assert_eq!((report.games_added, report.games_existing), (0, 4));
    assert_eq!(shown(), ["Orbit Kite"; 4]);
    card.rename("Orbit Kite (bootleg)", "Falling Kite (bootleg)");
    import();
    assert_eq!(shown(), ["Orbit Kite", "Orbit Kite", "Falling Kite", "Orbit Kite"]);
    drop(card.dir);
}
