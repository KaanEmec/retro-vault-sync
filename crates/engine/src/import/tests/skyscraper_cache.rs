//! Media and details from Skyscraper's cache for games that the vault has. The cache holds no
//! game file: its SHA-1 finds the same file, and a name alone is a question.

use super::*;
use crate::catalog::alternatives::ValueAlternative;
use crate::catalog::edits::Edit;
use crate::import::match_certainty::{Likeness, Verdict, candidates};
use crate::media;
use crate::testing::vault;
use fixtures::{CachedGame, Snapshot, png, rom, skyscraper_cache};
use formats::model::{Field, MediaType, Provided};
use sha1::{Digest, Sha1};
use tempfile::{TempDir, tempdir};

fn sha1(bytes: &[u8]) -> String {
    format!("{:x}", Sha1::digest(bytes))
}

fn release(vault: &Vault, title: &str) -> Release {
    let found = releases(vault).into_iter().find(|game| game.title() == title);
    found.unwrap_or_else(|| panic!("no game {title}"))
}

fn main_file(game: &Release, kind: MediaType) -> Option<String> {
    let main = game.media.iter().find(|media| media.kind == kind && media.is_main);
    main.map(|media| media.file.path.clone())
}

/// A vault with Orbit and Star Hopper from an ES-DE card, with their checksums read. Orbit has
/// a description, a cover of 1600 by 1200 pixels and small fanart.
fn vault_with_games() -> (TempDir, TempDir, Vault) {
    vault_with(&png(1600, 1200, [1, 2, 3]), &png(64, 36, [4, 5, 6]))
}

fn vault_with(cover: &[u8], fanart: &[u8]) -> (TempDir, TempDir, Vault) {
    let card = tempdir().unwrap();
    let files: [(&str, &[u8]); 5] = [
        ("ROMs/snes/Orbit (USA).sfc", &rom::snes(1, false)),
        ("ROMs/snes/Star Hopper (Europe).sfc", &rom::snes(2, false)),
        (
            "ES-DE/gamelists/snes/gamelist.xml",
            b"<gameList><game><path>./Orbit (USA).sfc</path><name>Orbit</name>\
              <desc>Mine.</desc></game></gameList>",
        ),
        ("ES-DE/downloaded_media/snes/covers/Orbit (USA).png", cover),
        ("ES-DE/downloaded_media/snes/fanart/Orbit (USA).png", fanart),
    ];
    fixtures::tree(card.path(), &files);
    let (dir, vault) = vault();
    assert_eq!(import(&vault, &read(card.path())).games_added, 2);
    // The background reading stores the checksums that the cache is compared with.
    recognise(&vault, &Reference::none(), &()).unwrap();
    (card, dir, vault)
}

/// A cache with Orbit under another name, Star Hopper by the SHA-1 of its name, and a game that
/// the vault doesn't have.
fn cache() -> (TempDir, Source) {
    let dir = tempdir().unwrap();
    let (orbit, hopper) = (sha1(&rom::snes(1, false)), sha1(b"Star Hopper (USA).sfc"));
    let ghost = sha1(b"ghost");
    let games = [
        CachedGame { id: &orbit, rom: "/home/pi/roms/snes/Renamed.sfc", title: "Orbit" },
        CachedGame { id: &hopper, rom: "/home/pi/roms/snes/Star Hopper (USA).sfc", title: "Hop" },
        CachedGame { id: &ghost, rom: "/home/pi/roms/snes/Ghost.sfc", title: "Ghost" },
    ];
    skyscraper_cache(&dir.path().join("snes"), &games);
    let source = read(dir.path());
    (dir, source)
}

fn media_only(overwrite: Overwrite) -> Choices {
    Choices { no_new_games: true, overwrite, ..Choices::default() }
}

