//! How sure a match by name is: checksums first, then the game database, never across systems.

use super::*;
use crate::catalog::questions::{Proposal, QuestionState};
use crate::catalog::releases::{NewRelease, ReleaseKind};
use crate::import::match_certainty::{
    Fact, Likeness, Matcher, Side, Verdict, listed, takes_from_another_edition,
};
use crate::testing::vault;
use fixtures::{Snapshot, png, rom, tree, write};
use formats::model::{Field, MediaType, SourceEntry};
use md5::Md5;
use sha1::{Digest, Sha1};
use std::fs;
use tempfile::{TempDir, tempdir};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn snes(seed: u64) -> Vec<u8> {
    rom::snes(seed, false)
}

/// An invented No-Intro list of Super Nintendo games, by entry name and content. Entries
/// with one title are editions of one game.
fn database(folder: &Path, games: &[(&str, &[u8])]) -> Reference {
    let games: String = games
        .iter()
        .map(|(name, content)| {
            let (size, crc, sha1) =
                (content.len(), crc32fast::hash(content), hex(&Sha1::digest(content)));
            format!(
                r#"<game name="{name}"><rom name="{name}.sfc" size="{size}" crc="{crc:08x}" sha1="{sha1}"/></game>"#
            )
        })
        .collect();
    let text = format!(
        "<datafile><header><name>Nintendo - Super Nintendo Entertainment System</name>\
         <version>v1</version></header>{games}</datafile>"
    );
    write(&folder.join("lists"), "no-intro/snes.dat", text.as_bytes());
    let output = folder.join("games.sqlite");
    gamedb::build(&folder.join("lists"), &output).unwrap();
    Reference::open(&output).unwrap()
}

/// The database of most tests: two editions of Star Hopper, and a file named Moon Racer
/// that is another game.
fn known_games(folder: &Path) -> Reference {
    let games: [(&str, &[u8]); 5] = [
        ("Star Hopper (USA)", &snes(1)),
        ("Star Hopper (Europe)", &snes(2)),
        ("Moon Racer (Europe)", &snes(3)),
        ("Moon Raider (Europe)", &snes(4)),
        ("Lamp Quest (Europe)", &snes(5)),
    ];
    database(folder, &games)
}

/// The vault of most tests, with its files read as the background does after an import.
const VAULT: [(&str, u64); 4] = [
    ("snes/Star Hopper (USA).sfc", 1),
    ("snes/Moon Racer (Europe).sfc", 3),
    ("snes/Lamp Quest (Europe).sfc", 5),
    ("snes/Comet (Japan).sfc", 7),
];

fn vault_with(games: &[(&str, u64)], reference: &Reference) -> (TempDir, Vault) {
    let card = tempdir().unwrap();
    for (path, seed) in games {
        let content =
            if path.starts_with("megadrive") { rom::mega_drive(*seed) } else { snes(*seed) };
        write(card.path(), path, &content);
    }
    let (vault_dir, vault) = vault();
    import(&vault, &read(card.path()));
    recognise(&vault, reference, &()).unwrap();
    (vault_dir, vault)
}

/// For each game of another card, by its name, what it may be in the vault.
fn suggested(
    vault: &Vault,
    reference: &Reference,
    games: &[(&str, u64)],
) -> Vec<(String, Vec<crate::import::match_certainty::Suggestion>)> {
    let card = tempdir().unwrap();
    for (path, seed) in games {
        write(card.path(), path, &snes(*seed));
    }
    let source = read(card.path());
    let matcher = Matcher::new(&vault.catalog, reference).unwrap();
    let mut found = Vec::new();
    for (index, game) in source.games.iter().enumerate() {
        let side = matcher.side(&source, index, &Choices::default(), &()).unwrap();
        let suggestions = side.map(|side| matcher.suggest(&side).unwrap()).unwrap_or_default();
        found.push((game.name.clone(), suggestions));
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

fn verdicts(vault: &Vault, reference: &Reference, games: &[(&str, u64)]) -> Vec<(String, Verdict)> {
    let found = suggested(vault, reference, games).into_iter();
    found.flat_map(|(name, all)| all.into_iter().map(move |s| (name.clone(), s.verdict))).collect()
}

fn release_of(vault: &Vault, title: &str) -> i64 {
    releases(vault).iter().find(|game| game.title() == title).unwrap().id
}

#[test]
fn equal_checksums_are_the_same_file_also_when_only_a_list_holds_them() {
    let reference = Reference::none();
    let (_vault_dir, vault) = vault_with(&VAULT, &reference);
    let matcher = Matcher::new(&vault.catalog, &reference).unwrap();
    let content = snes(1);
    let entry = |tag: &str, value: String| SourceEntry {
        extra: vec![("name".into(), "Star Hopper".into()), (tag.into(), value)],
        ..SourceEntry::default()
    };
    let md5 = hex(&Md5::digest(&content)).to_uppercase();
    let crc32 = format!("{:08X}", crc32fast::hash(&content));
    for list in [entry("md5", md5), entry("crc32", crc32)] {
        let side = Side {
            system: "snes".into(),
            name: "Star Hopper (USA).sfc".into(),
            prints: listed(&[list]),
        };
        let found = matcher.suggest(&side).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].verdict, Verdict::SameFile);
    }
    // An unknown checksum is no checksum.
    assert!(listed(&[entry("crc32", "00000000".into())]).is_empty());
}

