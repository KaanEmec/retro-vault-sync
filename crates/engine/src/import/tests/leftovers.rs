//! Pictures whose names say more than a game's name, and questions that need no person.

use super::*;
use crate::catalog::files::FileKind;
use crate::catalog::questions::{NewQuestion, Proposal, Question, QuestionState, UNMATCHED};
use crate::catalog::releases::{NewMedia, Role};
use crate::import::leftovers::{certain, said_by_name, settle};
use crate::testing::{game, listed_file, part, vault};
use fixtures::{png, rom, write};
use formats::model::MediaType;
use tempfile::{TempDir, tempdir};

/// An ES-DE card with one game for the NES, pictures in folders by kind, and those of another
/// scraper in `images`.
fn card(pictures: &[(&str, u8)]) -> TempDir {
    let dir = tempdir().unwrap();
    write(dir.path(), "ROMs/nes/Orbit.nes", &rom::gb(1));
    let list = "<gameList><game><path>./Orbit.nes</path><name>Orbit</name></game></gameList>";
    write(dir.path(), "ES-DE/gamelists/nes/gamelist.xml", list.as_bytes());
    for (path, shade) in pictures {
        write(dir.path(), &format!("ROMs/nes/{path}"), &png(8, 8, [*shade, 0, 0]));
    }
    dir
}

fn open(vault: &Vault) -> Vec<Question> {
    vault.catalog.questions(QuestionState::Open).unwrap()
}

fn kinds(vault: &Vault, game: usize) -> Vec<(MediaType, bool)> {
    let mut kinds: Vec<_> =
        releases(vault)[game].media.iter().map(|m| (m.kind, m.is_main)).collect();
    kinds.sort();
    kinds
}

#[test]
fn the_end_of_a_name_says_what_a_picture_shows() {
    let dir = card(&[
        ("images/Orbit-image.png", 1),
        ("images/Orbit-thumb.png", 2),
        ("images/Orbit-MARQUEE.png", 3),
        ("images/Orbit-titleshot.png", 4),
        ("images/Orbit-fanart.png", 5),
        ("images/Orbit-bezel.png", 6),
    ]);
    write(dir.path(), "ROMs/nes/videos/Orbit-video.mp4", b"a film");
    write(dir.path(), "ROMs/nes/manuals/Orbit-manual.pdf", b"%PDF a manual");
    let (_dir, vault) = vault();
    assert_eq!(import(&vault, &read(dir.path())).questions, 0);
    use MediaType::*;
    let mut expected = vec![Screenshot, Cover, Logo, TitleScreen, Fanart, Bezel, Video, Manual];
    expected.sort();
    assert_eq!(kinds(&vault, 0), Vec::from_iter(expected.into_iter().map(|kind| (kind, true))));
}

#[test]
fn a_copy_under_such_a_name_is_neither_linked_twice_nor_asked_about() {
    // The same screenshot twice, and a second cover that differs.
    let dir = card(&[
        ("covers/Orbit.png", 1),
        ("screenshots/Orbit.png", 2),
        ("images/Orbit-image.png", 2),
        ("images/Orbit-box.png", 2),
        ("images/Orbit-thumb.png", 3),
    ]);
    let (_dir, vault) = vault();
    assert_eq!(import(&vault, &read(dir.path())).questions, 0);
    use MediaType::*;
    assert_eq!(kinds(&vault, 0), [(Cover, false), (Cover, true), (Screenshot, true)]);
    let game = &releases(&vault)[0];
    let main = game.media.iter().find(|m| m.kind == Cover && m.is_main).unwrap();
    let bytes = std::fs::read(vault.resolve(&main.file.path).unwrap()).unwrap();
    assert_eq!(bytes, png(8, 8, [1, 0, 0]), "the one in the folder of covers goes first");
}

#[test]
fn a_cover_that_lies_there_as_the_image_too_is_one_cover() {
    let dir = card(&[("images/Orbit-image.png", 1), ("images/Orbit-thumb.png", 1)]);
    // Without its list, as a plain folder.
    std::fs::remove_dir_all(dir.path().join("ES-DE")).unwrap();
    let (_dir, vault) = vault();
    assert_eq!(import(&vault, &read(dir.path())).questions, 0);
    assert_eq!(kinds(&vault, 0), [(MediaType::Cover, true)]);
}