#[test]
fn a_skyscraper_cache_brings_media_and_details_to_the_same_file_and_asks_about_a_name() {
    let (_card, _vault_dir, vault) = vault_with_games();
    let (dir, source) = cache();
    let before = Snapshot::take(dir.path());
    assert_eq!(source.library.product, "skyscraper-cache");
    assert!(!source.has_game_files());

    let compared = compare(&source, &vault, &()).unwrap();
    let orbit = release(&vault, "Orbit").id;
    let at = |name: &str| source.games.iter().position(|game| game.name == name).unwrap();
    let by_checksum = &compared.games[at("Renamed.sfc")];
    assert_eq!(by_checksum.release(Some("snes")), Some(orbit), "the same bytes, another name");
    assert!(compared.games[at("Star Hopper (USA).sfc")].looks_familiar(Some("snes")));
    let found =
        candidates(&vault, &source, &compared, &Choices::default(), &Reference::none(), &())
            .unwrap();
    let [hopper] = &found[..] else { panic!("{found:?}") };
    assert_eq!(hopper.suggestions[0].verdict, Verdict::CantTell(Likeness::TitleOnly));

    let choices = media_only(Overwrite::default());
    let plan = planned(&source, &choices, Some(&vault));
    assert_eq!((plan.new_games, plan.existing_games, plan.familiar_games), (0, 1, 1));
    let report = start(&vault, &source, &choices, &()).unwrap();
    assert_eq!((report.games_added, report.games_existing), (0, 1));

    let game = release(&vault, "Orbit");
    assert_eq!(game.shown(Field::Description), Some("Mine."), "Fill gaps keeps what it has");
    assert_eq!(game.shown(Field::Genre), Some("Action; Platform"));
    let screenshot = main_file(&game, MediaType::Screenshot).unwrap();
    assert!(screenshot.ends_with(".png"), "the type that its bytes show: {screenshot}");
    // The vault keeps where each value came from, and when.
    let records = vault.catalog.records(orbit).unwrap();
    let (_, cached) = records.iter().find(|(_, record)| record.sha1.is_some()).unwrap();
    let at = Some("2026-01-01T00:00:00Z".into());
    let from = Provided { by: "screenscraper".into(), at, ..Provided::default() };
    assert_eq!(cached.provided[&Field::Genre], from);
    let hopper = release(&vault, "Star Hopper");
    assert!(hopper.media.is_empty(), "a name alone waits for Check matches");
    assert_eq!(hopper.shown(Field::Genre), None);
    assert!(before.diff(&Snapshot::take(dir.path())).is_empty(), "the cache is untouched");
}

#[test]
fn a_smaller_skyscraper_cache_picture_never_takes_the_place_of_a_larger_one() {
    let (_card, _vault_dir, vault) = vault_with_games();
    let (_dir, source) = cache();
    let cover = main_file(&release(&vault, "Orbit"), MediaType::Cover);

    // Compare never asks about it.
    let compared = compare(&source, &vault, &()).unwrap();
    let asking = media_only(Overwrite { all: Rule::Ask, ..Overwrite::default() });
    let asked = differences(&vault, &source, &compared, &asking, &[]).unwrap();
    let kinds: Vec<Kind> = asked.iter().map(|difference| difference.kind).collect();
    assert_eq!(kinds, [Kind::Detail(Field::Description), Kind::Media(MediaType::Fanart)]);
    let report = start(&vault, &source, &asking, &()).unwrap();
    assert_eq!(report.questions, 2, "the description and the fanart");

    // Not under Overwrite all, and not with an answer for the game either.
    let key = source.games.iter().find(|g| g.name == "Renamed.sfc").unwrap().key().to_string();
    let take =
        Answered { kind: Kind::Media(MediaType::Cover), game: Some(key), answer: Answer::TakeNew };
    for overwrite in [
        Overwrite { all: Rule::Overwrite, ..Overwrite::default() },
        Overwrite { all: Rule::Ask, answers: vec![take], ..Overwrite::default() },
    ] {
        start(&vault, &source, &media_only(overwrite), &()).unwrap();
        let game = release(&vault, "Orbit");
        assert_eq!(main_file(&game, MediaType::Cover), cover, "the larger one stays the main one");
    }
    let game = release(&vault, "Orbit");
    let covers = game.media.iter().filter(|media| media.kind == MediaType::Cover).count();
    assert_eq!(covers, 2, "the cache's cover is beside it, for the person to choose");
    // Fanart is never made smaller, so Overwrite takes it.
    assert!(main_file(&game, MediaType::Fanart).unwrap().ends_with(".jpg"));
    assert_eq!(game.shown(Field::Description), Some("Invented story of Orbit & friends."));
}