#[test]
fn another_edition_is_suggested_as_such_with_both_regions_named() {
    let lists = tempdir().unwrap();
    let reference = known_games(lists.path());
    let (_vault_dir, vault) = vault_with(&VAULT, &reference);
    let found = suggested(&vault, &reference, &[("snes/Star Hopper (Europe).sfc", 2)]);
    let [(_, suggestions)] = &found[..] else { panic!("{found:?}") };
    let [edition] = &suggestions[..] else { panic!("{suggestions:?}") };
    let regions = (Some("USA".to_string()), Some("Europe".to_string()));
    assert_eq!(edition.verdict, Verdict::AnotherEdition { ours: regions.0, theirs: regions.1 });
    assert_eq!(edition.release, release_of(&vault, "Star Hopper"));
    assert!(edition.verdict.may_be_accepted() && edition.verdict.is_in_accept_all());
}

#[test]
fn files_of_one_name_that_the_database_lists_as_two_games_are_a_wrong_match() {
    let lists = tempdir().unwrap();
    let reference = known_games(lists.path());
    let (_vault_dir, vault) = vault_with(&VAULT, &reference);
    let found = suggested(&vault, &reference, &[("snes/Moon Racer (Europe).sfc", 4)]);
    let [(_, suggestions)] = &found[..] else { panic!("{found:?}") };
    let [wrong] = &suggestions[..] else { panic!("{suggestions:?}") };
    assert_eq!(wrong.verdict, Verdict::DifferentGame);
    assert!(wrong.agrees.contains(&Fact::Name));
    let names = wrong.ours.iter().chain(&wrong.theirs).map(|known| known.title.as_str());
    assert_eq!(names.collect::<Vec<_>>(), ["Moon Racer", "Moon Raider"]);
    assert!(!wrong.verdict.may_be_accepted() && !wrong.verdict.is_in_accept_all());
}

#[test]
fn without_the_game_database_a_match_by_name_is_never_right() {
    let reference = Reference::none();
    let (_vault_dir, vault) = vault_with(&VAULT, &reference);
    let card = [("snes/Star Hopper (Europe).sfc", 2), ("snes/Moon Racer (Europe).sfc", 4)];
    let found = verdicts(&vault, &reference, &card);
    let names = |n: &str| n.to_string();
    assert_eq!(
        found,
        [
            (names("Moon Racer (Europe).sfc"), Verdict::CantTell(Likeness::FullName)),
            (names("Star Hopper (Europe).sfc"), Verdict::CantTell(Likeness::TitleOnly)),
        ]
    );
}

#[test]
fn a_file_the_database_knows_alone_cannot_tell_and_shows_what_speaks_for_the_match() {
    let lists = tempdir().unwrap();
    let reference = known_games(lists.path());
    let (_vault_dir, vault) = vault_with(&VAULT, &reference);
    let card = [("snes/Lamp Quest (Europe).sfc", 6), ("snes/Comet.sfc", 8)];
    let found = suggested(&vault, &reference, &card);
    let [(_, comet), (_, lamp)] = &found[..] else { panic!("{found:?}") };
    // The database knows the vault's Lamp Quest and not the other file.
    assert_eq!(lamp[0].verdict, Verdict::CantTell(Likeness::FullName));
    assert_eq!(
        lamp[0].ours.as_ref().map(|known| known.entry.as_str()),
        Some("Lamp Quest (Europe)")
    );
    assert_eq!(lamp[0].theirs, None);
    assert_eq!(lamp[0].agrees, [Fact::Title, Fact::Region, Fact::Name, Fact::Size]);
    assert!(lamp[0].verdict.is_in_accept_all());
    // Only the title: answered one by one.
    assert_eq!(comet[0].verdict, Verdict::CantTell(Likeness::TitleOnly));
    assert_eq!(comet[0].agrees, [Fact::Title, Fact::Size]);
    assert!(comet[0].verdict.may_be_accepted() && !comet[0].verdict.is_in_accept_all());
}

