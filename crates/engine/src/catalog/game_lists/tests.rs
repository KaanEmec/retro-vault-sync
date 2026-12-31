use super::*;
use crate::backup;
use crate::catalog::MIGRATIONS;
use crate::catalog::edits::Edit;
use crate::catalog::releases::{NewRelease, ReleaseKind};
use crate::import::{self, Choices, Lists, Request, Source};
use crate::reference::Reference;
use crate::testing::{details, game, vault};
use crate::vault::Vault;
use fixtures::{disc, tree};
use formats::detect::detect;
use formats::model::Field;
use rusqlite::Connection;
use std::path::Path;

fn games(catalog: &Catalog, titles: &[&str]) -> Vec<i64> {
    catalog
        .batch(|| titles.iter().map(|title| catalog.add_release(&game("snes", title))).collect())
        .unwrap()
}

fn names(catalog: &Catalog) -> Vec<(String, Option<u64>)> {
    catalog.game_lists().unwrap().into_iter().map(|list| (list.name, list.games)).collect()
}

fn refused<T: std::fmt::Debug>(result: Result<T>) -> bool {
    matches!(result, Err(Error::Refused(_)))
}

#[test]
fn a_list_by_hand_keeps_its_order() {
    let catalog = Catalog::in_memory().unwrap();
    let [comet, drift, orbit] = games(&catalog, &["Comet", "Drift", "Orbit"])[..] else { panic!() };
    let list = catalog.new_list("Weekend", None).unwrap();
    catalog.add_to_list(list, &[orbit, comet]).unwrap();
    catalog.add_to_list(list, &[drift]).unwrap();
    assert_eq!(catalog.list_games(list).unwrap(), [orbit, comet, drift]);

    catalog.set_list_games(list, &[drift, orbit, comet]).unwrap();
    assert_eq!(catalog.list_games(list).unwrap(), [drift, orbit, comet]);
    catalog.remove_from_list(list, &[orbit]).unwrap();
    catalog.add_to_list(list, &[orbit]).unwrap();
    assert_eq!(catalog.list_games(list).unwrap(), [drift, comet, orbit]);
}

#[test]
fn a_game_is_in_a_list_by_hand_once() {
    let catalog = Catalog::in_memory().unwrap();
    let [comet, drift] = games(&catalog, &["Comet", "Drift"])[..] else { panic!() };
    let list = catalog.new_list("Weekend", None).unwrap();
    catalog.add_to_list(list, &[comet, comet, drift]).unwrap();
    catalog.add_to_list(list, &[drift, comet]).unwrap();
    assert_eq!(catalog.list_games(list).unwrap(), [comet, drift], "each keeps its first place");
    catalog.set_list_games(list, &[drift, comet, drift]).unwrap();
    assert_eq!(catalog.list_games(list).unwrap(), [drift, comet]);
    catalog.add_to_list(list, &[9999]).unwrap();
    assert_eq!(
        names(&catalog),
        [("Weekend".to_string(), Some(2))],
        "a game that isn't there isn't added"
    );
}

#[test]
fn a_list_with_the_rule_favourite_racing_games_gains_a_game_as_soon_as_it_is_marked() {
    let catalog = Catalog::in_memory().unwrap();
    let genre = |title: &str, genre: &str| {
        let mut new = game("snes", title);
        new.details = details(None, &[(Field::Title, title), (Field::Genre, genre)]);
        catalog.add_release(&new).unwrap()
    };
    let (alpine, turbo, puzzle) =
        (genre("Alpine Run", "Racing"), genre("Turbo", "Racing"), genre("Blocks", "Puzzle"));
    let favourite = |id| catalog.edit(&[id], Field::Favorite, &Edit::Set("true".into())).unwrap();
    favourite(puzzle);
    let rule = Filter { text: "racing".into(), favorite: true, ..Filter::default() };
    let list = catalog.new_list("Favourite racing", Some(&rule)).unwrap();
    assert_eq!(catalog.list_games(list).unwrap(), Vec::<i64>::new());

    favourite(turbo);
    assert_eq!(catalog.list_games(list).unwrap(), [turbo]);
    favourite(alpine);
    assert_eq!(catalog.list_games(list).unwrap(), [alpine, turbo], "in title order");
    let lists = catalog.game_lists().unwrap();
    assert_eq!((lists[0].rule.as_ref(), lists[0].games), (Some(&rule), None));

    assert!(refused(catalog.add_to_list(list, &[puzzle])), "a rule finds its games itself");
    let ticked = Filter { among: Some(vec![puzzle]), ..Filter::default() };
    assert!(matches!(catalog.change_rule(list, &ticked), Err(Error::Invalid(_))));
    let all_racing = Filter { text: "racing".into(), ..Filter::default() };
    catalog.change_rule(list, &all_racing).unwrap();
    assert_eq!(catalog.list_games(list).unwrap(), [alpine, turbo]);
}

