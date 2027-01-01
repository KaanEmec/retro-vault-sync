use std::collections::BTreeMap;
use std::path::Path;

use super::*;
use crate::catalog::edits::Edit;
use crate::catalog::files::FileKind;
use crate::catalog::matches::Match;
use crate::catalog::releases::{NewRelease, Role};
use crate::catalog::search::{Filter, Sort};
use crate::reference::database_files::{add, files, read, read_files};
use crate::testing::{details, game, listed_file, part, vault};
use crate::vault::Vault;
use fixtures::write;
use tempfile::{TempDir, tempdir};

/// libretro's lists for one console, one per kind of detail, as libretro-database has them.
/// Moon Racer has another genre and developer than Orbit Kite.
fn libretro(folder: &Path) -> Vec<std::path::PathBuf> {
    let console = "Nintendo - Super Nintendo Entertainment System";
    let lists = [
        ("genre", "genre \"Shoot'em Up\"", "genre \"Racing\""),
        ("releaseyear", "releaseyear \"1991\"", "releaseyear \"1991\""),
        ("maxusers", "users 2", "users 2"),
        ("developer", "developer \"Nobody\"", "developer \"Racers Inc\""),
        ("publisher", "publisher \"Somebody\"", "publisher \"Somebody\""),
        ("franchise", "franchise \"Orbit\"", "franchise \"Orbit\""),
    ];
    let mut paths = Vec::new();
    for (kind, kite, racer) in lists {
        let text = format!(
            "clrmamepro (\n\tname \"{console}\"\n)\n\ngame (\n\tcomment \"Orbit Kite (USA)\"\n\
             \t{kite}\n\trom ( crc 0000000A )\n)\n\ngame (\n\tcomment \"Moon Racer (Europe)\"\n\
             \t{racer}\n\trom ( crc 0000000B )\n)\n"
        );
        let name = format!("{console} ({kind}).dat");
        write(folder, &name, text.as_bytes());
        paths.push(folder.join(name));
    }
    paths
}

/// Adds the files as one database named `name`, as a download does.
fn add_database(dir: &Path, name: &str, files: &[std::path::PathBuf]) {
    let databases = dir.join("databases");
    let prepared = read_files(name, "invented", files, &databases, &()).unwrap();
    add(prepared, &databases, &BTreeMap::new(), None).unwrap();
}

/// Adds one file from the computer, which is a database of its own named by the file.
fn add_file(dir: &Path, name: &str, content: &str) {
    write(&dir.join("desk"), name, content.as_bytes());
    let databases = dir.join("databases");
    let prepared = read(&dir.join("desk").join(name), &databases, &()).unwrap();
    add(prepared, &databases, &BTreeMap::new(), None).unwrap();
}

fn reference(dir: &Path) -> Reference {
    let (reference, broken) = Reference::open_all(&files(&dir.join("databases")).unwrap());
    assert!(broken.is_empty(), "{broken:?}");
    reference
}

/// A game with one file, whose title is a guess from the file name.
fn add_game(vault: &Vault, system: &str, file: &str) -> i64 {
    let catalog = &vault.catalog;
    let id = listed_file(catalog, FileKind::Rom, &format!("roms/{system}/{file}"), 4);
    let release = NewRelease { parts: vec![part(file, id, Role::Entry)], ..game(system, file) };
    catalog.add_release(&release).unwrap()
}

/// Recognises a game as an entry of a list, as a match by content does.
fn recognised(vault: &Vault, release: i64, entry: &str) {
    let entry = Match {
        database: "no-intro".into(),
        list: "Nintendo - Super Nintendo Entertainment System".into(),
        version: "1".into(),
        entry: entry.into(),
        algo: "sha1".into(),
        verified: true,
    };
    vault.catalog.set_match(release, &entry).unwrap();
}

fn shown(vault: &Vault, release: i64, field: Field) -> Option<String> {
    vault.catalog.field(release, field).unwrap().shown().map(String::from)
}

fn all_shown(vault: &Vault, release: i64) -> Vec<Option<String>> {
    FIELDS.iter().map(|&field| shown(vault, release, field)).collect()
}

fn some(values: &[&str]) -> Vec<Option<String>> {
    values.iter().map(|value| Some(value.to_string()).filter(|v| !v.is_empty())).collect()
}

fn setup() -> (TempDir, TempDir, Vault) {
    let dir = tempdir().unwrap();
    let (vault_dir, vault) = vault();
    (dir, vault_dir, vault)
}