#[test]
fn two_games_with_one_name_on_two_systems_are_never_suggested_for_each_other() {
    let reference = Reference::none();
    let vault_games = [("megadrive/Lantern Knight (USA).md", 9)];
    let (_vault_dir, vault) = vault_with(&vault_games, &reference);
    let found = verdicts(&vault, &reference, &[("snes/Lantern Knight (USA).sfc", 9)]);
    let other = Verdict::OtherSystem { ours: "megadrive".into(), theirs: "snes".into() };
    assert_eq!(found, [("Lantern Knight (USA).sfc".to_string(), other.clone())]);
    assert!(!other.may_be_accepted() && !other.is_in_accept_all());
}

#[test]
fn not_the_same_is_remembered_for_those_two_files_only() {
    let reference = Reference::none();
    let (_vault_dir, vault) = vault_with(&VAULT, &reference);
    let card = tempdir().unwrap();
    write(card.path(), "snes/Comet.sfc", &snes(8));
    let source = read(card.path());
    let matcher = Matcher::new(&vault.catalog, &reference).unwrap();
    let side = matcher.side(&source, 0, &Choices::default(), &()).unwrap().unwrap();
    let comet = matcher.suggest(&side).unwrap()[0].release;
    matcher.not_the_same(comet, &side).unwrap();
    assert_eq!(matcher.suggest(&side).unwrap(), []);

    // A later import reads the file anew, and another file of the name is asked about.
    let again = verdicts(&vault, &reference, &[("snes/Comet.sfc", 8)]);
    assert_eq!(again, []);
    let other = verdicts(&vault, &reference, &[("snes/Comet.sfc", 10)]);
    assert_eq!(other, [("Comet.sfc".to_string(), Verdict::CantTell(Likeness::TitleOnly))]);
}

#[test]
fn another_edition_gives_media_and_description_but_not_title_region_language_or_date() {
    assert!(takes_from_another_edition(Field::Description));
    let edition = [Field::Title, Field::Region, Field::Language, Field::ReleaseDate, Field::Genre];
    assert!(edition.iter().all(|field| !takes_from_another_edition(*field)));
    // What the person noted about their own copy stays with it.
    let own = [Field::Favorite, Field::PlayCount, Field::Completed, Field::Emulator];
    assert!(own.iter().all(|field| !takes_from_another_edition(*field)));
}

#[test]
fn matching_reads_the_source_and_writes_nothing_to_it() {
    let reference = Reference::none();
    let (_vault_dir, vault) = vault_with(&VAULT, &reference);
    let card = tempdir().unwrap();
    write(card.path(), "snes/Comet.sfc", &snes(8));
    let before = Snapshot::take(card.path());
    let source = read(card.path());
    let matcher = Matcher::new(&vault.catalog, &reference).unwrap();
    let side = matcher.side(&source, 0, &Choices::default(), &()).unwrap().unwrap();
    matcher.not_the_same(matcher.suggest(&side).unwrap()[0].release, &side).unwrap();
    assert!(before.diff(&Snapshot::take(card.path())).is_empty());
}

/// A card with the European edition of a game the vault has from America, its cover and its
/// details.
fn european_card(root: &Path) {
    let list = "<gameList><game><path>./Star Hopper (Europe).sfc</path>\
        <name>Star Hopper Europa</name><desc>Hop from star to star.</desc>\
        <genre>Platform</genre><releasedate>19950301T000000</releasedate></game></gameList>";
    let cover = png(8, 8, [1, 2, 3]);
    tree(
        root,
        &[
            ("ROMs/snes/Star Hopper (Europe).sfc", &snes(2)),
            ("ES-DE/gamelists/snes/gamelist.xml", list.as_bytes()),
            ("ES-DE/downloaded_media/snes/covers/Star Hopper (Europe).png", &cover),
        ],
    );
}

