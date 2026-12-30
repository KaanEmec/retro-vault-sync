use super::*;
use crate::catalog::edits::Edit;
use crate::catalog::questions::{Proposal, Question, QuestionState};
use crate::drive::Volume;
use crate::testing::vault;
use fixtures::{rom, tree, write};
use formats::model::Field;
use std::fs;
use tempfile::tempdir;

fn open_questions(vault: &Vault) -> Vec<Question> {
    vault.catalog.questions(QuestionState::Open).unwrap()
}

fn change_list(root: &Path, from: &str, to: &str) {
    let list = root.join("ES-DE/gamelists/psx/gamelist.xml");
    let text = fs::read_to_string(&list).unwrap();
    assert!(text.contains(from));
    fs::write(&list, text.replace(from, to)).unwrap();
}

#[test]
fn a_second_import_adds_nothing() {
    let dir = tempdir().unwrap();
    let (_vault_dir, vault) = vault();
    import(&vault, &layout_a(dir.path()));
    let files = vault.catalog.file_count().unwrap();

    let report = import(&vault, &read_a(dir.path()));
    assert_eq!((report.games_added, report.games_existing), (0, 1));
    assert_eq!((report.files_written, report.files_identical), (0, 8));
    assert_eq!(report.questions, 0);
    assert_eq!((releases(&vault).len(), vault.catalog.file_count().unwrap()), (1, files));
}

#[test]
fn an_edited_title_stays_and_the_new_one_becomes_a_question() {
    let dir = tempdir().unwrap();
    let (_vault_dir, vault) = vault();
    import(&vault, &layout_a(dir.path()));
    let id = releases(&vault)[0].id;
    vault.catalog.edit(&[id], Field::Title, &Edit::Set("My Voyage".into())).unwrap();
    change_list(dir.path(), "Voyage &amp; Tide", "Voyage: Remastered");
    change_list(dir.path(), "<rating>0.8<", "<rating>0.9<");

    let source = read_a(dir.path());
    // Fill gaps keeps both (D-50), so the rating gets a rule of its own.
    let mut choices = asking();
    choices.overwrite.details.insert(Field::Rating, Rule::Overwrite);
    let plan = planned(&source, &choices, Some(&vault));
    assert_eq!((plan.new_games, plan.changed_games), (0, 1));
    assert!(plan.blockers.is_empty(), "there is something to bring in");
    let report = start(&vault, &source, &choices, &()).unwrap();
    assert_eq!(report.questions, 1);

    let game = &releases(&vault)[0];
    assert_eq!(game.title(), "My Voyage");
    assert_eq!(game.shown(Field::Rating), Some("0.9"), "nobody edited the rating");
    let questions = open_questions(&vault);
    let Proposal::Field { field, value, .. } = &questions[0].proposal else { panic!() };
    assert_eq!((*field, value.as_str()), (Field::Title, "Voyage: Remastered"));

    vault.catalog.answer(&[questions[0].id], QuestionState::Accepted).unwrap();
    assert_eq!(releases(&vault)[0].title(), "Voyage: Remastered");
}

/// Thirty-eight games whose covers were replaced in the source.
#[test]
fn a_group_of_covers_is_accepted_and_undone_at_once() {
    let dir = tempdir().unwrap();
    let cover = |game: u8, colour| fixtures::png(8, 8, [game, colour, 0]);
    for game in 0..38 {
        write(dir.path(), &format!("nes/Game {game}.nes"), &rom::nes(game.into()));
        write(dir.path(), &format!("nes/covers/Game {game}.png"), &cover(game, 1));
    }
    let (_vault_dir, vault) = vault();
    assert_eq!(import(&vault, &read(dir.path())).games_added, 38);
    for game in 0..38 {
        write(dir.path(), &format!("nes/covers/Game {game}.png"), &cover(game, 2));
    }
    let report = import_asking(&vault, &read(dir.path()));
    assert_eq!((report.questions, report.games_added, report.files_written), (38, 0, 38));

    let questions = open_questions(&vault);
    assert!(questions.iter().all(|question| question.group == questions[0].group));
    let main = |vault: &Vault| -> Vec<i64> {
        let main = |game: &Release| game.media.iter().find(|m| m.is_main).unwrap().file.id;
        releases(vault).iter().map(main).collect()
    };
    let before = main(&vault);
    let ids: Vec<i64> = questions.iter().map(|question| question.id).collect();
    vault.catalog.answer(&ids, QuestionState::Accepted).unwrap();
    assert!(main(&vault).iter().zip(&before).all(|(now, old)| now != old));

    let change = vault.catalog.last_change().unwrap().unwrap();
    vault.catalog.undo(change.id).unwrap();
    assert_eq!((open_questions(&vault).len(), main(&vault)), (38, before));
}

