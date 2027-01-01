//! Arcade games compared with the lists that the person added as databases.

use super::*;
use crate::catalog::matches::Match;
use crate::reference::{database_details, database_files};
use crate::testing::vault;
use fixtures::{disc, tree, zip};
use formats::arcade::Differences;
use formats::model::Field;
use rusqlite::Connection;
use std::collections::BTreeMap;
use std::fs;
use tempfile::tempdir;

/// Two sets of one game, a set that is one disk, and a BIOS. Files hold their own name.
fn list(name: &str) -> String {
    let rom = |name: &str, merge: bool| {
        let crc = crc32fast::hash(name.as_bytes());
        let merge = if merge { format!(r#" merge="{name}""#) } else { String::new() };
        format!(r#"<rom name="{name}"{merge} size="{}" crc="{crc:08x}"/>"#, name.len())
    };
    format!(
        r#"<datafile><header><name>{name}</name><version>1</version></header>
        <game name="orbitk" romof="orbbios"><description>Orbit Kite (World)</description>
          <year>1991</year><manufacturer>Moon</manufacturer>{}{}{}</game>
        <game name="orbitkj" cloneof="orbitk" romof="orbitk"><year>1992</year>
          <description>Orbit Kite (Japan)</description>{}{}{}</game>
        <game name="orbitd"><description>Orbit Disk</description><year>1999</year>
          <disk name="orbitd" sha1="aa"/></game>
        <game name="orbbios" isbios="yes"><description>Orbit BIOS</description>
          <year>1990</year>{}</game></datafile>"#,
        rom("shared", false),
        rom("parent.bin", false),
        rom("boot.bin", true),
        rom("shared", true),
        rom("japan.bin", false),
        rom("boot.bin", true),
        rom("boot.bin", false),
    )
}

const FBNEO: &str = "FinalBurn Neo - Arcade Games";

pub(super) fn set(files: &[&str]) -> Vec<u8> {
    let members: Vec<(&str, &[u8])> = files.iter().map(|name| (*name, name.as_bytes())).collect();
    zip(&members)
}

/// One game for each way that a list can know it.
fn library(root: &Path) {
    let older = zip(&[("JAPAN.bin", b"another dump"), ("extra", b"extra")]);
    tree(
        &root.join("fbneo"),
        &[
            ("orbitk.zip", &set(&["shared", "parent.bin"])),
            ("orbitkj.zip", &older),
            ("orbitd.chd", &disc::chd(1, b"CHT2", None)),
            ("mystery.zip", &set(&["who.knows"])),
        ],
    );
}

/// Adds a list as a database of the vault, or in the place of one.
pub(super) fn add(vault: &Vault, text: &str, replaces: Option<&str>) -> String {
    let dir = tempdir().unwrap();
    fixtures::write(dir.path(), "sets.dat", text.as_bytes());
    let folder = database_files::folder(vault);
    let prepared = database_files::read(&dir.path().join("sets.dat"), &folder, &()).unwrap();
    database_files::add(prepared, &folder, &BTreeMap::new(), replaces).unwrap()
}

/// What an earlier version kept of a list: nothing but details.
pub(super) fn as_before(vault: &Vault, id: &str) {
    let path = database_files::folder(vault).join(format!("{id}.sqlite"));
    let old = "DELETE FROM details WHERE name = '' OR field IN ('set', 'description')";
    assert!(Connection::open(path).unwrap().execute(old, []).unwrap() > 4);
}

pub(super) fn databases(vault: &Vault) -> Reference {
    let (reference, broken) =
        Reference::open_all(&database_files::files(&database_files::folder(vault)).unwrap());
    assert!(broken.is_empty());
    reference
}

pub(super) fn look_up(vault: &Vault) {
    recognise(vault, &databases(vault), &()).unwrap();
}

/// Each game's file with its match.
fn found(vault: &Vault) -> BTreeMap<String, Option<Match>> {
    let games = releases(vault).into_iter();
    games
        .map(|game| {
            let found = vault.catalog.matches(&[game.id]).unwrap().remove(&game.id);
            (game.entry().unwrap().name.clone(), found)
        })
        .collect()
}

/// How each game is known: by `content`, by `name` or not.
fn known(vault: &Vault) -> Vec<(String, &'static str)> {
    let how = |found: Option<Match>| match found {
        Some(Match { verified: true, .. }) => "content",
        Some(found) => {
            assert_eq!((found.algo.as_str(), found.by_checksum()), ("name", false));
            "name"
        }
        None => "-",
    };
    found(vault).into_iter().map(|(file, found)| (file, how(found))).collect()
}

const ALL: [(&str, &str); 4] = [
    ("mystery.zip", "-"),
    ("orbitd.chd", "name"),
    ("orbitk.zip", "content"),
    ("orbitkj.zip", "name"),
];

fn is_all(vault: &Vault) {
    let known = known(vault);
    let known: Vec<(&str, &str)> = known.iter().map(|(file, how)| (file.as_str(), *how)).collect();
    assert_eq!(known, ALL);
}

#[test]
fn arcade_games_are_the_same_whether_their_list_came_before_or_after_them() {
    let dir = tempdir().unwrap();
    library(dir.path());
    let ((_before_dir, before), (_after_dir, after)) = (vault(), vault());
    add(&before, &list(FBNEO), None);
    import(&before, &read(dir.path()));
    look_up(&before);

    import(&after, &read(dir.path()));
    look_up(&after);
    assert!(found(&after).values().all(Option::is_none));
    add(&after, &list(FBNEO), None);
    look_up(&after);

    is_all(&after);
    assert_eq!(found(&before), found(&after));
    let games = |vault: &Vault| {
        let games = releases(vault).into_iter();
        let parts = |game: &Release| {
            game.parts.iter().map(|p| (p.name.clone(), p.file.is_some())).collect::<Vec<_>>()
        };
        games.map(|game| (game.title().to_string(), game.kind, parts(&game))).collect::<Vec<_>>()
    };
    assert_eq!(games(&before), games(&after));
    let match_ = found(&after)["orbitk.zip"].clone().unwrap();
    assert_eq!((match_.list.as_str(), match_.entry.as_str()), (FBNEO, "orbitk"));
    // Nobody is asked, and nothing is filled or renamed without the person (D-93).
    assert!(after.catalog.database_updates().unwrap().is_empty());
    assert!(releases(&after).iter().all(|game| game.shown(Field::ReleaseDate).is_none()));
    assert!(titles(&after).contains(&"orbitk".to_string()));
}

#[test]
fn a_list_that_an_earlier_version_read_knows_names_until_it_is_read_again() {
    let dir = tempdir().unwrap();
    library(dir.path());
    let (_vault_dir, vault) = vault();
    let id = add(&vault, &list(FBNEO), None);
    as_before(&vault, &id);
    let about = |id: &str| {
        let path = database_files::folder(&vault).join(format!("{id}.sqlite"));
        database_files::about(&path).unwrap()
    };
    assert!(about(&id).read_again);
    import(&vault, &read(dir.path()));
    look_up(&vault);
    assert!(
        known(&vault)
            .iter()
            .all(|(file, how)| *how == ["name", "-"][usize::from(file.starts_with('m'))])
    );

    // The same version of the list, now with its chip files.
    add(&vault, &list(FBNEO), Some(&id));
    let about = about(&id);
    assert!(!about.read_again);
    let given = [Field::ReleaseDate, Field::Developer, Field::Title, Field::Revision];
    assert_eq!(about.fields, given);
    look_up(&vault);
    is_all(&vault);
}

#[test]
fn a_game_known_by_its_name_says_what_differs() {
    let dir = tempdir().unwrap();
    library(dir.path());
    let (_vault_dir, vault) = vault();
    add(&vault, &list(FBNEO), None);
    import(&vault, &read(dir.path()));
    look_up(&vault);
    let differs = |file: &str| {
        let games = releases(&vault);
        let game = games.iter().find(|game| game.entry().unwrap().name == file).unwrap();
        crate::import::recognise::set_differences(&vault, &databases(&vault), game).unwrap()
    };
    let other = vec!["japan.bin".to_string()];
    let expected = Differences { other, parent: Some("orbitk".into()), ..Default::default() };
    assert_eq!(differs("orbitkj.zip"), Some(expected));
    // A list doesn't say what is in a disk image, and nothing of a set that it lacks.
    assert_eq!((differs("orbitd.chd"), differs("mystery.zip")), (None, None));
}

#[test]
fn an_archive_that_cant_be_read_is_known_by_its_name() {
    let dir = tempdir().unwrap();
    tree(&dir.path().join("cps1"), &[("orbitk.zip", b"no archive"), ("orbitkj.7z", b"broken")]);
    let (_vault_dir, vault) = vault();
    add(&vault, &list(FBNEO), None);
    import(&vault, &read(dir.path()));
    look_up(&vault);
    assert!(known(&vault).iter().all(|(_, how)| *how == "name"), "{:?}", known(&vault));
}

#[test]
fn a_game_moved_to_another_arcade_system_stays_recognised() {
    let dir = tempdir().unwrap();
    library(dir.path());
    let (_vault_dir, vault) = vault();
    add(&vault, &list(FBNEO), None);
    import(&vault, &read(dir.path()));
    look_up(&vault);
    let before = found(&vault);
    let games = vault.catalog.all_releases().unwrap();
    crate::manage::change_system(&vault, &games, "cps1").unwrap();
    assert_eq!(found(&vault), before);
    look_up(&vault);
    assert_eq!(found(&vault), before);
}

/// The chosen list is for the person's emulator. A database still knows what it lacks.
#[test]
fn the_list_that_the_person_chose_goes_before_the_databases() {
    let (dir, lists) = (tempdir().unwrap(), tempdir().unwrap());
    library(dir.path());
    let (_vault_dir, vault) = vault();
    add(&vault, &list(FBNEO), None);
    import(&vault, &read(dir.path()));
    look_up(&vault);
    // Details that the databases filled stay when another list knows the same set.
    let filled = database_details::fill(&vault.catalog, &databases(&vault), &()).unwrap();
    assert_eq!((filled.games, filled.fields), (3, 9));
    let chosen = list("Mine").replace("orbitd", "other");
    fixtures::write(lists.path(), "mine.dat", chosen.as_bytes());
    vault.catalog.set_arcade_list(Some(&lists.path().join("mine.dat"))).unwrap();
    // A match by content stays until the files change.
    look_up(&vault);
    let lists_of = || {
        let found = found(&vault);
        ["orbitk.zip", "orbitkj.zip", "orbitd.chd"].map(|f| found[f].clone().unwrap().list)
    };
    assert_eq!(lists_of(), [FBNEO, "Mine", FBNEO]);
    assert_eq!(
        releases(&vault).iter().filter(|g| g.shown(Field::ReleaseDate).is_some()).count(),
        3
    );
    fs::remove_file(lists.path().join("mine.dat")).unwrap();
    look_up(&vault);
}

#[test]
fn a_database_says_how_many_games_it_knows_also_when_another_one_was_first() {
    let dir = tempdir().unwrap();
    library(dir.path());
    let (_vault_dir, vault) = vault();
    for name in [FBNEO, "MAME"] {
        add(&vault, &list(name), None);
    }
    import(&vault, &read(dir.path()));
    look_up(&vault);
    assert!(found(&vault).values().flatten().all(|found| found.list == FBNEO));
    for path in database_files::files(&database_files::folder(&vault)).unwrap() {
        let one = Reference::open(&path).unwrap();
        let known = crate::import::recognise::count_known(&vault, &one).unwrap();
        assert_eq!((known.games, known.by_name), (3, 2));
    }
}
