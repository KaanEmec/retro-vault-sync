use std::collections::BTreeMap;
use std::path::Path;

use super::*;
use crate::catalog::edits::Edit;
use crate::catalog::files::FileKind;
use crate::catalog::matches::Match;
use crate::catalog::releases::{NewRelease, Role};
use crate::catalog::search::{Filter, Sort};
use crate::reference::database_files::{add, read, read_files};
use crate::testing::{details, game, listed_file, part, vault};
use crate::vault::Vault;
use fixtures::write;
use tempfile::{TempDir, tempdir};

/// libretro's lists for one console, one per kind of detail, as libretro-database has them.
fn libretro(folder: &Path) -> Vec<std::path::PathBuf> {
    let console = "Nintendo - Super Nintendo Entertainment System";
    let lists = [
        ("genre", "genre \"Shoot'em Up\""),
        ("releaseyear", "releaseyear \"1991\""),
        ("maxusers", "users 2"),
        ("developer", "developer \"Nobody\""),
        ("publisher", "publisher \"Somebody\""),
        ("franchise", "franchise \"Orbit\""),
    ];
    let mut paths = Vec::new();
    for (kind, detail) in lists {
        let text = format!(
            "clrmamepro (\n\tname \"{console}\"\n)\n\ngame (\n\tcomment \"Orbit Kite (USA)\"\n\
             \t{detail}\n\trom ( crc 0000000A )\n)\n\ngame (\n\tcomment \"Moon Racer (Europe)\"\n\
             \t{detail}\n\trom ( crc 0000000B )\n)\n"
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
    add(prepared, &databases, &BTreeMap::new()).unwrap();
}

/// Adds one file from the computer, which is a database of its own named by the file.
fn add_file(dir: &Path, name: &str, content: &str) {
    write(&dir.join("desk"), name, content.as_bytes());
    let databases = dir.join("databases");
    let prepared = read(&dir.join("desk").join(name), &databases, &()).unwrap();
    add(prepared, &databases, &BTreeMap::new()).unwrap();
}

fn reference(dir: &Path) -> Reference {
    let (reference, broken) =
        Reference::open_all(&dir.join("games.sqlite"), &dir.join("databases"));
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
fn a_console_game_gets_every_detail_from_libretro_by_its_entry_or_its_file_name() {
    let (dir, _vault_dir, vault) = setup();
    add_database(dir.path(), "libretro-database", &libretro(&dir.path().join("lists")));
    // Recognised as a No-Intro entry, whatever its file is called.
    let kite = add_game(&vault, "snes", "kite.sfc");
    let entry = Match {
        database: "no-intro".into(),
        list: "Nintendo - Super Nintendo Entertainment System".into(),
        version: "1".into(),
        entry: "Orbit Kite (USA)".into(),
        algo: "sha1".into(),
        verified: true,
    };
    vault.catalog.set_match(kite, &entry).unwrap();
    let racer = add_game(&vault, "snes", "Moon Racer (Europe).sfc");
    // Another console's game of that name is not it.
    let other = add_game(&vault, "megadrive", "Moon Racer (Europe).md");

    let filled = fill(&vault.catalog, &reference(dir.path()), &()).unwrap();
    assert_eq!(filled, Filled { games: 2, fields: 12 });
    let all = some(&["Shoot'em Up", "1991", "1-2", "Nobody", "Somebody", "Orbit"]);
    assert_eq!(all_shown(&vault, kite), all);
    assert_eq!(all_shown(&vault, racer), all);
    assert_eq!(all_shown(&vault, other), some(&["", "", "", "", "", ""]));
    let values = vault.catalog.database_values(kite).unwrap();
    assert_eq!(values[&Field::Genre], [("libretro-database".into(), "Shoot'em Up".into())]);
    assert_eq!(values.len(), 6);
}

#[test]
fn an_imported_value_an_edit_and_a_cleared_field_stay_as_they_are() {
    let (dir, _vault_dir, vault) = setup();
    add_database(dir.path(), "libretro-database", &libretro(&dir.path().join("lists")));
    let catalog = &vault.catalog;
    let game = add_game(&vault, "snes", "Orbit Kite (USA).sfc");
    let source = catalog.add_source("es-de", None, "/cards/old").unwrap();
    catalog.merge_fields(game, &details(Some(source), &[(Field::Genre, "Racing")])).unwrap();
    catalog.edit(&[game], Field::Developer, &Edit::Set("My Studio".into())).unwrap();
    catalog.edit(&[game], Field::Publisher, &Edit::Clear).unwrap();
    // An edit over an imported value.
    catalog.merge_fields(game, &details(Some(source), &[(Field::Series, "Kites")])).unwrap();
    catalog.edit(&[game], Field::Series, &Edit::Set("Mine".into())).unwrap();

    let filled = fill(catalog, &reference(dir.path()), &()).unwrap();
    assert_eq!(filled, Filled { games: 1, fields: 2 });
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
    let source = catalog.add_source("es-de", None, "/cards/old").unwrap();
    catalog.merge_fields(game, &details(Some(source), &[(Field::Genre, "Racing")])).unwrap();
    catalog.edit(&[game], Field::Developer, &Edit::Set("My Studio".into())).unwrap();
    let before: Vec<_> = [game, untouched, racer]
        .iter()
        .flat_map(|&release| catalog.releases(&[release]).unwrap())
        .map(|release| release.fields)
        .collect();

    let filled = fill(catalog, &reference(dir.path()), &()).unwrap();
    assert_eq!(filled, Filled { games: 2, fields: 10 });
    // The list and search show the genre at once.
    let shooters = || {
        let filter = Filter { text: "shoot".into(), ..Filter::default() };
        catalog.list(&filter, Sort::Title, false, 0, 10).unwrap().total
    };
    assert_eq!(shooters(), 1);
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
    assert_eq!(shooters(), 0);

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
    // The order in which they were added is the order in which they count.
    add_file(dir.path(), "catver.ini", CATVER);
    add_file(dir.path(), "nplayers.ini", NPLAYERS);
    add_file(dir.path(), "mame0289.xml", LISTXML);
    let kite = add_game(&vault, "arcade", "orbitk.zip");
    let clone = add_game(&vault, "neogeo", "orbitkj.7z");
    // A console game with the name of a set is not that set.
    let console = add_game(&vault, "snes", "orbitk.sfc");

    let filled = fill(&vault.catalog, &reference(dir.path()), &()).unwrap();
    assert_eq!(filled, Filled { games: 2, fields: 6 });
    assert_eq!(
        all_shown(&vault, kite),
        some(&["Shooter / Flying", "1991", "1-2", "Nobody", "", ""])
    );
    assert_eq!(
        all_shown(&vault, clone),
        some(&["Shooter / Flying * Mature *", "", "1-2", "", "", ""])
    );
    assert_eq!(all_shown(&vault, console), some(&["", "", "", "", "", ""]));
    // nplayers.ini came first and gives the players. MAME's other number is kept beside it.
    let values = vault.catalog.database_values(kite).unwrap();
    let players = [("nplayers.ini", "1-2"), ("mame0289.xml", "1-4")];
    assert_eq!(values[&Field::Players], players.map(|(d, v)| (d.to_string(), v.to_string())));
    assert_eq!(values[&Field::Genre], [("catver.ini".to_string(), "Shooter / Flying".to_string())]);
}

#[test]
fn the_first_database_gives_the_value_and_one_that_agrees_is_kept_once() {
    let (dir, _vault_dir, vault) = setup();
    add_file(dir.path(), "mame0289.xml", LISTXML);
    add_file(dir.path(), "nplayers.ini", NPLAYERS);
    add_file(dir.path(), "genre.ini", "[Shooter / Flying]\norbitk\n");
    add_file(dir.path(), "catver.ini", CATVER);
    let kite = add_game(&vault, "arcade", "orbitk.zip");
    fill(&vault.catalog, &reference(dir.path()), &()).unwrap();
    let values = vault.catalog.database_values(kite).unwrap();
    let players = [("mame0289.xml", "1-4"), ("nplayers.ini", "1-2")];
    assert_eq!(values[&Field::Players], players.map(|(d, v)| (d.to_string(), v.to_string())));
    assert_eq!(values[&Field::Genre], [("genre.ini".to_string(), "Shooter / Flying".to_string())]);
    assert_eq!(shown(&vault, kite, Field::Players).as_deref(), Some("1-4"));

    // A library imported later replaces what a database filled, and the database is no longer
    // named for it.
    let catalog = &vault.catalog;
    let source = catalog.add_source("es-de", None, "/cards/old").unwrap();
    catalog.merge_fields(kite, &details(Some(source), &[(Field::Players, "1-3")])).unwrap();
    assert_eq!(shown(&vault, kite, Field::Players).as_deref(), Some("1-3"));
    assert!(!catalog.database_values(kite).unwrap().contains_key(&Field::Players));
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
        ("manufacturer", "<unknown>", None),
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
    assert!(fill(&vault.catalog, &reference(dir.path()), &Stopped).is_err());
    assert_eq!(all_shown(&vault, game), some(&["", "", "", "", "", ""]));
    assert_eq!(vault.catalog.last_change().unwrap(), None);
}