#[test]
fn a_list_by_rule_follows_its_tag_when_the_tag_is_renamed() {
    let catalog = Catalog::in_memory().unwrap();
    let ids = games(&catalog, &["Comet", "Drift"]);
    catalog.tag(&ids[..1], "party", true).unwrap();
    let rule = Filter { tag: Some("Party".into()), ..Filter::default() };
    let list = catalog.new_list("Party games", Some(&rule)).unwrap();
    assert_eq!(catalog.list_games(list).unwrap(), ids[..1]);
    catalog.rename_tag("party", "Friends").unwrap();
    assert_eq!(catalog.list_games(list).unwrap(), ids[..1]);
    assert_eq!(
        catalog.game_lists().unwrap()[0].rule.as_ref().unwrap().tag.as_deref(),
        Some("Friends")
    );
}

#[test]
fn a_list_stays_when_its_game_is_removed_from_the_vault() {
    let (_dir, vault) = vault();
    let catalog = &vault.catalog;
    let [comet, drift] = games(catalog, &["Comet", "Drift"])[..] else { panic!() };
    let list = catalog.new_list("Weekend", None).unwrap();
    catalog.add_to_list(list, &[comet, drift]).unwrap();
    crate::manage::remove(&vault, &[comet]).unwrap();
    assert_eq!(catalog.list_games(list).unwrap(), [drift]);
    crate::manage::remove(&vault, &[drift]).unwrap();
    assert_eq!(names(catalog), [("Weekend".to_string(), Some(0))]);
}

#[test]
fn deleting_a_list_deletes_no_game_and_no_tag() {
    let catalog = Catalog::in_memory().unwrap();
    let ids = games(&catalog, &["Comet", "Drift", "Orbit"]);
    catalog.tag(&ids[1..], "Party", true).unwrap();
    let by_hand = catalog.new_list("Weekend", None).unwrap();
    catalog.add_to_list(by_hand, &ids).unwrap();
    let rule = Filter { tag: Some("Party".into()), ..Filter::default() };
    let by_rule = catalog.new_list("Party games", Some(&rule)).unwrap();

    catalog.delete_list(by_hand).unwrap();
    catalog.delete_list(by_rule).unwrap();
    assert_eq!(names(&catalog), []);
    assert_eq!(catalog.all_releases().unwrap(), ids);
    let tags: Vec<_> = catalog.tags().unwrap().into_iter().map(|t| (t.name, t.games)).collect();
    assert_eq!(tags, [("Party".to_string(), 2)]);
    assert!(refused(catalog.delete_list(by_hand)));
    assert!(refused(catalog.list_games(by_hand)));
}