#[test]
fn an_edit_is_never_replaced_by_a_skyscraper_cache_value() {
    let (_card, _vault_dir, vault) = vault_with_games();
    let orbit = release(&vault, "Orbit").id;
    let own = Edit::Set("My own words.".into());
    vault.catalog.edit(&[orbit], Field::Description, &own).unwrap();
    let (_dir, source) = cache();
    let overwrite = media_only(Overwrite { all: Rule::Overwrite, ..Overwrite::default() });
    let report = start(&vault, &source, &overwrite, &()).unwrap();
    assert_eq!(report.edits_kept, 1);
    let game = release(&vault, "Orbit");
    assert_eq!(game.shown(Field::Description), Some("My own words."));
    assert_eq!(game.shown(Field::ReleaseDate), Some("1994-03-01"), "a gap is filled");
}

/// Files are told apart by their place, so games can have the same small file, such as a
/// pointer. A checksum then needs the name too, and finds the game only if it is the one.
#[test]
fn a_skyscraper_cache_checksum_of_a_small_file_that_games_share_is_no_same_file() {
    let card = tempdir().unwrap();
    let pointer = b"invented pointer";
    let files: [(&str, &[u8]); 3] = [
        ("ROMs/snes/Alpha.sfc", pointer),
        ("ROMs/snes/Beta.sfc", pointer),
        ("ROMs/snes/Other/Beta.sfc", pointer),
    ];
    fixtures::tree(card.path(), &files);
    let (_vault_dir, vault) = vault();
    assert_eq!(import(&vault, &read(card.path())).games_added, 3);
    recognise(&vault, &Reference::none(), &()).unwrap();
    let alpha = release(&vault, "Alpha").id;

    let id = sha1(pointer);
    for (rom, same) in [("Alpha.sfc", Some(alpha)), ("Renamed.sfc", None), ("Beta.sfc", None)] {
        let dir = tempdir().unwrap();
        let path = format!("/home/pi/roms/snes/{rom}");
        skyscraper_cache(
            &dir.path().join("snes"),
            &[CachedGame { id: &id, rom: &path, title: "" }],
        );
        let source = read(dir.path());
        let compared = compare(&source, &vault, &()).unwrap();
        assert_eq!(compared.games[0].release(Some("snes")), same, "{rom}");
    }
}

/// The plan counts a smaller picture as it is brought: beside the main one, which, if the
/// person chose it, is an edit kept.
#[test]
fn the_plan_counts_what_a_smaller_skyscraper_cache_picture_does() {
    for all in [Rule::Overwrite, Rule::Ask] {
        let (_card, _vault_dir, vault) = vault_with_games();
        let game = release(&vault, "Orbit");
        let cover = game.media.iter().find(|media| media.kind == MediaType::Cover).unwrap();
        vault.catalog.choose_main_media(cover.id, MediaType::Cover).unwrap();
        let (_dir, source) = cache();
        let choices = media_only(Overwrite { all, ..Overwrite::default() });
        let plan = planned(&source, &choices, Some(&vault));
        let report = start(&vault, &source, &choices, &()).unwrap();
        let counted = (plan.effects.replaced, plan.effects.edits_kept, plan.effects.questions);
        assert_eq!(counted, (report.replaced, report.edits_kept, report.questions), "{all:?}");
    }
}