#[test]
fn a_game_whose_own_name_ends_so_keeps_its_picture() {
    let dir = card(&[("images/Star-map.png", 1)]);
    write(dir.path(), "ROMs/nes/Star-map.nes", &rom::gb(2));
    let (_dir, vault) = vault();
    assert_eq!(import(&vault, &read(dir.path())).questions, 0);
    let star = releases(&vault).iter().position(|r| r.entry().unwrap().name == "Star-map.nes");
    assert_eq!(kinds(&vault, star.unwrap()), [(MediaType::Cover, true)]);
}

#[test]
fn a_picture_of_a_game_that_is_not_here_says_what_it_shows() {
    let dir = card(&[("images/Comet-marquee.png", 1)]);
    let (_dir, vault) = vault();
    assert_eq!(import_keeping(&vault, &read(dir.path())).questions, 1);
    let Proposal::Media(media) = &open(&vault)[0].proposal else { panic!("a picture") };
    assert_eq!(media.kind, MediaType::Logo);
    assert_eq!(certain(&vault).unwrap(), 0);
}

#[test]
fn names_say_the_game_and_the_kind() {
    use MediaType::*;
    let said = |path, kind| said_by_name(path, kind);
    assert_eq!(said("media/unmatched/covers/sf2-video.mp4", Video), ("sf2".into(), Video));
    assert_eq!(said("media/unmatched/covers/sf2-bezel (2).png", Cover), ("sf2".into(), Bezel));
    // A picture is no video, and an ending alone is a name.
    assert_eq!(said("a/sf2-video.png", Cover), ("sf2-video".into(), Cover));
    assert_eq!(said("a/-thumb.png", Cover), ("-thumb".into(), Cover));
    assert_eq!(said("a/Voyage (Japan).png", Cover), ("Voyage (Japan)".into(), Cover));
}

fn ask(vault: &Vault, name: &str, kind: MediaType) -> i64 {
    let path = format!("media/unmatched/covers/{name}");
    let file = listed_file(&vault.catalog, FileKind::Media, &path, 1);
    let question = NewQuestion {
        group: UNMATCHED.into(),
        subject: format!("{UNMATCHED}:{file}"),
        release: None,
        proposal: Proposal::Media(NewMedia::named(file, kind, name, None)),
    };
    vault.catalog.ask(&question).unwrap();
    file
}

#[test]
fn what_the_vault_can_tell_is_settled_at_once_and_undone_at_once() {
    let (_dir, vault) = vault();
    let add = |system: &str, name: &str| {
        let rom = listed_file(&vault.catalog, FileKind::Rom, &format!("roms/{system}/{name}"), 9);
        let entry = part(name, rom, Role::Entry);
        let new = crate::catalog::releases::NewRelease { parts: vec![entry], ..game(system, name) };
        vault.catalog.add_release(&new).unwrap()
    };
    let (fbneo, cps1) = (add("fbneo", "sf2.zip"), add("cps1", "SF2.zip"));
    let nes = add("nes", "orbit.nes");
    ask(&vault, "sf2-marquee.png", MediaType::Cover);
    ask(&vault, "sf2-video.mp4", MediaType::Video);
    let shown = ask(&vault, "whatever.png", MediaType::Cover);
    vault.catalog.add_media(nes, &NewMedia::named(shown, MediaType::Cover, "", None)).unwrap();
    // No arcade set, so the console stays unknown, and a set that isn't here.
    ask(&vault, "orbit-thumb.png", MediaType::Cover);
    ask(&vault, "kof94-thumb.png", MediaType::Cover);

    assert_eq!(certain(&vault).unwrap(), 3);
    assert_eq!(settle(&vault).unwrap(), 3);
    assert_eq!((certain(&vault).unwrap(), open(&vault).len()), (0, 2));
    let media = |id: i64| {
        let game = &vault.catalog.releases(&[id]).unwrap()[0];
        Vec::from_iter(game.media.iter().map(|m| (m.kind, m.is_main)))
    };
    let both = [(MediaType::Logo, true), (MediaType::Video, true)];
    for game in [fbneo, cps1] {
        let mut found = media(game);
        found.sort();
        assert_eq!(found, both);
    }
    assert_eq!(media(nes).len(), 1);

    let last = vault.catalog.last_change().unwrap().unwrap();
    assert_eq!(last.action, "answers");
    crate::manage::undo(&vault, last.id).unwrap();
    assert_eq!((open(&vault).len(), media(fbneo).len(), media(cps1).len()), (5, 0, 0));
}