#[test]
fn a_rejected_cover_is_never_suggested_again() {
    let dir = tempdir().unwrap();
    let (_vault_dir, vault) = vault();
    import(&vault, &layout_a(dir.path()));
    let other = fixtures::png(9, 9, [9, 9, 9]);
    write(dir.path(), "ES-DE/downloaded_media/psx/covers/Sea/Voyage.png", &other);
    assert_eq!(import_asking(&vault, &read_a(dir.path())).questions, 1);
    vault.catalog.answer(&[open_questions(&vault)[0].id], QuestionState::Rejected).unwrap();

    let files = vault.catalog.file_count().unwrap();
    let third = import_asking(&vault, &read_a(dir.path()));
    assert_eq!((third.questions, third.files_written), (0, 0));
    assert!(open_questions(&vault).is_empty());
    assert_eq!(vault.catalog.file_count().unwrap(), files);
}

#[test]
fn the_same_game_from_another_place_is_recognised_by_its_bytes() {
    let (first, second) = (tempdir().unwrap(), tempdir().unwrap());
    write(first.path(), "gb/Orbit.gb", &rom::gb(1));
    write(second.path(), "Game Boy/orbit (World).gb", &rom::gb(1));
    let (_vault_dir, vault) = vault();
    import(&vault, &read(first.path()));
    let report = import(&vault, &read(second.path()));
    assert_eq!((report.games_added, report.games_existing), (0, 1));
    assert_eq!(titles(&vault), ["Orbit"]);
}

#[test]
fn a_game_whose_playlist_was_rewritten_for_a_device_is_recognised_by_its_discs() {
    let (first, second) = (tempdir().unwrap(), tempdir().unwrap());
    let disc = |number| fixtures::bytes(number, 40_000);
    let discs = |folder: &str| {
        [1, 2].map(|number| (format!("psx/{folder}Voyage (Disc {number}).chd"), disc(number)))
    };
    for (path, bytes) in discs("") {
        write(first.path(), &path, &bytes);
    }
    write(first.path(), "psx/Voyage.m3u", b"Voyage (Disc 1).chd\nVoyage (Disc 2).chd\n");
    for (path, bytes) in discs("Voyage/") {
        write(second.path(), &path, &bytes);
    }
    let there = b"Voyage/Voyage (Disc 1).chd\nVoyage/Voyage (Disc 2).chd\n";
    write(second.path(), "psx/Voyage.m3u", there);
    let (_vault_dir, vault) = vault();
    import(&vault, &read(first.path()));
    let before = releases(&vault);

    let source = read(second.path());
    assert_eq!(planned(&source, &Choices::default(), Some(&vault)).new_games, 0);
    let report = import(&vault, &source);
    assert_eq!((report.games_added, report.games_existing, report.files_written), (0, 1, 0));
    assert_eq!(releases(&vault)[0].parts, before[0].parts, "the vault keeps its own playlist");
}

#[test]
fn games_with_one_title_and_other_bytes_stay_apart() {
    let dir = tempdir().unwrap();
    write(dir.path(), "gb/Orbit.gb", &rom::gb(1));
    let (_vault_dir, vault) = vault();
    import(&vault, &read(dir.path()));
    // Another edition under the very same name.
    write(dir.path(), "gb/Orbit.gb", &fixtures::bytes(4, 40_000));
    let report = import(&vault, &read(dir.path()));
    assert_eq!(report.games_added, 1);
    let games = releases(&vault);
    assert_eq!(titles(&vault), ["Orbit", "Orbit"]);
    let old = games[0].parts[0].file.as_ref().unwrap();
    assert_eq!(fs::read(vault.resolve(&old.path).unwrap()).unwrap(), rom::gb(1));
}

#[test]
fn a_disc_that_was_missing_completes_its_game() {
    let dir = tempdir().unwrap();
    fixtures::layout_a(dir.path());
    let disc = dir.path().join("ROMs/psx/Sea/D2/Night.bin");
    let bytes = fs::read(&disc).unwrap();
    fs::remove_file(&disc).unwrap();
    let (_vault_dir, vault) = vault();
    import(&vault, &read_a(dir.path()));
    assert_eq!(vault.catalog.problems().unwrap().len(), 1);

    fs::write(&disc, bytes).unwrap();
    let report = import(&vault, &read_a(dir.path()));
    assert_eq!((report.games_added, report.files_written), (0, 1));
    assert!(vault.catalog.problems().unwrap().is_empty());
}