#[test]
fn on_a_full_import_a_familiar_game_comes_in_as_its_own_unless_the_match_is_accepted() {
    let reference = Reference::none();
    let card = tempdir().unwrap();
    european_card(card.path());
    let source = read(card.path());
    let key = source.games[0].key().to_string();

    let (_vault_dir, vault) = vault_with(&VAULT[..1], &reference);
    let report = import(&vault, &source);
    assert_eq!((report.games_added, report.games_existing), (1, 0));
    assert_eq!(titles(&vault), ["Star Hopper", "Star Hopper Europa"]);

    let (_vault_dir, vault) = vault_with(&VAULT[..1], &reference);
    let usa = release_of(&vault, "Star Hopper");
    let choices = Choices { matched: [(key, usa)].into(), ..Choices::default() };
    let plan = planned(&source, &choices, Some(&vault));
    assert_eq!((plan.new_games, plan.existing_games), (0, 1));
    let report = start(&vault, &source, &choices, &()).unwrap();
    assert_eq!((report.games_added, report.games_existing, report.questions), (0, 1, 0));
    let game = &releases(&vault)[0];
    assert_eq!(releases(&vault).len(), 1);
    // Its file stays out. Media and description come, title and date stay those of the vault.
    let parts: Vec<_> = game.parts.iter().map(|part| part.name.as_str()).collect();
    assert_eq!(parts, ["Star Hopper (USA).sfc"]);
    assert!(fs::read_dir(vault.root().join("roms/snes")).unwrap().count() == 1);
    assert_eq!(game.shown(Field::Description), Some("Hop from star to star."));
    assert_eq!(game.shown(Field::Genre), None);
    assert_eq!((game.title(), game.shown(Field::ReleaseDate)), ("Star Hopper", None));
    assert_eq!(game.shown(Field::Region), Some("USA"));
    assert_eq!(game.media.iter().map(|media| media.kind).collect::<Vec<_>>(), [MediaType::Cover]);
}

#[test]
fn an_accepted_match_with_a_game_of_another_system_is_refused() {
    let reference = Reference::none();
    let card = tempdir().unwrap();
    european_card(card.path());
    let source = read(card.path());
    let vault_games = [("megadrive/Star Hopper (USA).md", 1)];
    let (_vault_dir, vault) = vault_with(&vault_games, &reference);
    let other = releases(&vault)[0].id;
    let matched = [(source.games[0].key().to_string(), other)].into();
    let report = start(&vault, &source, &Choices { matched, ..Choices::default() }, &()).unwrap();
    assert_eq!((report.games_added, report.games_existing, report.failed.len()), (0, 0, 1));
    let game = &releases(&vault)[0];
    assert_eq!((releases(&vault).len(), game.shown(Field::Description)), (1, None));
}

#[test]
fn a_beta_or_another_disc_with_the_same_region_is_answered_one_by_one() {
    let reference = Reference::none();
    let (_vault_dir, vault) = vault_with(&VAULT, &reference);
    let card = [
        ("snes/Comet (Japan) (Beta).sfc", 8),
        ("snes/Comet (Japan) (Disc 2).sfc", 11),
        ("snes/comet  (japan).sfc", 12),
    ];
    let found = verdicts(&vault, &reference, &card);
    let one_by_one = Verdict::CantTell(Likeness::TitleOnly);
    let full_name = Verdict::CantTell(Likeness::FullName);
    let expected = [
        ("Comet (Japan) (Beta).sfc", one_by_one.clone()),
        ("Comet (Japan) (Disc 2).sfc", one_by_one),
        ("comet  (japan).sfc", full_name),
    ];
    assert_eq!(found, expected.map(|(name, verdict)| (name.to_string(), verdict)));
}

#[test]
fn a_game_whose_file_the_vault_has_is_not_suggested() {
    let reference = Reference::none();
    let (_vault_dir, vault) = vault_with(&VAULT, &reference);
    // The bytes of the vault's Comet (Japan) under another name.
    assert_eq!(verdicts(&vault, &reference, &[("snes/Comet.sfc", 7)]), []);
}

#[test]
fn an_accepted_match_leaves_the_records_of_the_vault_game_alone() {
    let reference = Reference::none();
    let card = tempdir().unwrap();
    european_card(card.path());
    let source = read(card.path());
    let (_vault_dir, vault) = vault_with(&VAULT[..1], &reference);
    let usa = release_of(&vault, "Star Hopper");
    let before = vault.catalog.records(usa).unwrap();
    let choices =
        Choices { matched: [(source.games[0].key().into(), usa)].into(), ..Choices::default() };
    start(&vault, &source, &choices, &()).unwrap();
    assert_eq!(releases(&vault).len(), 1);
    assert_eq!(vault.catalog.records(usa).unwrap(), before);
}