#[test]
fn a_name_that_another_list_has_is_refused() {
    let catalog = Catalog::in_memory().unwrap();
    let weekend = catalog.new_list(" Weekend ", None).unwrap();
    for taken in ["Weekend", "WEEKEND", "weekend\t"] {
        assert!(refused(catalog.new_list(taken, None)), "{taken}");
    }
    // `é` as one letter and as `e` with an accent are one name on a Mac's drive.
    let cafe = catalog.new_list("Caf\u{e9}", None).unwrap();
    assert!(refused(catalog.new_list("CAFE\u{301}", None)));
    assert!(refused(catalog.rename_list(cafe, "weekend")));
    catalog.rename_list(weekend, "WEEKEND").unwrap();
    assert!(matches!(catalog.new_list("  ", None), Err(Error::Invalid(_))));
    assert_eq!(
        names(&catalog),
        [("Caf\u{e9}".to_string(), Some(0)), ("WEEKEND".to_string(), Some(0))],
        "names are kept as written, with spaces around them taken off"
    );
    catalog.delete_list(weekend).unwrap();
    catalog.new_list("Weekend", None).unwrap();
    let long = "x".repeat(LONGEST_NAME + 1);
    assert!(matches!(catalog.new_list(&long, None), Err(Error::Invalid(_))));
    assert!(matches!(catalog.rename_list(cafe, &long), Err(Error::Invalid(_))));
    catalog.new_list(&long[1..], None).unwrap();
}

#[test]
fn a_game_moves_to_its_new_place_and_only_those_between_move() {
    let catalog = Catalog::in_memory().unwrap();
    let ids = games(&catalog, &["A", "B", "C", "D", "E"]);
    let list = catalog.new_list("Weekend", None).unwrap();
    catalog.add_to_list(list, &ids).unwrap();
    // A gap, as a removal leaves one.
    catalog.remove_from_list(list, &[ids[1]]).unwrap();
    let [a, _, c, d, e] = ids[..] else { panic!() };
    catalog.move_in_list(list, a, 2).unwrap();
    assert_eq!(catalog.list_games(list).unwrap(), [c, d, a, e]);
    catalog.move_in_list(list, e, 0).unwrap();
    assert_eq!(catalog.list_games(list).unwrap(), [e, c, d, a]);
    catalog.move_in_list(list, d, 2).unwrap();
    assert_eq!(catalog.list_games(list).unwrap(), [e, c, d, a]);
    assert!(matches!(catalog.move_in_list(list, a, 4), Err(Error::Invalid(_))));
    assert!(refused(catalog.move_in_list(list, ids[1], 0)));
    // A place beyond what SQLite counts must not wrap round to the top.
    for to in [i64::MAX as u64 + 1, u64::MAX] {
        assert!(matches!(catalog.move_in_list(list, a, to), Err(Error::Invalid(_))));
    }
    assert_eq!(catalog.list_games(list).unwrap(), [e, c, d, a]);
}

#[test]
fn a_game_moves_in_a_list_of_10000_well_under_a_second() {
    let catalog = Catalog::in_memory().unwrap();
    let titles: Vec<String> = (0..10_000).map(|n| format!("Game {n}")).collect();
    let ids = games(&catalog, &titles.iter().map(String::as_str).collect::<Vec<_>>());
    let list = catalog.new_list("Many", None).unwrap();
    catalog.add_to_list(list, &ids).unwrap();
    let started = std::time::Instant::now();
    catalog.move_in_list(list, ids[0], 9_999).unwrap();
    let took = started.elapsed();
    assert!(took.as_millis() < 250, "{took:?}");
    let order = catalog.list_games(list).unwrap();
    assert_eq!((order[0], order[9_999]), (ids[1], ids[0]));
}