#[test]
fn a_missing_kind_of_artwork_is_added_without_a_question() {
    let dir = tempdir().unwrap();
    write(dir.path(), "gb/Orbit.gb", &rom::gb(1));
    let (_vault_dir, vault) = vault();
    import(&vault, &read(dir.path()));
    write(dir.path(), "gb/covers/Orbit.png", &fixtures::cover());
    let source = read(dir.path());
    assert!(planned(&source, &Choices::default(), Some(&vault)).blockers.is_empty());
    let report = import(&vault, &source);
    assert_eq!((report.questions, report.files_written), (0, 1));
    assert_eq!(releases(&vault)[0].media.len(), 1);
}

#[test]
fn counters_that_go_up_by_playing_are_no_question() {
    let (first, second) = (tempdir().unwrap(), tempdir().unwrap());
    let list = |plays: &str| {
        format!(
            "<gameList><game><path>./Orbit.sfc</path><name>Orbit</name>\
             <playcount>{plays}</playcount></game></gameList>"
        )
    };
    let (_vault_dir, vault) = vault();
    for (dir, plays) in [(&first, "3"), (&second, "8")] {
        tree(
            dir.path(),
            &[
                ("system/batocera.conf", b"system.language=en_US\n"),
                ("roms/snes/Orbit.sfc", &rom::snes(1, false)),
                ("roms/snes/gamelist.xml", list(plays).as_bytes()),
            ],
        );
        assert_eq!(import(&vault, &read(dir.path())).questions, 0);
    }
    assert_eq!(releases(&vault)[0].shown(Field::PlayCount), Some("3"));
}

#[test]
fn a_converted_value_keeps_the_text_of_its_source() {
    let dir = tempdir().unwrap();
    fixtures::layout_a(dir.path());
    change_list(dir.path(), "<rating>0.8<", "<rating>0.800000<");
    let (_vault_dir, vault) = vault();
    import(&vault, &read_a(dir.path()));
    let rating = |vault: &Vault| releases(vault)[0].fields[&Field::Rating].clone();
    assert_eq!(rating(&vault).imported.as_deref(), Some("0.8"));
    assert_eq!(rating(&vault).raw.as_deref(), Some("0.800000"));
    let title = &releases(&vault)[0].fields[&Field::Title];
    assert_eq!(title.raw, None, "nothing was converted");

    change_list(dir.path(), "<rating>0.800000<", "<rating>0.90<");
    let mut choices = Choices::default();
    choices.overwrite.details.insert(Field::Rating, Rule::Overwrite);
    start(&vault, &read_a(dir.path()), &choices, &()).unwrap();
    assert_eq!(rating(&vault).raw.as_deref(), Some("0.90"));

    // Also when the person decides about it.
    let id = releases(&vault)[0].id;
    vault.catalog.edit(&[id], Field::Rating, &Edit::Set("0.5".into())).unwrap();
    change_list(dir.path(), "<rating>0.90<", "<rating>0.70<");
    import_asking(&vault, &read_a(dir.path()));
    let question = &open_questions(&vault)[0];
    vault.catalog.answer(&[question.id], QuestionState::Accepted).unwrap();
    assert_eq!(rating(&vault).raw.as_deref(), Some("0.70"));
}

#[test]
fn two_cards_at_one_path_are_two_sources() {
    let dir = tempdir().unwrap();
    let list = |title: &str| {
        format!("<gameList><game><path>./Orbit.gba</path><name>{title}</name></game></gameList>")
    };
    let card = |id: &str, title: &str| {
        write(dir.path(), "ROMs/gba/Orbit.gba", &fixtures::bytes(1, 5000));
        write(dir.path(), "ES-DE/gamelists/gba/gamelist.xml", list(title).as_bytes());
        let mut source = read(dir.path());
        source.volume = Volume { id: id.into(), mount: dir.path().into() };
        source
    };
    let (_vault_dir, vault) = vault();
    import(&vault, &card("A", "Orbit, the Long Way"));
    let report = import_asking(&vault, &card("B", "orbit_v2"));
    assert_eq!((report.games_added, report.questions), (0, 1));
    assert_eq!(titles(&vault), ["Orbit, the Long Way"]);
    // The first card again, with a title that was changed on it: Fill gaps keeps the vault's.
    let report = import(&vault, &card("A", "Orbit, the Short Way"));
    assert_eq!((report.games_added, report.questions), (0, 0));
    assert_eq!(titles(&vault), ["Orbit, the Long Way"]);
}
