//! Versions and titles of arcade games, filled in from the lists that the person added (D-140).

use super::arcade_sets::{add, as_before, databases, look_up, set};
use super::*;
use crate::catalog::edits::Edit;
use crate::catalog::questions::{ARCADE_TITLE, Proposal, Question, QuestionState};
use crate::catalog::search::{Filter, Sort};
use crate::reference::database_details::{Filled, fill};
use crate::testing::{details, vault};
use fixtures::{tree, zip};
use formats::model::Field;
use tempfile::{TempDir, tempdir};

/// Each set with its description, its parent and its files, which hold their own name.
const SETS: [(&str, &str, &str, &[&str]); 8] = [
    ("orbitk", "Orbit Kite (World, set 1)", "", &["a", "b", "world", "boot1", "boot2"]),
    ("orbitka", "Orbit Kite (World, set 2)", "orbitk", &["a", "b", "set2", "boot1", "boot2"]),
    ("orbitkj", "Orbit Kite (Japan)", "orbitk", &["a", "b", "japan", "boot1", "boot2"]),
    ("orbitkb", "Orbit Dash (bootleg of Orbit Kite)", "orbitk", &["a", "dash", "more"]),
    ("orbitkh", "Orbit Kite (Turbo, hack)", "orbitk", &["a", "b", "turbo", "boot1", "boot2"]),
    ("orbitp", "Orbit Plain", "", &["plain"]),
    ("orbitt", "Orbit Tide / Wave Battle (Asia)", "", &["tide"]),
    ("orbbios", "Orbit BIOS", "", &["boot1", "boot2"]),
];