/// The fixture of the ES-DE card: the games lie outside the home folder.
fn es_de_card(dir: &Path) -> Source {
    let home = dir.join("home");
    let roms = dir.join("data/ROMs");
    let settings = format!(
        "<?xml version=\"1.0\"?>\n<string name=\"ROMDirectory\" value=\"{}\" />\n\
         <string name=\"MediaDirectory\" value=\"\" />\n",
        roms.display()
    );
    let list = "<?xml version=\"1.0\"?>
<alternativeEmulator><label>SwanStation</label></alternativeEmulator>
<gameList>
  <game><path>./Sea/Voyage.chd</path><name>Voyage</name><rating>0.8</rating><playtime>3600</playtime><favorite>true</favorite></game>
  <game><path>./Orbit.m3u</path><name>Orbit</name><shelf>B2</shelf></game>
  <game><path>Lost.chd</path><name>Lost</name></game>
</gameList>";
    tree(
        &home,
        &[
            ("ES-DE/settings/es_settings.xml", settings.as_bytes()),
            ("ES-DE/gamelists/psx/gamelist.xml", list.as_bytes()),
            ("ES-DE/collections/custom-Harbour.cfg", b"%ROMPATH%/psx/Sea/Voyage.chd\n"),
        ],
    );
    tree(
        &roms,
        &[
            ("psx/Sea/Voyage.chd", &disc::chd(1, b"CHT2", None)),
            ("psx/Orbit.m3u/Orbit.m3u", b"Orbit (Disc 1).chd\nOrbit (Disc 2).chd\n"),
            ("psx/Orbit.m3u/Orbit (Disc 1).chd", &disc::chd(2, b"CHT2", None)),
            ("psx/Orbit.m3u/Orbit (Disc 2).chd", &disc::chd(3, b"CHT2", None)),
        ],
    );
    let request = Request { found: detect(&home).remove(0), chosen: home, media: None };
    let lists = Lists { reference: &Reference::none(), arcade: &[] };
    Source::read(request, lists, &()).unwrap()
}

fn import_all(vault: &Vault, source: &Source) {
    let choices = Choices::default();
    let operation = import::begin(vault, source, &choices).unwrap();
    import::run(vault, source, &choices, &Reference::none(), operation, &()).unwrap();
}

#[test]
fn the_collection_of_the_es_de_fixture_is_offered_and_becomes_a_list_with_its_game() {
    let dir = tempfile::tempdir().unwrap();
    let source = es_de_card(dir.path());
    let (_vault_dir, vault) = vault();
    import_all(&vault, &source);
    let catalog = &vault.catalog;
    let releases = catalog.releases(&catalog.all_releases().unwrap()).unwrap();
    let voyage = releases.iter().find(|release| release.title() == "Voyage").unwrap().id;

    let offers = catalog.list_offers().unwrap();
    assert_eq!(offers.len(), 1);
    let offer = &offers[0];
    assert_eq!((offer.product.as_str(), offer.name.as_str()), ("es-de", "Harbour"));
    assert_eq!((offer.games.as_slice(), offer.unresolved.len()), (&[voyage][..], 0));

    let list = catalog.accept_offer(offer.source, "Harbour", "Harbour").unwrap();
    assert_eq!(catalog.list_games(list).unwrap(), [voyage]);
    assert_eq!(names(catalog), [("Harbour".to_string(), Some(1))]);
    assert_eq!(catalog.list_offers().unwrap(), [], "a yes is an answer");
    assert!(refused(catalog.accept_offer(offer.source, "Harbour", "Harbour 2")));
}