#[test]
fn undo_takes_back_exactly_what_a_skyscraper_cache_import_brought() {
    let (_card, _vault_dir, vault) = vault_with_games();
    let before = (release(&vault, "Orbit"), release(&vault, "Star Hopper"));
    let (files, paths) = (vault.catalog.file_count().unwrap(), Snapshot::take(vault.root()));
    let (_dir, source) = cache();
    let overwrite = media_only(Overwrite { all: Rule::Overwrite, ..Overwrite::default() });
    let report = start(&vault, &source, &overwrite, &()).unwrap();
    assert_eq!((report.games_added, report.games_existing), (0, 1));
    assert_ne!(release(&vault, "Orbit"), before.0, "the cache brought something");

    let preview = undo_preview(&vault).unwrap().unwrap();
    assert_eq!((preview.games_added, preview.games_changed), (0, 1));
    undo(&vault, &preview).unwrap();
    assert_eq!((release(&vault, "Orbit"), release(&vault, "Star Hopper")), before);
    assert_eq!(vault.catalog.file_count().unwrap(), files);
    let diff = paths.diff(&Snapshot::take(vault.root()));
    let is_game_or_media = |path: &&String| path.starts_with("roms/") || path.starts_with("media/");
    let moved: Vec<_> = diff.added.iter().chain(&diff.removed).filter(is_game_or_media).collect();
    assert!(moved.is_empty(), "{moved:?}");
    assert_eq!(undo_preview(&vault).unwrap(), None, "nothing is left to undo");
}

/// D-102: a picture that Skyscraper may have made smaller is still the better one when the main
/// picture has fewer pixels. The rules still decide whether anything replaces the main one.
#[test]
fn a_skyscraper_cache_picture_takes_the_place_only_of_a_main_picture_with_fewer_pixels() {
    let (_card, _vault_dir, vault) = vault_with(&png(320, 240, [1, 2, 3]), &png(64, 36, [4, 5, 6]));
    let old = main_file(&release(&vault, "Orbit"), MediaType::Cover).unwrap();
    let (_dir, source) = cache();
    let compared = compare(&source, &vault, &()).unwrap();
    let asking = media_only(Overwrite { all: Rule::Ask, ..Overwrite::default() });
    let asked = differences(&vault, &source, &compared, &asking, &[]).unwrap();
    assert!(asked.iter().any(|difference| difference.kind == Kind::Media(MediaType::Cover)));

    start(&vault, &source, &media_only(Overwrite::default()), &()).unwrap();
    let cover = main_file(&release(&vault, "Orbit"), MediaType::Cover);
    assert_eq!(cover.as_ref(), Some(&old), "Fill gaps keeps what the game has");

    let overwrite = media_only(Overwrite { all: Rule::Overwrite, ..Overwrite::default() });
    let plan = planned(&source, &overwrite, Some(&vault));
    let report = start(&vault, &source, &overwrite, &()).unwrap();
    assert_eq!(plan.effects.replaced, report.replaced);
    let game = release(&vault, "Orbit");
    let main = main_file(&game, MediaType::Cover).unwrap();
    assert_eq!(media::size(&vault.resolve(&main).unwrap()), Some((800, 600)));
    assert!(game.media.iter().any(|media| media.file.path == old), "the old one stays beside");
}

/// D-101: other sites' values come in beside the ones that Skyscraper would choose, which stay
/// what the game uses.
#[test]
fn other_sites_values_of_a_skyscraper_cache_come_beside_its_choice() {
    let fanart = |vault: &Vault| {
        let game = release(vault, "Orbit");
        let all = game.media.iter().filter(|m| m.kind == MediaType::Fanart).count();
        let main = main_file(&game, MediaType::Fanart).unwrap();
        (all, media::size(&vault.resolve(&main).unwrap()).unwrap())
    };
    let overwrite = media_only(Overwrite { all: Rule::Overwrite, ..Overwrite::default() });
    let (_dir, source) = cache();
    let (_card, _vault_dir, vault) = vault_with_games();
    start(&vault, &source, &overwrite, &()).unwrap();
    assert_eq!(fanart(&vault), (3, (1280, 720)), "the card's, Skyscraper's and the other site's");
    // Also when the game has Skyscraper's own fanart already.
    let theirs = fixtures::jpeg(1280, 720, [90, 20, 20]);
    let (_other_card, _other_dir, other) = vault_with(&png(1600, 1200, [1, 2, 3]), &theirs);
    start(&other, &source, &overwrite, &()).unwrap();
    assert_eq!(fanart(&other), (2, (1280, 720)));

    let orbit = release(&vault, "Orbit").id;
    let found = vault.catalog.value_alternatives(orbit, Field::Description).unwrap();
    let values: Vec<(&str, bool, Option<&str>)> =
        found.iter().map(|found| (found.value.as_str(), found.current, by(found))).collect();
    assert_eq!(
        values,
        [
            ("Invented story of Orbit & friends.", true, Some("screenscraper")),
            ("Mine.", false, None),
            ("A newer invented story.", false, Some("thegamesdb")),
        ]
    );
}