#[test]
fn a_console_game_gets_every_detail_of_the_entry_it_was_recognised_as() {
    let (dir, _vault_dir, vault) = setup();
    add_database(dir.path(), "libretro-database", &libretro(&dir.path().join("lists")));
    // Recognised as a No-Intro entry, whatever its file is called.
    let kite = add_game(&vault, "snes", "kite.sfc");
    recognised(&vault, kite, "Orbit Kite (USA)");
    // A file name alone fills nothing: the file may be another game than its name says.
    let racer = add_game(&vault, "snes", "Moon Racer (Europe).sfc");
    // Another console's game of that entry is not it.
    let other = add_game(&vault, "megadrive", "Orbit Kite (USA).md");
    recognised(&vault, other, "Orbit Kite (USA)");

    let filled = fill(&vault.catalog, &reference(dir.path()), &()).unwrap();
    assert_eq!(filled, Filled { games: 1, fields: 6, titles: 0 });
    let all = some(&["Shoot'em Up", "1991", "1-2", "Nobody", "Somebody", "Orbit"]);
    assert_eq!(all_shown(&vault, kite), all);
    assert_eq!(all_shown(&vault, racer), some(&["", "", "", "", "", ""]));
    assert_eq!(all_shown(&vault, other), some(&["", "", "", "", "", ""]));
    let values = vault.catalog.database_values(kite).unwrap();
    assert_eq!(values[&Field::Genre], [("libretro-database".into(), "Shoot'em Up".into())]);
    assert_eq!(values.len(), 6);
}

#[test]
fn a_recognised_game_gets_nothing_from_the_entry_its_file_name_points_to() {
    let (dir, _vault_dir, vault) = setup();
    add_database(dir.path(), "libretro-database", &libretro(&dir.path().join("lists")));
    let game = add_game(&vault, "snes", "Moon Racer (Europe).sfc");
    recognised(&vault, game, "Orbit Kite (USA)");
    fill(&vault.catalog, &reference(dir.path()), &()).unwrap();
    let values = vault.catalog.database_values(game).unwrap();
    assert_eq!(shown(&vault, game, Field::Developer).as_deref(), Some("Nobody"));
    assert_eq!(values[&Field::Developer].len(), 1, "{values:?}");
    assert_eq!(shown(&vault, game, Field::Genre).as_deref(), Some("Shoot'em Up"));
}

#[test]
fn a_match_by_name_alone_fills_nothing_until_the_person_accepts_it() {
    use crate::catalog::questions::{NewQuestion, Proposal, QuestionState};
    let (dir, _vault_dir, vault) = setup();
    add_database(dir.path(), "libretro-database", &libretro(&dir.path().join("lists")));
    let catalog = &vault.catalog;
    let game = add_game(&vault, "snes", "Orbit Kite (USA).sfc");
    let by_name = Match {
        database: "no-intro".into(),
        list: "Nintendo - Super Nintendo Entertainment System".into(),
        version: "1".into(),
        entry: "Orbit Kite (USA)".into(),
        algo: "name".into(),
        verified: false,
    };
    catalog.set_match(game, &by_name).unwrap();
    assert_eq!(fill(catalog, &reference(dir.path()), &()).unwrap().fields, 0);

    let question = NewQuestion {
        group: "database-match".into(),
        subject: "database-match:1:no-intro:Orbit Kite (USA)".into(),
        release: Some(game),
        proposal: Proposal::Field {
            field: Field::Title,
            value: "Orbit Kite".into(),
            raw: None,
            source: None,
            matched: Some(by_name),
        },
    };
    assert!(catalog.ask(&question).unwrap());
    let asked = catalog.questions(QuestionState::Open).unwrap();
    catalog.answer(&[asked[0].id], QuestionState::Accepted).unwrap();
    assert_eq!(catalog.matches(&[game]).unwrap()[&game].algo, "answer");
    assert_eq!(fill(catalog, &reference(dir.path()), &()).unwrap().fields, 6);
}