#[test]
fn an_offer_shows_the_entries_that_lead_to_no_game_and_a_no_is_kept() {
    let catalog = Catalog::in_memory().unwrap();
    let [comet, drift] = games(&catalog, &["Comet", "Drift"])[..] else { panic!() };
    let source = catalog.add_source("es-de", None, "/cards/old").unwrap();
    // A BIOS set that the vault keeps for other games, and that no list can hold.
    let needed = NewRelease { kind: ReleaseKind::Needed, ..game("arcade", "neogeo") };
    let bios = catalog.add_release(&needed).unwrap();
    let records =
        [("snes/Comet.sfc", comet), ("snes/Drift.sfc", drift), ("arcade/neogeo.zip", bios)];
    for (key, release) in records.map(|(key, release)| (key, Some(release))) {
        let entry = formats::model::SourceEntry { key: key.into(), ..Default::default() };
        catalog.keep_record(source, release, &entry).unwrap();
    }
    let collection = |entries: &[&str]| SourceCollection {
        name: "Trip".into(),
        entries: entries.iter().map(|entry| entry.to_string()).collect(),
        missing: vec!["%ROMPATH%/snes/Lost.sfc".into()],
    };
    let trip = collection(&[
        "snes/Drift.sfc",
        "snes/Comet.sfc",
        "arcade/neogeo.zip",
        "snes/Comet.sfc",
        "snes/Left out.sfc",
    ]);
    catalog.keep_collection(source, &trip).unwrap();
    catalog.execute("DELETE FROM releases WHERE id = ?1", [drift]).unwrap();

    let offer = &catalog.list_offers().unwrap()[0];
    assert_eq!(offer.games, [comet]);
    assert_eq!(
        offer.unresolved,
        ["snes/Drift.sfc", "arcade/neogeo.zip", "snes/Left out.sfc", "%ROMPATH%/snes/Lost.sfc"]
    );

    // A list with that name is there already, so the person chooses another one.
    catalog.new_list("trip", None).unwrap();
    assert!(refused(catalog.accept_offer(source, "Trip", "Trip")));
    assert_eq!(catalog.list_offers().unwrap().len(), 1);

    catalog.decline_offer(source, "Trip").unwrap();
    assert_eq!(catalog.list_offers().unwrap(), []);
    catalog.keep_collection(source, &trip).unwrap();
    assert_eq!(catalog.list_offers().unwrap(), [], "the same collection at the next import");
    catalog.keep_collection(source, &collection(&["snes/Comet.sfc"])).unwrap();
    assert_eq!(catalog.list_offers().unwrap().len(), 1, "it has other games now");
    let list = catalog.accept_offer(source, "Trip", "Trip from the card").unwrap();
    assert_eq!(catalog.list_games(list).unwrap(), [comet]);
}

#[test]
fn game_lists_come_back_with_a_restored_backup_and_move_with_the_vault() {
    let (dir, vault) = vault();
    let ids = games(&vault.catalog, &["Comet", "Drift"]);
    let weekend = vault.catalog.new_list("Weekend", None).unwrap();
    vault.catalog.add_to_list(weekend, &[ids[1], ids[0]]).unwrap();
    let rule = Filter { favorite: true, ..Filter::default() };
    vault.catalog.new_list("Favourites", Some(&rule)).unwrap();
    let backup = backup::take(&vault).unwrap();

    vault.catalog.delete_list(weekend).unwrap();
    vault.catalog.new_list("Later", None).unwrap();
    let later = backup::contents(&backup, Some(&vault)).unwrap().later.unwrap();
    assert_eq!(later.changes, 2, "a restore would take back two lists");
    let root = vault.root().to_path_buf();
    drop(vault);

    let vault = backup::restore(&root, &backup).unwrap();
    assert_eq!(
        names(&vault.catalog),
        [("Favourites".to_string(), None), ("Weekend".to_string(), Some(2))]
    );
    assert_eq!(vault.catalog.list_games(weekend).unwrap(), [ids[1], ids[0]]);
    vault.catalog.rebuild_search().unwrap();
    assert_eq!(vault.catalog.list_games(weekend).unwrap(), [ids[1], ids[0]]);
    drop(vault);

    let moved = dir.path().join("elsewhere");
    std::fs::rename(&root, &moved).unwrap();
    let vault = Vault::open(&moved).unwrap();
    assert_eq!(vault.catalog.list_games(weekend).unwrap(), [ids[1], ids[0]]);
}

#[test]
fn a_backup_from_before_game_lists_counts_every_list_as_later() {
    let (_dir, vault) = vault();
    let backup = backup::take(&vault).unwrap();
    let old = Connection::open(&backup.path).unwrap();
    old.execute_batch("DROP TABLE list_games; DROP TABLE game_lists;").unwrap();
    drop(old);
    vault.catalog.new_list("Weekend", None).unwrap();
    let later = backup::contents(&backup, Some(&vault)).unwrap().later.unwrap();
    assert_eq!(later.changes, 1);
}