#[test]
fn deleted_artwork_goes_to_the_bin_and_no_import_asks_about_it_again() {
    let dir = card(&[("images/Comet-image.png", 1), ("images/Comet-thumb.png", 2)]);
    write(dir.path(), "ROMs/nes/images/Tide-thumb.png", &png(9, 9, [3, 0, 0]));
    let (_dir, vault) = vault();
    import_keeping(&vault, &read(dir.path()));
    let asked = open(&vault);
    assert_eq!(asked.len(), 3);
    let file = |question: &Question| {
        let Proposal::Media(media) = &question.proposal else { panic!("a picture") };
        vault.catalog.files(&[media.file]).unwrap().pop()
    };
    // A game took one of them meanwhile, by another question or the person's hand.
    let kept = file(&asked[2]).unwrap();
    let orbit = releases(&vault)[0].id;
    let link = NewMedia::named(kept.id, MediaType::Cover, "", None);
    vault.catalog.add_media(orbit, &link).unwrap();
    let ids = Vec::from_iter(asked.iter().map(|question| question.id));
    let gone = Vec::from_iter(asked[..2].iter().map(|question| file(question).unwrap()));

    let preview = crate::manage::preview_artwork(&vault, &ids).unwrap();
    assert_eq!((preview.files, preview.shared_files), (2, 1));
    assert_eq!(preview.bytes, gone.iter().map(|file| file.size).sum::<u64>());
    crate::manage::remove_artwork(&vault, &ids).unwrap();
    assert!(open(&vault).is_empty() && vault.catalog.last_change().unwrap().is_none());
    assert!(gone.iter().all(|file| !vault.resolve(&file.path).unwrap().exists()));
    assert!(asked[..2].iter().all(|question| file(question).is_none()));
    assert!(vault.resolve(&kept.path).unwrap().is_file());

    // The source still has them, and one that is new.
    write(dir.path(), "ROMs/nes/images/Reef-thumb.png", &png(9, 9, [4, 0, 0]));
    assert_eq!(import_keeping(&vault, &read(dir.path())).questions, 1);
    assert_eq!(open(&vault).len(), 1);
    // With its game it comes in.
    write(dir.path(), "ROMs/nes/Comet.nes", &rom::gb(7));
    import(&vault, &read(dir.path()));
    let comet = releases(&vault).iter().position(|r| r.entry().unwrap().name == "Comet.nes");
    assert_eq!(kinds(&vault, comet.unwrap()).len(), 2);
}

#[test]
fn without_a_bin_no_artwork_is_deleted() {
    let dir = card(&[("images/Comet-thumb.png", 1)]);
    let (_dir, mut vault) = vault();
    import_keeping(&vault, &read(dir.path()));
    vault.bin = |_| Err(std::io::Error::other("no bin"));
    let asked = open(&vault);
    assert!(crate::manage::remove_artwork(&vault, &[asked[0].id]).is_err());
    assert_eq!(open(&vault), asked);
    let Proposal::Media(media) = &asked[0].proposal else { panic!("a picture") };
    let file = &vault.catalog.files(&[media.file]).unwrap()[0];
    assert!(vault.resolve(&file.path).unwrap().is_file());
}

#[test]
fn a_second_import_of_the_source_places_what_an_earlier_version_asked_about() {
    let dir = card(&[("images/Orbit-marquee.png", 1)]);
    let (_dir, vault) = vault();
    import(&vault, &read(dir.path()));
    // As 1.5.0 left it: the picture is in the vault, belongs to no game and is asked about.
    let link = releases(&vault)[0].media[0].clone();
    let catalog = rusqlite::Connection::open(vault.root().join("library.sqlite")).unwrap();
    catalog.execute("DELETE FROM media", []).unwrap();
    let question = NewQuestion {
        group: UNMATCHED.into(),
        subject: format!("{UNMATCHED}:{}", link.file.id),
        release: None,
        proposal: Proposal::Media(NewMedia::named(link.file.id, MediaType::Cover, "", None)),
    };
    vault.catalog.ask(&question).unwrap();
    import(&vault, &read(dir.path()));
    assert_eq!(kinds(&vault, 0), [(MediaType::Logo, true)]);
    assert!(open(&vault).is_empty(), "a game shows it now");
}