#[test]
fn a_new_match_drops_the_details_of_the_entry_before_and_the_next_run_fills_the_new_ones() {
    let (dir, _vault_dir, vault) = setup();
    add_database(dir.path(), "libretro-database", &libretro(&dir.path().join("lists")));
    let catalog = &vault.catalog;
    let game = add_game(&vault, "snes", "racer.sfc");
    recognised(&vault, game, "Orbit Kite (USA)");
    catalog.edit(&[game], Field::Series, &Edit::Set("Mine".into())).unwrap();
    fill(catalog, &reference(dir.path()), &()).unwrap();
    assert_eq!(shown(&vault, game, Field::Developer).as_deref(), Some("Nobody"));

    recognised(&vault, game, "Moon Racer (Europe)");
    assert_eq!(shown(&vault, game, Field::Developer), None);
    assert_eq!(shown(&vault, game, Field::Series).as_deref(), Some("Mine"), "an edit stays");
    assert!(catalog.database_values(game).unwrap().is_empty());
    fill(catalog, &reference(dir.path()), &()).unwrap();
    assert_eq!(shown(&vault, game, Field::Developer).as_deref(), Some("Racers Inc"));
    assert_eq!(shown(&vault, game, Field::Genre).as_deref(), Some("Racing"));
}

#[test]
fn a_library_that_brings_a_filled_in_value_makes_it_its_own_and_undo_leaves_it() {
    let (dir, _vault_dir, vault) = setup();
    add_database(dir.path(), "libretro-database", &libretro(&dir.path().join("lists")));
    let catalog = &vault.catalog;
    let game = add_game(&vault, "snes", "kite.sfc");
    recognised(&vault, game, "Orbit Kite (USA)");
    fill(catalog, &reference(dir.path()), &()).unwrap();
    let change = catalog.last_change().unwrap().unwrap();
    let source = catalog.add_source("es-de", None, "/cards/old").unwrap();
    catalog.merge_fields(game, &details(Some(source), &[(Field::Developer, "Nobody")])).unwrap();
    assert_eq!(catalog.field(game, Field::Developer).unwrap().source, Some(source));
    assert_eq!(catalog.last_change().unwrap(), None, "the filling can no longer be undone");
    assert!(catalog.undo(change.id).is_err());
    assert_eq!(shown(&vault, game, Field::Developer).as_deref(), Some("Nobody"));
}

#[test]
fn an_imported_value_an_edit_and_a_cleared_field_stay_as_they_are() {
    let (dir, _vault_dir, vault) = setup();
    add_database(dir.path(), "libretro-database", &libretro(&dir.path().join("lists")));
    let catalog = &vault.catalog;
    let game = add_game(&vault, "snes", "Orbit Kite (USA).sfc");
    recognised(&vault, game, "Orbit Kite (USA)");
    let source = catalog.add_source("es-de", None, "/cards/old").unwrap();
    catalog.merge_fields(game, &details(Some(source), &[(Field::Genre, "Racing")])).unwrap();
    catalog.edit(&[game], Field::Developer, &Edit::Set("My Studio".into())).unwrap();
    catalog.edit(&[game], Field::Publisher, &Edit::Clear).unwrap();
    // An edit over an imported value.
    catalog.merge_fields(game, &details(Some(source), &[(Field::Series, "Kites")])).unwrap();
    catalog.edit(&[game], Field::Series, &Edit::Set("Mine".into())).unwrap();

    let filled = fill(catalog, &reference(dir.path()), &()).unwrap();
    assert_eq!(filled, Filled { games: 1, fields: 2, titles: 0 });
    let expected = some(&["Racing", "1991", "1-2", "My Studio", "", "Mine"]);
    assert_eq!(all_shown(&vault, game), expected);
    let cleared = catalog.field(game, Field::Publisher).unwrap();
    assert!(cleared.cleared && cleared.imported.is_none(), "{cleared:?}");
    assert_eq!(catalog.field(game, Field::Genre).unwrap().source, Some(source));
    let from: Vec<Field> = catalog.database_values(game).unwrap().into_keys().collect();
    assert_eq!(from, [Field::Players, Field::ReleaseDate]);

    // A second run finds nothing left to fill.
    assert_eq!(fill(catalog, &reference(dir.path()), &()).unwrap().fields, 0);
}