fn list(name: &str) -> String {
    let games = SETS.map(|(set, description, parent, files)| {
        let roms = files.iter().map(|file| {
            let crc = crc32fast::hash(file.as_bytes());
            format!(r#"<rom name="{file}" size="{}" crc="{crc:08x}"/>"#, file.len())
        });
        let parent = match parent {
            "" => String::new(),
            parent => format!(r#" cloneof="{parent}" romof="{parent}""#),
        };
        let roms: String = roms.collect();
        format!(
            r#"<game name="{set}"{parent}><description>{description}</description>{roms}</game>"#
        )
    });
    format!(
        "<datafile><header><name>{name}</name><version>1</version></header>{}</datafile>",
        games.concat()
    )
}

const FBNEO: &str = "FinalBurn Neo - Arcade Games";

/// A vault with these archives, looked up in the list. Each game with a title has it from an
/// imported library.
fn setup(games: &[(&str, &[u8], Option<&str>)]) -> (TempDir, Vault) {
    let (source, (dir, vault)) = (tempdir().unwrap(), vault());
    let files: Vec<(&str, &[u8])> = games.iter().map(|(name, data, _)| (*name, *data)).collect();
    tree(&source.path().join("fbneo"), &files);
    import(&vault, &read(source.path()));
    let library = vault.catalog.add_source("es-de", None, "/cards/old").unwrap();
    for (name, _, title) in games {
        if let Some(title) = title {
            let title = details(Some(library), &[(Field::Title, title)]);
            vault.catalog.merge_fields(id(&vault, name), &title).unwrap();
        }
    }
    add(&vault, &list(FBNEO), None);
    look_up(&vault);
    (dir, vault)
}

fn id(vault: &Vault, file: &str) -> i64 {
    let games = releases(vault);
    games.iter().find(|game| game.entry().is_some_and(|e| e.name == file)).unwrap().id
}

fn fill_in(vault: &Vault) -> Filled {
    fill(&vault.catalog, &databases(vault), &()).unwrap()
}

fn shown(vault: &Vault, file: &str, field: Field) -> Option<String> {
    vault.catalog.field(id(vault, file), field).unwrap().shown().map(String::from)
}

fn versions(vault: &Vault, files: &[&str]) -> Vec<String> {
    let version = |file: &&str| shown(vault, file, Field::Revision).unwrap_or_default();
    files.iter().map(version).collect()
}

fn offered(vault: &Vault) -> Vec<Question> {
    let open = vault.catalog.questions(QuestionState::Open).unwrap();
    open.into_iter().filter(|question| question.group == ARCADE_TITLE).collect()
}

fn undo(vault: &Vault) {
    vault.catalog.undo(vault.catalog.last_change().unwrap().unwrap().id).unwrap();
}

const KITES: [&str; 4] = ["orbitk.zip", "orbitka.zip", "orbitkb.zip", "orbitkh.zip"];

fn kites() -> (TempDir, Vault) {
    let whole = |at: usize| set(SETS[at].3);
    setup(&[
        (KITES[0], &whole(0), Some("Orbit Kite")),
        (KITES[1], &whole(1), Some("Orbit Kite")),
        (KITES[2], &whole(3), Some("Orbit Kite")),
        (KITES[3], &whole(4), Some("Orbit kite!")),
    ])
}

#[test]
fn sets_with_one_title_get_four_versions_and_undo_takes_all_of_it_back() {
    let (_dir, vault) = kites();
    let before = releases(&vault);
    let filled = fill_in(&vault);
    assert_eq!(filled, Filled { games: 4, fields: 4, titles: 1 });
    let expected = ["World, set 1", "World, set 2", "bootleg of Orbit Kite", "Turbo, hack"];
    assert_eq!(versions(&vault, &KITES), expected);
    // Nobody's title changes by itself, and the search finds the versions.
    assert_eq!(titles(&vault).iter().filter(|title| *title == "Orbit Kite").count(), 3);
    let found = Filter { text: "turbo".into(), ..Filter::default() };
    assert_eq!(vault.catalog.list(&found, Sort::Title, false, 0, 9).unwrap().total, 1);
    assert_eq!(fill_in(&vault), Filled::default(), "nothing is left");

    let change = vault.catalog.last_change().unwrap().unwrap();
    assert_eq!((change.action.as_str(), change.games), ("database_details", 4));
    undo(&vault);
    assert_eq!(releases(&vault), before);
    assert!(offered(&vault).is_empty());
    assert_eq!(vault.catalog.list(&found, Sort::Title, false, 0, 9).unwrap().total, 0);
    assert_eq!(fill_in(&vault), filled);
}

#[test]
fn a_title_of_the_list_is_offered_and_an_answer_stays() {
    let (_dir, vault) = kites();
    let catalog = &vault.catalog;
    fill_in(&vault);
    let asked = offered(&vault);
    let [question] = &asked[..] else { panic!("{asked:?}") };
    let Proposal::Field { field: Field::Title, value, .. } = &question.proposal else { panic!() };
    assert_eq!((question.release, value.as_str()), (Some(id(&vault, KITES[2])), "Orbit Dash"));

    // Refused: not asked again, also by another list with the same title.
    catalog.answer(&[question.id], QuestionState::Rejected).unwrap();
    add(&vault, &list("MAME"), None);
    look_up(&vault);
    assert_eq!(fill_in(&vault).titles, 0);
    assert_eq!(shown(&vault, KITES[2], Field::Title).as_deref(), Some("Orbit Kite"));
    undo(&vault);

    // Accepted: the person's own, which the library doesn't replace, until Undo.
    catalog.answer(&[question.id], QuestionState::Accepted).unwrap();
    assert_eq!(shown(&vault, KITES[2], Field::Title).as_deref(), Some("Orbit Dash"));
    undo(&vault);
    assert_eq!(shown(&vault, KITES[2], Field::Title).as_deref(), Some("Orbit Kite"));
    catalog.answer(&[question.id], QuestionState::Accepted).unwrap();
    let library = catalog.sources().unwrap().iter().find(|s| s.root == "/cards/old").unwrap().id;
    let again = details(Some(library), &[(Field::Title, "Orbit Kite II")]);
    catalog.merge_fields(id(&vault, KITES[2]), &again).unwrap();
    assert_eq!(shown(&vault, KITES[2], Field::Title).as_deref(), Some("Orbit Dash"));
}

#[test]
fn one_of_several_names_in_the_list_is_no_other_title() {
    let tide = set(&["tide"]);
    for (title, titles) in [("Wave Battle", 0), ("Orbit Tide", 0), ("Battle", 1)] {
        let (_dir, vault) = setup(&[("orbitt.zip", &tide, Some(title))]);
        assert_eq!(fill_in(&vault), Filled { games: 1, fields: 1, titles }, "{title}");
    }
}

#[test]
fn a_title_that_the_person_wrote_or_cleared_is_never_asked_about() {
    let (_dir, vault) = kites();
    let catalog = &vault.catalog;
    let games = [id(&vault, KITES[0]), id(&vault, KITES[2])];
    catalog.edit(&games[..1], Field::Title, &Edit::Set("My Kite".into())).unwrap();
    catalog.edit(&games[1..], Field::Title, &Edit::Clear).unwrap();
    assert_eq!(fill_in(&vault).titles, 0);
    assert_eq!(shown(&vault, KITES[2], Field::Title), None);

    // Written while the offer waits: it is gone, and a yes from an old window changes nothing.
    catalog.edit(&games[1..], Field::Title, &Edit::UseOriginal).unwrap();
    assert_eq!(fill_in(&vault).titles, 1);
    let question = offered(&vault)[0].id;
    catalog.edit(&games[1..], Field::Title, &Edit::Set("My Dash".into())).unwrap();
    assert!(offered(&vault).is_empty());
    catalog.answer(&[question], QuestionState::Accepted).unwrap();
    assert_eq!(shown(&vault, KITES[2], Field::Title).as_deref(), Some("My Dash"));
}

#[test]
fn only_an_empty_title_or_version_is_filled() {
    let whole = |at: usize| set(SETS[at].3);
    let (_dir, vault) = setup(&[
        ("ORBITK.zip", &whole(0), None),
        ("orbitka.zip", &whole(1), None),
        ("orbitkj.zip", &whole(2), None),
        ("orbitkh.zip", &whole(4), None),
        ("orbitp.zip", &whole(5), None),
        ("orbitkx.zip", &whole(0), None),
    ]);
    let catalog = &vault.catalog;
    let library = catalog.sources().unwrap()[0].id;
    let own = details(Some(library), &[(Field::Revision, "Old words")]);
    catalog.merge_fields(id(&vault, "orbitka.zip"), &own).unwrap();
    let edit = |file, field, edit| catalog.edit(&[id(&vault, file)], field, &edit).unwrap();
    edit("orbitkj.zip", Field::Revision, Edit::Set("Mine".into()));
    edit("orbitkh.zip", Field::Revision, Edit::Clear);
    edit("orbitkh.zip", Field::Title, Edit::Clear);

    assert_eq!(fill_in(&vault), Filled { games: 4, fields: 5, titles: 0 });
    let files = ["ORBITK.zip", "orbitka.zip", "orbitkj.zip", "orbitkh.zip", "orbitp.zip"];
    assert_eq!(versions(&vault, &files), ["World, set 1", "Old words", "Mine", "", ""]);
    let titles = files.map(|file| shown(&vault, file, Field::Title).unwrap_or_default());
    assert_eq!(titles, ["Orbit Kite", "Orbit Kite", "Orbit Kite", "", "Orbit Plain"]);
    // No list names this one, however alike its name and its content are.
    let unknown = ["orbitkx.zip"];
    assert_eq!(versions(&vault, &unknown), [""]);
    assert_eq!(shown(&vault, unknown[0], Field::Title), None);
}

#[test]
fn a_version_says_when_the_archive_holds_another_set_than_its_name() {
    let broken = b"no archive".to_vec();
    let older = zip(&[("a", b"a"), ("b", b"b"), ("world", b"another dump")]);
    for (archive, version) in [
        // All of the Japanese set, and not all of its own.
        (set(&["a", "b", "japan", "boot1", "boot2"]), "World, set 1, by file name"),
        // Another game.
        (set(&["plain"]), "World, set 1, by file name"),
        // Its own, also beside another.
        (set(&["a", "b", "world", "boot1", "boot2"]), "World, set 1"),
        (set(&["a", "b", "world", "japan", "boot1", "boot2"]), "World, set 1"),
        // No set of the list is there in full, so the list can't tell.
        (set(&["a", "b"]), "World, set 1"),
        (set(&["a", "b", "japan"]), "World, set 1"),
        (older, "World, set 1"),
        (set(&["who.knows"]), "World, set 1"),
        (broken, "World, set 1"),
        // A BIOS in the archive of a game is not another game.
        (set(&["a", "b", "boot1", "boot2"]), "World, set 1"),
    ] {
        let (_dir, vault) = setup(&[("orbitk.zip", &archive, None)]);
        fill_in(&vault);
        assert_eq!(versions(&vault, &["orbitk.zip"]), [version]);
    }
}

#[test]
fn a_list_without_descriptions_fills_nothing_until_it_is_read_again() {
    let (_dir, vault) = setup(&[("orbitk.zip", &set(SETS[0].3), None)]);
    as_before(&vault, "0001");
    assert_eq!(fill_in(&vault), Filled::default());
    add(&vault, &list(FBNEO), Some("0001"));
    look_up(&vault);
    assert_eq!(fill_in(&vault), Filled { games: 1, fields: 2, titles: 0 });
}