fn by(found: &ValueAlternative) -> Option<&str> {
    found.provided.as_ref().map(|provided| provided.by.as_str())
}

/// What the person deleted stays deleted when the same cache is imported again, and its file
/// stays in the vault.
#[test]
fn a_deleted_alternative_from_a_skyscraper_cache_does_not_come_back() {
    let (_card, _vault_dir, vault) = vault_with_games();
    let (_dir, source) = cache();
    let overwrite = media_only(Overwrite { all: Rule::Overwrite, ..Overwrite::default() });
    start(&vault, &source, &overwrite, &()).unwrap();
    let game = release(&vault, "Orbit");
    let other = |game: &Release| {
        let size = |path: &str| media::size(&vault.resolve(path).unwrap());
        let mut fanart = game.media.iter().filter(|m| m.kind == MediaType::Fanart);
        fanart.find(|m| size(&m.file.path) == Some((1920, 1080))).map(|m| m.id)
    };
    let picture = other(&game).expect("the other site's fanart");
    let files = vault.catalog.file_count().unwrap();
    vault.catalog.remove_media(picture).unwrap();
    vault.catalog.remove_value(game.id, Field::Description, "A newer invented story.").unwrap();
    assert_eq!(vault.catalog.file_count().unwrap(), files, "the file stays in the vault");

    start(&vault, &source, &overwrite, &()).unwrap();
    let game = release(&vault, "Orbit");
    assert_eq!(other(&game), None);
    let values = vault.catalog.value_alternatives(game.id, Field::Description).unwrap();
    assert!(values.iter().all(|found| found.value != "A newer invented story."));
}

/// A picture that the person removed is neither asked about nor linked again, whatever the
/// answer.
#[test]
fn a_removed_skyscraper_cache_picture_is_not_asked_about_again() {
    let (_card, _vault_dir, vault) = vault_with(&png(320, 240, [1, 2, 3]), &png(64, 36, [4, 5, 6]));
    let (_dir, source) = cache();
    let overwrite = media_only(Overwrite { all: Rule::Overwrite, ..Overwrite::default() });
    start(&vault, &source, &overwrite, &()).unwrap();
    let game = release(&vault, "Orbit");
    let theirs = game.media.iter().find(|m| m.kind == MediaType::Cover && m.is_main).unwrap();
    vault.catalog.remove_media(theirs.id).unwrap();

    let compared = compare(&source, &vault, &()).unwrap();
    let asking = media_only(Overwrite { all: Rule::Ask, ..Overwrite::default() });
    let asked = differences(&vault, &source, &compared, &asking, &[]).unwrap();
    assert!(asked.iter().all(|difference| difference.kind != Kind::Media(MediaType::Cover)));
    let key = source.games.iter().find(|g| g.name == "Renamed.sfc").unwrap().key().to_string();
    let take =
        Answered { kind: Kind::Media(MediaType::Cover), game: Some(key), answer: Answer::TakeNew };
    let answered = Overwrite { all: Rule::Ask, answers: vec![take], ..Overwrite::default() };
    start(&vault, &source, &media_only(answered), &()).unwrap();
    let covers =
        release(&vault, "Orbit").media.iter().filter(|m| m.kind == MediaType::Cover).count();
    assert_eq!(covers, 1);
}