#[test]
fn undo_empties_exactly_the_fields_that_the_run_filled() {
    let (dir, _vault_dir, vault) = setup();
    add_database(dir.path(), "libretro-database", &libretro(&dir.path().join("lists")));
    let catalog = &vault.catalog;
    let game = add_game(&vault, "snes", "Orbit Kite (USA).sfc");
    let untouched = add_game(&vault, "snes", "Star Hopper (USA).sfc");
    let racer = add_game(&vault, "snes", "Moon Racer (Europe).sfc");
    recognised(&vault, game, "Orbit Kite (USA)");
    recognised(&vault, racer, "Moon Racer (Europe)");
    let source = catalog.add_source("es-de", None, "/cards/old").unwrap();
    catalog.merge_fields(game, &details(Some(source), &[(Field::Genre, "Racing")])).unwrap();
    catalog.edit(&[game], Field::Developer, &Edit::Set("My Studio".into())).unwrap();
    let before: Vec<_> = [game, untouched, racer]
        .iter()
        .flat_map(|&release| catalog.releases(&[release]).unwrap())
        .map(|release| release.fields)
        .collect();

    let filled = fill(catalog, &reference(dir.path()), &()).unwrap();
    assert_eq!(filled, Filled { games: 2, fields: 10, titles: 0 });
    // The list and search show the genre at once.
    let racing = || {
        let filter = Filter { text: "racing".into(), ..Filter::default() };
        catalog.list(&filter, Sort::Title, false, 0, 10).unwrap().total
    };
    assert_eq!(racing(), 2);
    let change = catalog.last_change().unwrap().unwrap();
    assert_eq!((change.action.as_str(), change.games), ("database_details", 2));
    catalog.undo(change.id).unwrap();
    let after: Vec<_> = [game, untouched, racer]
        .iter()
        .flat_map(|&release| catalog.releases(&[release]).unwrap())
        .map(|release| release.fields)
        .collect();
    assert_eq!(after, before);
    assert!(catalog.database_values(game).unwrap().is_empty());
    assert_eq!(racing(), 1);

    // Filled again, the values come back; an edit after the run can't be undone over.
    fill(catalog, &reference(dir.path()), &()).unwrap();
    catalog.edit(&[game], Field::Players, &Edit::Set("1-4".into())).unwrap();
    assert_eq!(catalog.last_change().unwrap().unwrap().action, "players");
    assert_eq!(shown(&vault, game, Field::ReleaseDate).as_deref(), Some("1991"));
}

const LISTXML: &str = r#"<?xml version="1.0"?>
<mame build="0.289 (invented)">
  <machine name="orbitk"><description>Orbit Kite (World)</description><year>1991</year>
    <manufacturer>Nobody</manufacturer><input players="4" coins="2"/>
    <rom name="a.bin" size="16" crc="0000000c"/></machine>
  <machine name="orbitkj" cloneof="orbitk"><description>Orbit Kite (Japan)</description>
    <year>199?</year><manufacturer>&lt;unknown&gt;</manufacturer><input players="2"/>
    <rom name="a.bin" size="16" crc="0000000d"/></machine>
</mame>"#;

const CATVER: &str = ";; CatVer 0.289 / invented ;;\n[Category]\norbitk=Shooter / Flying\n\
                      orbitkj=Shooter / Flying * Mature *\n[VerAdded]\norbitk=.37b16\n";

const NPLAYERS: &str = ";; NPlayers 0.278 / invented ;;\n[NPlayers]\norbitk=2P alt\norbitkj=???\n";

#[test]
fn an_arcade_game_gets_its_genre_and_players_by_set_name() {
    let (dir, _vault_dir, vault) = setup();
    add_file(dir.path(), "catver.ini", CATVER);
    add_file(dir.path(), "nplayers.ini", NPLAYERS);
    add_file(dir.path(), "mame0289.xml", LISTXML);
    let kite = add_game(&vault, "arcade", "orbitk.zip");
    let clone = add_game(&vault, "neogeo", "orbitkj.7z");
    // A console game with the name of a set is not that set.
    let console = add_game(&vault, "snes", "orbitk.sfc");

    let filled = fill(&vault.catalog, &reference(dir.path()), &()).unwrap();
    assert_eq!(filled, Filled { games: 2, fields: 8, titles: 2 });
    assert_eq!(
        all_shown(&vault, kite),
        some(&["Shooter / Flying", "1991", "1-2", "Nobody", "", ""])
    );
    assert_eq!(
        all_shown(&vault, clone),
        some(&["Shooter / Flying * Mature *", "", "1-2", "", "", ""])
    );
    assert_eq!(all_shown(&vault, console), some(&["", "", "", "", "", ""]));
    // nplayers.ini knows the players best. MAME's other number is kept beside it.
    let values = vault.catalog.database_values(kite).unwrap();
    let players = [("nplayers.ini", "1-2"), ("mame0289.xml", "1-4")];
    assert_eq!(values[&Field::Players], players.map(|(d, v)| (d.to_string(), v.to_string())));
    assert_eq!(values[&Field::Genre], [("catver.ini".to_string(), "Shooter / Flying".to_string())]);
}