/// What the game of this console with this file has.
fn media_of(vault: &Vault, system: &str, file: &str) -> Vec<(MediaType, bool)> {
    let of = |r: &Release| r.system == system && r.entry().unwrap().name == file;
    let position = releases(vault).iter().position(of);
    kinds(vault, position.unwrap_or_else(|| panic!("no {system}/{file}")))
}

fn games(files: &[(&str, &[u8])]) -> TempDir {
    let dir = tempdir().unwrap();
    fixtures::tree(dir.path(), files);
    dir
}

#[test]
fn artwork_of_missing_games_is_one_choice_and_stays_out_unless_it_is_wanted() {
    let dir = card(&[("covers/Orbit.png", 1)]);
    for game in 0..40u8 {
        let path = format!("ROMs/nes/images/Lost {game}-thumb.png");
        write(dir.path(), &path, &png(8, 8, [game, 9, 9]));
    }
    let source = read(dir.path());
    let (_dir, vault) = vault();
    let plan = planned(&source, &Choices::default(), Some(&vault));
    assert_eq!((plan.unmatched.files, plan.media[0].files), (40, 1));
    assert!(plan.unmatched.bytes > 0 && plan.blockers.is_empty(), "nothing has to be answered");
    let wanted = planned(&source, &keeping(), Some(&vault));
    assert_eq!((wanted.unmatched, wanted.media[0].files), (plan.unmatched, 41));
    assert_eq!(wanted.needed_bytes, plan.needed_bytes + plan.unmatched.bytes);

    let report = import(&vault, &source);
    assert_eq!((report.questions, report.files_written, report.artwork_left_out), (0, 2, 40));
    assert!(!remembered(&source, &vault).unwrap().keep_unmatched);

    let report = import_keeping(&vault, &source);
    assert_eq!((report.questions, report.files_written, report.artwork_left_out), (40, 40, 0));
    // The next import starts with that answer, and the vault has all of it.
    let choices = remembered(&source, &vault).unwrap();
    assert!(choices.keep_unmatched);
    assert_eq!(planned(&source, &choices, Some(&vault)).unmatched.files, 0);
    // A part or media for games that are here bring none of it, so nothing is said.
    let media = Choices { no_new_games: true, ..Choices::default() };
    assert_eq!(planned(&source, &media, None).unmatched.files, 0);
}

#[test]
fn kept_artwork_is_linked_when_its_game_arrives_and_undo_lets_it_wait_again() {
    let dir = card(&[("images/Comet-thumb.png", 1), ("images/Comet-marquee.png", 2)]);
    let (_dir, vault) = vault();
    import_keeping(&vault, &read(dir.path()));
    let asked = open(&vault);
    assert_eq!(asked.len(), 2);
    // Ignored artwork was kept too.
    vault.catalog.answer(&[asked[1].id], QuestionState::Ignored).unwrap();

    // The same name on another console is another game.
    let other = games(&[("gb/Comet.gb", &rom::gb(5))]);
    assert_eq!(import(&vault, &read(other.path())).artwork_linked, 0);
    assert_eq!((media_of(&vault, "gb", "Comet.gb"), certain(&vault).unwrap()), (vec![], 0));

    let own = games(&[("nes/Comet.nes", &rom::gb(6))]);
    assert_eq!(import(&vault, &read(own.path())).artwork_linked, 2);
    use MediaType::*;
    assert_eq!(media_of(&vault, "nes", "Comet.nes"), [(Cover, true), (Logo, true)]);
    assert!(open(&vault).is_empty());
    assert!(vault.catalog.questions(QuestionState::Ignored).unwrap().is_empty());

    let seen = undo_preview(&vault).unwrap().unwrap();
    undo(&vault, &seen).unwrap();
    assert_eq!(open(&vault), asked[..1]);
    assert_eq!(vault.catalog.questions(QuestionState::Ignored).unwrap().len(), 1);
    for question in &asked {
        let Proposal::Media(media) = &question.proposal else { panic!("a picture") };
        let file = &vault.catalog.files(&[media.file]).unwrap()[0];
        assert!(vault.resolve(&file.path).unwrap().is_file());
    }
}