#[test]
fn another_edition_from_the_same_source_fills_gaps_and_asks_about_the_rest() {
    let card = tempdir().unwrap();
    let game = |region: &str, text: &str| {
        format!(
            "<game><path>./Star Hopper ({region}).sfc</path><name>Star Hopper</name>\
             <desc>{text}</desc></game>"
        )
    };
    let usa = game("USA", "Hop across America.");
    let list = format!("<gameList>{usa}</gameList>");
    let list_path = "ES-DE/gamelists/snes/gamelist.xml";
    tree(
        card.path(),
        &[("ROMs/snes/Star Hopper (USA).sfc", &snes(1)), (list_path, list.as_bytes())],
    );
    let (_vault_dir, vault) = vault();
    import(&vault, &read(card.path()));
    let ours = release_of(&vault, "Star Hopper");

    let list = format!("<gameList>{usa}{}</gameList>", game("Europe", "Hop across Europe."));
    let europe = &snes(2);
    tree(
        card.path(),
        &[("ROMs/snes/Star Hopper (Europe).sfc", europe), (list_path, list.as_bytes())],
    );
    let source = read(card.path());
    let key = source.games.iter().find(|game| game.name.contains("Europe")).unwrap().key();
    let choices = Choices { matched: [(key.to_string(), ours)].into(), ..Choices::default() };
    let report = start(&vault, &source, &choices, &()).unwrap();
    assert_eq!((report.games_added, report.questions), (0, 1));
    let game = vault.catalog.releases(&[ours]).unwrap().remove(0);
    assert_eq!(game.shown(Field::Description), Some("Hop across America."));
    let asked = vault.catalog.questions(QuestionState::Open).unwrap();
    let Proposal::Field { field, value, .. } = &asked[0].proposal else { panic!("{asked:?}") };
    assert_eq!((*field, value.as_str()), (Field::Description, "Hop across Europe."));
}

#[test]
fn an_accepted_match_is_checked_again_and_refused_when_it_cannot_be_one() {
    let lists = tempdir().unwrap();
    let reference = known_games(lists.path());
    let (_vault_dir, vault) = vault_with(&VAULT, &reference);
    let device = NewRelease { kind: ReleaseKind::Needed, ..crate::testing::game("snes", "Comet") };
    let device = vault.catalog.add_release(&device).unwrap();
    let card = tempdir().unwrap();
    write(card.path(), "snes/Moon Racer (Europe).sfc", &snes(4));
    write(card.path(), "snes/Comet.sfc", &snes(8));
    let source = read(card.path());
    let key = |name: &str| source.games.iter().find(|game| game.name == name).unwrap().key();
    let moon = release_of(&vault, "Moon Racer");
    let matched =
        [(key("Moon Racer (Europe).sfc").into(), moon), (key("Comet.sfc").into(), device)];
    let choices = Choices { matched: matched.into(), ..Choices::default() };
    let report =
        run(&vault, &source, &choices, &reference, begin(&vault, &source, &choices).unwrap(), &())
            .unwrap();
    let mut failed: Vec<_> = report.failed.iter().map(|item| item.detail.as_str()).collect();
    failed.sort();
    assert_eq!(
        failed,
        [
            "it can't be matched: the game database knows them as two games",
            "it can't be matched: the other one is a system file or an arcade set",
        ]
    );
    assert_eq!((report.games_added, report.games_existing), (0, 0));
    assert_eq!(releases(&vault).len(), VAULT.len() + 1);
}

#[test]
fn a_source_whose_only_game_was_accepted_as_a_match_is_still_kept_out_of_exports() {
    use crate::export::check::{Problem, problem};
    let card = tempdir().unwrap();
    european_card(card.path());
    let source = read(card.path());
    let (_vault_dir, vault) = vault_with(&VAULT[..1], &Reference::none());
    let usa = release_of(&vault, "Star Hopper");
    let before = vault.catalog.records(usa).unwrap();
    let choices =
        Choices { matched: [(source.games[0].key().into(), usa)].into(), ..Choices::default() };
    start(&vault, &source, &choices, &()).unwrap();
    let folders =
        ["ROMs/snes", "ROMs", "ES-DE/downloaded_media/snes/covers", "ES-DE/downloaded_media"];
    for folder in folders {
        let found = problem(&vault, &card.path().join(folder)).unwrap();
        assert_eq!(found, Some(Problem::InSource), "{folder}");
    }
    assert_eq!(vault.catalog.records(usa).unwrap(), before);
}