#[test]
fn the_best_database_gives_the_value_and_one_that_agrees_is_kept_once() {
    let (dir, _vault_dir, vault) = setup();
    add_file(dir.path(), "mame0289.xml", LISTXML);
    add_file(dir.path(), "nplayers.ini", NPLAYERS);
    add_file(dir.path(), "genre.ini", "[Shooter / Flying]\norbitk\n");
    add_file(dir.path(), "catver.ini", CATVER);
    let kite = add_game(&vault, "arcade", "orbitk.zip");
    fill(&vault.catalog, &reference(dir.path()), &()).unwrap();
    let values = vault.catalog.database_values(kite).unwrap();
    // Whatever the order in which they came.
    let players = [("nplayers.ini", "1-2"), ("mame0289.xml", "1-4")];
    assert_eq!(values[&Field::Players], players.map(|(d, v)| (d.to_string(), v.to_string())));
    assert_eq!(values[&Field::Genre], [("catver.ini".to_string(), "Shooter / Flying".to_string())]);
    assert_eq!(shown(&vault, kite, Field::Players).as_deref(), Some("1-2"));

    // A library imported later replaces what a database filled, and the database is no longer
    // named for it.
    let catalog = &vault.catalog;
    let source = catalog.add_source("es-de", None, "/cards/old").unwrap();
    catalog.merge_fields(kite, &details(Some(source), &[(Field::Players, "1-3")])).unwrap();
    assert_eq!(shown(&vault, kite, Field::Players).as_deref(), Some("1-3"));
    assert!(!catalog.database_values(kite).unwrap().contains_key(&Field::Players));
}

/// An arcade game with these details from a library.
fn from_library(vault: &Vault, file: &str, values: &[(Field, &str)]) -> i64 {
    let game = add_game(vault, "arcade", file);
    let source = vault.catalog.add_source("es-de", None, "/cards/old").unwrap();
    vault.catalog.merge_fields(game, &details(Some(source), values)).unwrap();
    game
}

/// libretro's shape of a list, here for arcade games, with a genre that catver.ini shares.
const SHARED: &str = "clrmamepro (\n\tname \"Arcade\"\n)\n\ngame (\n\tname \"orbitk\"\n\
                      \tgenre \"Shoot'em Up\"\n\trom ( name a.bin crc 0000000C )\n)\n";

#[test]
fn better_values_are_found_and_nothing_changes_by_itself() {
    let (dir, _vault_dir, vault) = setup();
    add_file(dir.path(), "mame0289.xml", LISTXML);
    add_file(dir.path(), "catver.ini", CATVER);
    let catalog = &vault.catalog;
    let had = [
        (Field::ReleaseDate, "1992-03-01"),
        (Field::Players, "4"),
        (Field::Genre, "Puzzle"),
        (Field::Developer, "Somebody"),
        (Field::Title, "Orbit Kite"),
        (Field::Revision, "World"),
    ];
    let kite = from_library(&vault, "orbitk.zip", &had);
    let before = catalog.releases(&[kite]).unwrap();
    let year = Better {
        release: kite,
        field: Field::ReleaseDate,
        shown: "1992-03-01".into(),
        by: vec!["mame0289.xml".into()],
        values: vec![("mame0289.xml".into(), "1991".into())],
    };
    let found = better(catalog, &reference(dir.path()), &()).unwrap();
    assert_eq!(
        found,
        std::slice::from_ref(&year),
        "the library knows genre and maker better than one list"
    );

    // Two lists that agree on the genre, each in its own words.
    add_file(dir.path(), "arcade.dat", SHARED);
    let reference = reference(dir.path());
    let found = better(catalog, &reference, &()).unwrap();
    let genre = Better {
        field: Field::Genre,
        shown: "Puzzle".into(),
        by: vec!["catver.ini".into(), "arcade.dat".into()],
        values: vec![
            ("catver.ini".into(), "Shooter / Flying".into()),
            ("arcade.dat".into(), "Shoot'em Up".into()),
        ],
        ..year.clone()
    };
    assert_eq!(found, [genre, year]);

    // Filling in empty details leaves them alone.
    assert_eq!(fill(catalog, &reference, &()).unwrap(), Filled::default());
    assert_eq!(catalog.releases(&[kite]).unwrap(), before);
    assert_eq!(catalog.last_change().unwrap(), None);
}