#[test]
fn a_vault_from_before_game_lists_offers_its_collections_after_migrating() {
    let catalog = Catalog::prepare(Connection::open_in_memory().unwrap()).unwrap();
    let lists =
        MIGRATIONS.iter().position(|step| step.contains("CREATE TABLE game_lists")).unwrap();
    catalog.migrate_with(&MIGRATIONS[..lists]).unwrap();
    let comet = catalog.add_release(&game("snes", "Comet")).unwrap();
    let source = catalog.add_source("batocera", None, "/cards/old").unwrap();
    let entry = formats::model::SourceEntry { key: "snes/Comet.sfc".into(), ..Default::default() };
    catalog.keep_record(source, Some(comet), &entry).unwrap();
    let trip = SourceCollection { name: "Trip".into(), entries: vec![entry.key], missing: vec![] };
    catalog
        .execute(
            "INSERT INTO source_collections (source_id, name, record) VALUES (?1, ?2, ?3)",
            (source, &trip.name, to_json(&trip).unwrap()),
        )
        .unwrap();
    catalog.migrate().unwrap();
    assert_eq!(catalog.version().unwrap(), MIGRATIONS.len() as i64);

    assert_eq!(catalog.game_lists().unwrap(), []);
    let list = catalog.accept_offer(source, "Trip", "Trip").unwrap();
    assert_eq!(catalog.list_games(list).unwrap(), [comet]);
    assert_eq!(catalog.collections(source).unwrap(), [trip], "the source's record stays");
}

#[test]
fn undoing_an_import_names_the_games_in_lists_and_offers_its_collections_again() {
    let dir = tempfile::tempdir().unwrap();
    let source = es_de_card(dir.path());
    let (_vault_dir, vault) = vault();
    import_all(&vault, &source);
    let catalog = &vault.catalog;
    let title = |title: &str| {
        let releases = catalog.releases(&catalog.all_releases().unwrap()).unwrap();
        releases.iter().find(|release| release.title() == title).unwrap().id
    };
    let (voyage, orbit) = (title("Voyage"), title("Orbit"));
    let offer = catalog.list_offers().unwrap().remove(0);
    let harbour = catalog.accept_offer(offer.source, "Harbour", "Harbour").unwrap();
    let weekend = catalog.new_list("Weekend", None).unwrap();
    catalog.add_to_list(weekend, &[orbit]).unwrap();

    let preview = import::undo_preview(&vault).unwrap().unwrap();
    let mut named = preview.edited_games.clone();
    named.sort();
    let mut wanted = vec![voyage, orbit];
    wanted.sort();
    assert_eq!(named, wanted, "Undo says which games leave a list");
    import::undo(&vault, &preview).unwrap();
    assert_eq!(
        names(catalog),
        [("Harbour".to_string(), Some(0)), ("Weekend".to_string(), Some(0))]
    );

    let again = catalog.list_offers().unwrap();
    assert_eq!(again.len(), 1, "the collection is offered again");
    import_all(&vault, &source);
    let offer = catalog.list_offers().unwrap().remove(0);
    assert_eq!(offer.games, [title("Voyage")]);
    assert!(refused(catalog.accept_offer(offer.source, "Harbour", "Harbour")));
    catalog.accept_offer(offer.source, "Harbour", "Harbour again").unwrap();
    assert_eq!(catalog.list_games(harbour).unwrap(), Vec::<i64>::new());
}

#[test]
fn a_stored_rule_reads_as_the_filter_it_was_written_as() {
    let stored = r#"{"text":"racing","system":"snes","region":"Europe","status":"missing","favorite":true,"tag":"Party","missing_media":"cover","edited":true}"#;
    let rule = Filter {
        text: "racing".into(),
        system: Some("snes".into()),
        region: Some("Europe".into()),
        status: Some(crate::catalog::files::Status::Missing),
        favorite: true,
        tag: Some("Party".into()),
        missing_media: Some(formats::model::MediaType::Cover),
        edited: true,
        among: None,
    };
    assert_eq!(to_json(&rule).unwrap(), stored);
    assert_eq!(from_json::<Filter>(stored).unwrap(), rule);
    assert_eq!(from_json::<Filter>("{}").unwrap(), Filter::default(), "a field added later");

    // A field that the app no longer knows would match more games, so the rule doesn't read.
    let catalog = Catalog::in_memory().unwrap();
    games(&catalog, &["Comet"]);
    let list = catalog.new_list("Favourites", Some(&rule)).unwrap();
    catalog.execute("UPDATE game_lists SET rule = '{\"favourite\":true}'", []).unwrap();
    assert!(matches!(catalog.list_games(list), Err(Error::Invalid(_))));
}