#[test]
fn artwork_without_a_console_is_linked_only_by_the_name_of_an_arcade_set() {
    let pictures = games(&[
        ("shelf/orbitk.png", &png(8, 8, [1, 0, 0])),
        ("shelf/Comet.png", &png(8, 8, [2, 0, 0])),
    ]);
    let roms = games(&[("nes/Reef.nes", &rom::gb(1))]);
    let (_dir, vault) = vault();
    import_keeping(&vault, &read_with(roms.path(), Some(pictures.path()), &[]));
    assert_eq!(open(&vault).len(), 2);

    let set = fixtures::zip(&[("a", b"a")]);
    let more = games(&[("arcade/orbitk.zip", &set), ("nes/Comet.nes", &rom::gb(2))]);
    assert_eq!(import(&vault, &read(more.path())).artwork_linked, 1);
    assert_eq!(media_of(&vault, "arcade", "orbitk.zip"), [(MediaType::Cover, true)]);
    assert!(media_of(&vault, "nes", "Comet.nes").is_empty());
    assert_eq!((open(&vault).len(), certain(&vault).unwrap()), (1, 0), "the person decides");
}

#[test]
fn artwork_finds_a_game_that_came_from_another_source_also_after_it_was_deleted() {
    let set = fixtures::zip(&[("a", b"a")]);
    let pictures = games(&[
        ("nes/Reef.nes", &rom::gb(1)),
        ("arcade/media/covers/orbitk.png", &png(8, 8, [1, 0, 0])),
        ("nes/media/covers/Comet.png", &png(8, 8, [2, 0, 0])),
    ]);
    let (_dir, vault) = vault();
    import_keeping(&vault, &read(pictures.path()));
    let ids = Vec::from_iter(open(&vault).iter().map(|question| question.id));
    assert_eq!(ids.len(), 2);
    crate::manage::remove_artwork(&vault, &ids).unwrap();
    let more = games(&[("arcade/orbitk.zip", &set), ("nes/Comet.nes", &rom::gb(2))]);
    import(&vault, &read(more.path()));
    assert!(media_of(&vault, "arcade", "orbitk.zip").is_empty());

    // Its own source again, without asking for artwork of missing games.
    let source = read(pictures.path());
    let plan = planned(&source, &Choices::default(), Some(&vault));
    assert_eq!((plan.unmatched.files, plan.media[0].files), (0, 2));
    let report = import(&vault, &source);
    assert_eq!((report.artwork_linked, report.questions, report.artwork_left_out), (2, 0, 0));
    assert_eq!(media_of(&vault, "arcade", "orbitk.zip"), [(MediaType::Cover, true)]);
    assert_eq!(media_of(&vault, "nes", "Comet.nes"), [(MediaType::Cover, true)]);

    let seen = undo_preview(&vault).unwrap().unwrap();
    assert_eq!(seen.games_changed, 2);
    undo(&vault, &seen).unwrap();
    assert!(media_of(&vault, "nes", "Comet.nes").is_empty());
}

#[test]
fn a_game_that_has_a_cover_gets_no_second_one_from_a_source_without_it() {
    let (_dir, vault) = vault();
    let first = games(&[
        ("nes/Comet.nes", &rom::gb(2)),
        ("nes/media/covers/Comet.png", &png(8, 8, [1, 0, 0])),
    ]);
    import(&vault, &read(first.path()));
    let second = games(&[
        ("nes/Reef.nes", &rom::gb(1)),
        ("nes/media/covers/Comet.png", &png(8, 8, [2, 0, 0])),
        ("nes/media/screenshots/Comet.png", &png(8, 8, [3, 0, 0])),
    ]);
    let report = import_keeping(&vault, &read(second.path()));
    assert_eq!((report.artwork_linked, report.questions, report.files_written), (1, 0, 2));
    use MediaType::*;
    assert_eq!(media_of(&vault, "nes", "Comet.nes"), [(Cover, true), (Screenshot, true)]);
    // Beside the main one when the person wants all.
    let all = Choices {
        overwrite: Overwrite { all: Rule::Overwrite, ..Overwrite::default() },
        ..keeping()
    };
    let both = [(Cover, false), (Cover, true), (Screenshot, true)];
    start(&vault, &read(second.path()), &all, &()).unwrap();
    assert_eq!(media_of(&vault, "nes", "Comet.nes"), both);
    // One that the person removed from the game stays out, and isn't asked about.
    let comet = releases(&vault).into_iter().find(|r| r.entry().unwrap().name == "Comet.nes");
    let other = comet.unwrap().media.into_iter().find(|m| !m.is_main).unwrap();
    vault.catalog.remove_media(other.id).unwrap();
    assert_eq!(start(&vault, &read(second.path()), &all, &()).unwrap().questions, 0);
    assert_eq!(media_of(&vault, "nes", "Comet.nes"), both[1..]);
}