#[test]
fn nothing_better_is_found_for_an_edited_or_cleared_detail_or_a_deleted_value() {
    let (dir, _vault_dir, vault) = setup();
    add_file(dir.path(), "mame0289.xml", LISTXML);
    add_file(dir.path(), "nplayers.ini", NPLAYERS);
    let catalog = &vault.catalog;
    let had = [(Field::ReleaseDate, "1992"), (Field::Players, "1")];
    let kite = from_library(&vault, "orbitk.zip", &had);
    let found = || {
        let found = better(catalog, &reference(dir.path()), &()).unwrap();
        found.into_iter().map(|found| (found.field, found.values)).collect::<Vec<_>>()
    };
    assert_eq!(found().len(), 2);
    catalog.edit(&[kite], Field::ReleaseDate, &Edit::Set("1990".into())).unwrap();
    catalog.remove_value(kite, Field::Players, "1-2").unwrap();
    // The next best one, and the deleted one stays last.
    let said = |by: &str, value: &str| (by.to_string(), value.to_string());
    let players = vec![said("mame0289.xml", "1-4"), said("nplayers.ini", "1-2")];
    assert_eq!(found(), [(Field::Players, players)]);
    catalog.edit(&[kite], Field::Players, &Edit::Clear).unwrap();
    assert_eq!(found(), []);
}

#[test]
fn the_answer_is_the_same_whatever_the_order_in_which_databases_were_added() {
    let files = [
        ("mame0289.xml", LISTXML),
        ("nplayers.ini", NPLAYERS),
        ("catver.ini", CATVER),
        ("arcade.dat", SHARED),
    ];
    let run = |order: [usize; 4]| {
        let (dir, _vault_dir, vault) = setup();
        for at in order {
            add_file(dir.path(), files[at].0, files[at].1);
        }
        let had = [(Field::ReleaseDate, "1992"), (Field::Players, "1"), (Field::Genre, "Puzzle")];
        from_library(&vault, "orbitk.zip", &had);
        let empty = add_game(&vault, "mame", "orbitk.zip");
        let reference = reference(dir.path());
        let better = better(&vault.catalog, &reference, &()).unwrap();
        fill(&vault.catalog, &reference, &()).unwrap();
        (better, all_shown(&vault, empty), vault.catalog.database_values(empty).unwrap())
    };
    let first = run([0, 1, 2, 3]);
    assert_eq!(first.0.len(), 3);
    for order in [[3, 2, 1, 0], [1, 3, 0, 2], [2, 0, 3, 1]] {
        assert_eq!(run(order), first);
    }
}

#[test]
fn better_values_are_offered_taken_as_one_change_and_brought_back_by_undo() {
    use crate::catalog::questions::{Proposal, QuestionState};
    let (dir, _vault_dir, vault) = setup();
    add_file(dir.path(), "mame0289.xml", LISTXML);
    add_file(dir.path(), "nplayers.ini", NPLAYERS);
    let catalog = &vault.catalog;
    // The list has another title and version too, which are never part of this.
    let had = [
        (Field::ReleaseDate, "1992-03-01"),
        (Field::Players, "1"),
        (Field::Title, "Kite Battle"),
        (Field::Revision, "Japan"),
    ];
    let kite = from_library(&vault, "orbitk.zip", &had);
    let other = from_library(&vault, "orbitkj.zip", &[(Field::Players, "1-4")]);
    let before = catalog.releases(&[kite, other]).unwrap();
    let reference = reference(dir.path());
    let offered = offer(catalog, &reference, &()).unwrap();
    assert_eq!(offered, Filled { games: 2, fields: 3, ..Filled::default() });
    assert_eq!(catalog.releases(&[kite, other]).unwrap(), before, "only offered");
    // Asked for again, the same three wait, and no more.
    assert_eq!(offer(catalog, &reference, &()).unwrap(), offered);
    let open = || catalog.questions(QuestionState::Open).unwrap();
    let groups: Vec<String> = open().into_iter().map(|question| question.group).collect();
    let players = "better-detail:players";
    assert_eq!(groups, [players, players, "better-detail:release_date"]);
    let year = open().remove(2);
    let proposal = Proposal::Better {
        field: Field::ReleaseDate,
        shown: "1992-03-01".into(),
        value: "1991".into(),
        by: vec!["mame0289.xml".into()],
    };
    assert_eq!((year.release, year.proposal), (Some(kite), proposal));

    let ids: Vec<i64> = open().iter().map(|question| question.id).collect();
    catalog.answer(&ids, QuestionState::Accepted).unwrap();
    assert_eq!(shown(&vault, kite, Field::ReleaseDate).as_deref(), Some("1991"));
    assert_eq!(shown(&vault, kite, Field::Players).as_deref(), Some("1-2"));
    assert_eq!(shown(&vault, other, Field::Players).as_deref(), Some("1-2"));
    assert!(open().is_empty());
    // The library says its year again, and the person's answer stays.
    let source = catalog.add_source("es-de", None, "/cards/old").unwrap();
    let change = catalog.last_change().unwrap().unwrap();
    assert_eq!((change.action.as_str(), change.games), ("answers", 2));
    catalog.undo(change.id).unwrap();
    assert_eq!(catalog.releases(&[kite, other]).unwrap(), before);
    assert_eq!(open().iter().map(|question| question.id).collect::<Vec<_>>(), ids);
    catalog.answer(&ids, QuestionState::Accepted).unwrap();
    let again = details(Some(source), &[(Field::ReleaseDate, "1992-04-01")]);
    catalog.merge_fields(kite, &again).unwrap();
    assert_eq!(shown(&vault, kite, Field::ReleaseDate).as_deref(), Some("1991"));
}