#[test]
fn a_list_whose_rule_cant_be_read_stays_in_the_overview_beside_the_others() {
    let catalog = Catalog::in_memory().unwrap();
    let ids = games(&catalog, &["Comet", "Drift"]);
    let weekend = catalog.new_list("Weekend", None).unwrap();
    catalog.add_to_list(weekend, &ids).unwrap();
    let rule = Filter { favorite: true, ..Filter::default() };
    catalog.new_list("Favourites", Some(&rule)).unwrap();
    let newer = catalog.new_list("From a newer app", Some(&rule)).unwrap();
    catalog
        .execute("UPDATE game_lists SET rule = '{\"played\":true}' WHERE id = ?1", [newer])
        .unwrap();

    let lists = catalog.game_lists().unwrap();
    let shown: Vec<_> = lists.iter().map(|l| (l.name.as_str(), l.games, l.broken)).collect();
    assert_eq!(
        shown,
        [
            ("Favourites", None, false),
            ("From a newer app", None, true),
            ("Weekend", Some(2), false)
        ]
    );
    assert_eq!(lists[1].rule, None);
    assert!(matches!(catalog.list_games(newer), Err(Error::Invalid(_))));
    assert!(matches!(catalog.add_to_list(newer, &ids), Err(Error::Invalid(_))));

    // The person can still give it a new rule, or delete it.
    catalog.change_rule(newer, &rule).unwrap();
    assert_eq!(catalog.list_games(newer).unwrap(), Vec::<i64>::new());
    catalog.delete_list(newer).unwrap();
    assert_eq!(catalog.game_lists().unwrap().len(), 2);
}

#[test]
fn a_rule_naming_a_deleted_tag_or_an_unknown_system_finds_no_game() {
    let catalog = Catalog::in_memory().unwrap();
    let ids = games(&catalog, &["Comet", "Drift"]);
    catalog.tag(&ids, "Party", true).unwrap();
    let tag = Filter { tag: Some("Party".into()), ..Filter::default() };
    let party = catalog.new_list("Party games", Some(&tag)).unwrap();
    catalog.delete_tag("Party").unwrap();
    assert_eq!(catalog.list_games(party).unwrap(), Vec::<i64>::new());
    let system = Filter { system: Some("no-such-console".into()), ..Filter::default() };
    let nothing = catalog.new_list("Nothing", Some(&system)).unwrap();
    assert_eq!(catalog.list_games(nothing).unwrap(), Vec::<i64>::new());
    assert_eq!(catalog.list(&system, Sort::Title, false, 0, 100).unwrap().total, 0);
}

#[test]
fn a_game_removed_after_a_backup_is_not_also_a_change_of_its_game_lists() {
    let (_dir, vault) = vault();
    let ids = games(&vault.catalog, &["Comet", "Drift"]);
    let weekend = vault.catalog.new_list("Weekend", None).unwrap();
    vault.catalog.add_to_list(weekend, &ids).unwrap();
    let backup = backup::take(&vault).unwrap();
    crate::manage::remove(&vault, &ids[1..]).unwrap();
    let later = backup::contents(&backup, Some(&vault)).unwrap().later.unwrap();
    assert_eq!(later.changes, 0);
    vault.catalog.set_list_games(weekend, &[]).unwrap();
    let later = backup::contents(&backup, Some(&vault)).unwrap().later.unwrap();
    assert_eq!(later.changes, 1);
}