/// Removing a game takes the files of its removed pictures along.
#[test]
fn a_removed_game_takes_its_removed_pictures_along() {
    let (_card, _vault_dir, vault) = vault_with_games();
    let (_dir, source) = cache();
    let overwrite = media_only(Overwrite { all: Rule::Overwrite, ..Overwrite::default() });
    start(&vault, &source, &overwrite, &()).unwrap();
    let game = release(&vault, "Orbit");
    let fanart = game.media.iter().find(|m| m.kind == MediaType::Fanart && !m.is_main).unwrap();
    let path = vault.resolve(&fanart.file.path).unwrap();
    vault.catalog.remove_media(fanart.id).unwrap();
    crate::manage::remove(&vault, &[game.id]).unwrap();
    assert!(!path.exists(), "its file went to the bin with the game");
}

/// D-119: when the app closes, a removed picture that nothing else uses goes to the computer's
/// bin, its removal can no longer be undone, and the same bytes don't come back.
#[test]
fn a_removed_picture_goes_to_the_bin_when_the_app_closes() {
    let (_card, _vault_dir, vault) = vault_with_games();
    let (_dir, source) = cache();
    let overwrite = media_only(Overwrite { all: Rule::Overwrite, ..Overwrite::default() });
    start(&vault, &source, &overwrite, &()).unwrap();
    let game = release(&vault, "Orbit");
    let fanart = game.media.iter().find(|m| m.kind == MediaType::Fanart && !m.is_main).unwrap();
    let path = vault.resolve(&fanart.file.path).unwrap();
    let files = vault.catalog.file_count().unwrap();
    vault.catalog.remove_media(fanart.id).unwrap();
    crate::manage::bin_removed_media(&vault).unwrap();
    assert!(!path.exists());
    assert_eq!(vault.catalog.file_count().unwrap(), files - 1);
    assert_eq!(vault.catalog.last_change().unwrap(), None, "no Undo of the removal is left");
    start(&vault, &source, &overwrite, &()).unwrap();
    let after = release(&vault, "Orbit");
    let count = |game: &Release| game.media.iter().filter(|m| m.kind == MediaType::Fanart).count();
    assert_eq!(count(&after), count(&game) - 1, "the same bytes don't come back");
}

/// A detail's value that the person removed doesn't come in again, also by Overwrite.
#[test]
fn a_removed_value_is_not_brought_by_the_next_import() {
    let (_card, _vault_dir, vault) = vault_with_games();
    let orbit = release(&vault, "Orbit").id;
    let theirs = "Invented story of Orbit & friends.";
    vault.catalog.remove_value(orbit, Field::Description, theirs).unwrap();
    let (_dir, source) = cache();
    let overwrite = media_only(Overwrite { all: Rule::Overwrite, ..Overwrite::default() });
    start(&vault, &source, &overwrite, &()).unwrap();
    assert_eq!(release(&vault, "Orbit").shown(Field::Description), Some("Mine."));
}

/// D-102 compares pixels: one as large as the main picture doesn't replace it, and neither does
/// any picture when the main one can't be read.
#[test]
fn a_skyscraper_cache_picture_of_the_same_size_or_against_an_unreadable_one_stays_beside() {
    let overwrite = media_only(Overwrite { all: Rule::Overwrite, ..Overwrite::default() });
    let (_dir, source) = cache();
    for cover in [png(800, 600, [1, 2, 3]), b"no picture at all".to_vec()] {
        let (_card, _vault_dir, vault) = vault_with(&cover, &png(64, 36, [4, 5, 6]));
        let old = main_file(&release(&vault, "Orbit"), MediaType::Cover);
        assert!(old.is_some());
        start(&vault, &source, &overwrite, &()).unwrap();
        assert_eq!(main_file(&release(&vault, "Orbit"), MediaType::Cover), old);
    }
}