#[test]
fn a_refused_value_returns_only_when_a_database_says_something_new() {
    use crate::catalog::questions::QuestionState;
    let (dir, _vault_dir, vault) = setup();
    add_file(dir.path(), "mame0289.xml", LISTXML);
    let catalog = &vault.catalog;
    from_library(&vault, "orbitk.zip", &[(Field::Players, "1")]);
    let offered = || offer(catalog, &reference(dir.path()), &()).unwrap().fields;
    let refuse = |state| {
        let open = catalog.questions(QuestionState::Open).unwrap();
        catalog.answer(&[open[0].id], state).unwrap();
    };
    assert_eq!(offered(), 1);
    refuse(QuestionState::Rejected);
    assert_eq!(offered(), 0);
    // Another list says the same, and then one says something else.
    add_file(dir.path(), "mame0290.xml", LISTXML);
    assert_eq!(offered(), 0);
    add_file(dir.path(), "nplayers.ini", NPLAYERS);
    assert_eq!(offered(), 1);
    refuse(QuestionState::Ignored);
    assert_eq!(offered(), 0);
    assert_eq!(catalog.questions(QuestionState::Ignored).unwrap().len(), 1);
}

#[test]
fn an_offer_goes_with_an_edit_a_new_match_and_what_it_was_made_for() {
    use crate::catalog::questions::QuestionState;
    let (dir, _vault_dir, vault) = setup();
    add_file(dir.path(), "mame0289.xml", LISTXML);
    let catalog = &vault.catalog;
    let kite = from_library(&vault, "orbitk.zip", &[(Field::Players, "1")]);
    let reference = reference(dir.path());
    let open = || catalog.questions(QuestionState::Open).unwrap();
    offer(catalog, &reference, &()).unwrap();
    let asked = open()[0].id;
    catalog.edit(&[kite], Field::Players, &Edit::Set("1-3".into())).unwrap();
    assert!(open().is_empty(), "nothing is suggested against an edit");
    // Also when the window still showed it.
    catalog.answer(&[asked], QuestionState::Accepted).unwrap();
    assert_eq!(shown(&vault, kite, Field::Players).as_deref(), Some("1-3"));
    let change = catalog.last_change().unwrap().unwrap();
    catalog.undo(change.id).unwrap();
    catalog.edit(&[kite], Field::Players, &Edit::UseOriginal).unwrap();
    assert_eq!(open().len(), 1);

    let set = |entry: &str| Match {
        database: "arcade".into(),
        list: "MAME".into(),
        version: "1".into(),
        entry: entry.into(),
        algo: "crc32".into(),
        verified: true,
    };
    catalog.set_match(kite, &set("orbitk")).unwrap();
    assert_eq!(open().len(), 1);
    catalog.set_match(kite, &set("orbitkj")).unwrap();
    assert!(open().is_empty(), "it was about another set");
}

#[test]
fn a_value_that_a_database_filled_in_still_names_it_beside_a_better_one() {
    let (dir, _vault_dir, vault) = setup();
    add_file(dir.path(), "mame0289.xml", LISTXML);
    let catalog = &vault.catalog;
    let kite = add_game(&vault, "arcade", "orbitk.zip");
    fill(catalog, &reference(dir.path()), &()).unwrap();
    add_file(dir.path(), "nplayers.ini", NPLAYERS);
    assert_eq!(offer(catalog, &reference(dir.path()), &()).unwrap().fields, 1);
    let players = [("mame0289.xml", "1-4"), ("nplayers.ini", "1-2")];
    let values = catalog.database_values(kite).unwrap();
    assert_eq!(values[&Field::Players], players.map(|(d, v)| (d.to_string(), v.to_string())));
}

#[test]
fn values_are_read_in_the_app_s_form_and_unknown_ones_are_left_out() {
    let cases = [
        ("users", "4", Some((Field::Players, "1-4"))),
        ("users", "1", Some((Field::Players, "1"))),
        ("NPlayers", "4P sim", Some((Field::Players, "1-4"))),
        ("NPlayers", "???", None),
        ("NPlayers", "Non-arcade", None),
        ("players", "0", None),
        ("year", "199?", None),
        ("releaseyear", "1996", Some((Field::ReleaseDate, "1996"))),
        ("releaseyear", "1996-07-15", Some((Field::ReleaseDate, "1996-07-15"))),
        ("releaseyear", "19960715", None),
        ("manufacturer", "<unknown>", None),
        ("manufacturer", "bootleg (Somebody)", None),
        ("manufacturer", "hack", None),
        ("manufacturer", "Hackers", Some((Field::Developer, "Hackers"))),
        ("franchise", " Orbit ", Some((Field::Series, "Orbit"))),
        ("VerAdded", ".37b16", None),
        ("genre", "", None),
    ];
    for (key, value, expected) in cases {
        let expected = expected.map(|(field, value)| (field, value.to_string()));
        assert_eq!(value_of(key, value), expected, "{key} {value}");
    }
}

#[test]
fn a_stopped_run_fills_nothing() {
    struct Stopped;
    impl Progress for Stopped {
        fn cancelled(&self) -> bool {
            true
        }
    }
    let (dir, _vault_dir, vault) = setup();
    add_database(dir.path(), "libretro-database", &libretro(&dir.path().join("lists")));
    let game = add_game(&vault, "snes", "Orbit Kite (USA).sfc");
    recognised(&vault, game, "Orbit Kite (USA)");
    assert!(fill(&vault.catalog, &reference(dir.path()), &Stopped).is_err());
    assert_eq!(all_shown(&vault, game), some(&["", "", "", "", "", ""]));
    assert_eq!(vault.catalog.last_change().unwrap(), None);
}

#[test]
fn a_console_game_gets_the_known_words_of_its_entry_or_else_of_its_file_name_as_version() {
    let (_dir, _vault_dir, vault) = setup();
    let hack = add_game(&vault, "snes", "Orbit Kite (Hack).sfc");
    // The entry decides once it is known, and one serial can stand for several revisions.
    let plain = add_game(&vault, "snes", "Moon Racer (Hack).sfc");
    recognised(&vault, plain, "Moon Racer (Europe)");
    let proto = add_game(&vault, "snes", "racer.sfc");
    recognised(&vault, proto, "Moon Racer (Europe) (Rev 1) (Proto)");
    let disc = add_game(&vault, "psx", "Star Hopper (USA).cue");
    recognised(&vault, disc, "Star Hopper (USA) (Rev 1)");
    let mut by_serial = vault.catalog.matches(&[disc]).unwrap().remove(&disc).unwrap();
    (by_serial.algo, by_serial.verified) = ("serial".into(), false);
    vault.catalog.set_match(disc, &by_serial).unwrap();

    let filled = fill(&vault.catalog, &Reference::none(), &()).unwrap();
    assert_eq!(filled, Filled { games: 2, fields: 2, titles: 0 });
    let versions = [hack, plain, proto, disc].map(|game| shown(&vault, game, Field::Revision));
    assert_eq!(versions, [Some("Hack".into()), None, Some("Rev 1, Proto".into()), None]);
    let from = |game| vault.catalog.database_values(game).unwrap()[&Field::Revision][0].0.clone();
    assert_eq!([from(hack), from(proto)], ["the file name", "no-intro"]);
}
