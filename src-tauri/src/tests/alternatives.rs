//! Choosing and removing a game's alternatives through the commands.

use super::*;
use crate::alternatives::*;
use crate::details::{add_media, game_details, set_main_media};
use crate::library::{library_summary, list_games, set_favorite, undo_change};
use crate::tests::shapes::check;
use engine::catalog::alternatives::Among;
use engine::catalog::releases::NewMedia;
use engine::import::enrich::Kind;
use engine::vault::Vault;
use formats::model::{Field, MediaType};

fn orbit(desk: &Desk) -> i64 {
    let query = GameQuery { text: "Orbit".into(), ..every_game() };
    list_games(&desk.app, query, 0, 1).unwrap().rows[0].id
}

#[test]
fn a_cover_is_chosen_and_removed_and_undo_brings_it_back() {
    let desk = Desk::with_games();
    let (app, orbit) = (&desk.app, orbit(&desk));
    let details = game_details(app, orbit).unwrap();
    let shot = details.media.iter().find(|m| m.kind == MediaType::Screenshot).unwrap();
    set_main_media(app, shot.id, MediaType::Cover).unwrap();
    let cover = Kind::Media(MediaType::Cover);
    let all = alternatives(app, orbit, cover).unwrap();
    check("Alternative", &all[0]);
    let current: Vec<(bool, bool)> = all.iter().map(|a| (a.current, a.chosen)).collect();
    assert_eq!(current, [(true, true), (false, false)], "the one in use first");
    let card = all[1].clone();
    assert_eq!(card.size, Some([600, 800]));
    assert!(card.source.is_some() && !card.made_smaller);

    let first = card.pick.clone();
    let chosen = choose_alternative(app, orbit, cover, first.clone()).unwrap();
    check("Chosen", &chosen);
    let all = &chosen.alternatives;
    assert!(all.iter().any(|a| a.pick == first && a.current && a.chosen));
    let removed = remove_alternative(app, orbit, cover, first.clone()).unwrap();
    assert_eq!(removed.alternatives.len(), 1);
    assert!(removed.alternatives[0].current, "the other one is in use");
    assert!(undo_change(app).is_err(), "the library's Undo leaves it to this screen");
    let (earlier, removal) = (chosen.change.unwrap(), removed.change.unwrap());
    assert!(undo_alternative(app, earlier).is_err(), "only the last choice is undone");
    set_favorite(app, vec![orbit], true).unwrap();
    undo_alternative(app, removal).unwrap();
    let back = alternatives(app, orbit, cover).unwrap();
    let file = back.iter().find(|a| a.current).map(|a| a.file_id);
    assert_eq!(file, Some(card.file_id), "back in use");

    let genre = Kind::Detail(Field::Genre);
    assert!(remove_alternative(app, orbit, genre, first).is_err(), "a picture is no value");
}

#[test]
fn choosing_for_ticked_games_counts_first_and_leaves_the_persons_own_choice() {
    let desk = Desk::with_games();
    let (app, orbit) = (&desk.app, orbit(&desk));
    let cover = Kind::Media(MediaType::Cover);
    let options = choice_options(app, vec![orbit], cover).unwrap();
    check("ChoiceOption", &options[0]);
    let Among::Source(source) = options[0].among else { panic!("{options:?}") };
    let counts = preview_choice(app, vec![orbit], cover, Among::Source(source)).unwrap();
    check("ChoiceCounts", &counts);
    check("ChoiceGame", &ChoiceGame { id: orbit, title: "Orbit".into() });
    assert_eq!((counts.changes.len(), counts.already, counts.own), (0, 1, 0));

    // A cover that the person added and chose.
    let own = desk.path("own.png");
    std::fs::write(&own, png(300, 400, [7, 7, 7])).unwrap();
    let media = add_media(app, orbit, MediaType::Cover, own).unwrap().media;
    let added = media.iter().find(|m| m.kind == MediaType::Cover && m.source.is_none()).unwrap();
    set_main_media(app, added.id, MediaType::Cover).unwrap();
    let counts = preview_choice(app, vec![orbit], cover, Among::Source(source)).unwrap();
    assert_eq!((counts.changes.len(), counts.already, counts.own), (0, 0, 1));
    apply_choice(app, vec![orbit], cover, Among::Source(source)).unwrap();
    let all = alternatives(app, orbit, cover).unwrap();
    assert_eq!(all[0].source, None, "the person's own choice stays");
    assert!(library_summary(app).unwrap().last_change.is_none(), "nothing changed");
    let detail = Kind::Detail(Field::Genre);
    assert!(preview_choice(app, vec![orbit], detail, Among::Region("Europe".into())).is_err());
}

#[test]
fn a_choice_for_ticked_games_is_undone_by_the_librarys_undo() {
    let desk = Desk::with_games();
    let (app, orbit) = (&desk.app, orbit(&desk));
    // A second cover, of another region.
    let shot = game_details(app, orbit).unwrap().media;
    let shot = shot.iter().find(|m| m.kind == MediaType::Screenshot).unwrap().file_id;
    let second = NewMedia {
        file: shot,
        kind: MediaType::Cover,
        region: Some("Japan".into()),
        language: None,
        disc: None,
        source: None,
        smaller: false,
    };
    app.read(|vault| Ok(vault.catalog.add_media(orbit, &second)?)).unwrap();
    let cover = Kind::Media(MediaType::Cover);
    let covers = || alternatives(app, orbit, cover).unwrap();
    let in_use = || covers().into_iter().find(|a| a.current).unwrap().file_id;
    let before = in_use();

    apply_choice(app, vec![orbit], cover, Among::Region("Japan".into())).unwrap();
    assert_ne!(in_use(), before);
    let last = library_summary(app).unwrap().last_change.unwrap();
    assert_eq!((last.action, last.games), ("choices", 1));
    undo_change(app).unwrap();
    assert_eq!(in_use(), before);
    assert!(library_summary(app).unwrap().last_change.is_none());
}

/// D-119: as the app or its vault closes, never as a vault opens.
#[test]
fn a_removed_picture_goes_to_the_bin_as_the_vault_closes() {
    let desk = Desk::with_games();
    let (app, orbit) = (&desk.app, orbit(&desk));
    let cover = Kind::Media(MediaType::Cover);
    let remove_one = |seed: u8| -> (PathBuf, i64) {
        let picture = desk.path(&format!("own{seed}.png"));
        std::fs::write(&picture, png(300, 400, [seed, 7, 7])).unwrap();
        add_media(app, orbit, MediaType::Cover, picture).unwrap();
        let added = alternatives(app, orbit, cover).unwrap().pop().unwrap();
        let file = app.read(|vault| {
            let game = vault.catalog.releases(&[orbit])?.remove(0);
            let media = game.media.iter().find(|m| Some(m.file.id) == added.file_id).unwrap();
            Ok(vault.resolve(&media.file.path)?)
        });
        let removed = remove_alternative(app, orbit, cover, added.pick).unwrap();
        (file.unwrap(), removed.change.unwrap())
    };
    let open = || {
        let mut vault = Vault::open(&desk.path("vault")).unwrap();
        vault.bin = fixtures::bin;
        crate::vault::show(app, &desk.path("vault"), Ok(vault)).unwrap();
    };
    app.close_vault();
    open();

    let (file, _) = remove_one(1);
    assert!(file.is_file(), "it stays while the app is open");
    app.shut_down();
    assert!(!file.exists(), "in the bin as the app closes");

    open();
    let (file, change) = remove_one(2);
    // Its drive was away, or the app ended without closing.
    app.close_vault();
    open();
    assert!(file.is_file());
    undo_alternative(app, change).unwrap();
    let left = alternatives(app, orbit, cover).unwrap().len();

    let (file, _) = remove_one(3);
    crate::vault::create_vault(app, desk.path("another")).unwrap();
    assert!(!file.exists(), "in the bin as another vault opens");
    app.close_vault();
    open();
    assert_eq!(alternatives(app, orbit, cover).unwrap().len(), left);
    assert_eq!(app.read(|vault| Ok(vault.catalog.changes()?)).unwrap(), []);
}

/// A backup from while a removal could be undone, restored after its Undo: the catalog that it
/// replaces uses the picture, and restoring that one again must find it.
#[test]
fn a_restored_backup_takes_no_picture_from_the_catalog_that_it_replaces() {
    let desk = Desk::with_games();
    let (app, orbit) = (&desk.app, orbit(&desk));
    let cover = Kind::Media(MediaType::Cover);
    let picture = desk.path("own.png");
    std::fs::write(&picture, png(300, 400, [1, 7, 7])).unwrap();
    add_media(app, orbit, MediaType::Cover, picture).unwrap();
    let added = alternatives(app, orbit, cover).unwrap().pop().unwrap();
    let files = || {
        let folder = app.read(|vault| Ok(vault.resolve("media/gba/covers")?)).unwrap();
        std::fs::read_dir(folder).unwrap().count()
    };
    let before = files();
    let removed = remove_alternative(app, orbit, cover, added.pick).unwrap();
    let taken = app.read(|vault| Ok(engine::backup::take(vault)?)).unwrap();
    undo_alternative(app, removed.change.unwrap()).unwrap();

    app.close_vault();
    // Never the computer's real bin.
    let mut vault = engine::backup::restore(&desk.path("vault"), &taken).unwrap();
    vault.bin = fixtures::bin;
    crate::vault::show(app, &desk.path("vault"), Ok(vault)).unwrap();
    assert_eq!(app.read(|vault| Ok(vault.catalog.changes()?)).unwrap(), [], "no Undo is left");
    app.shut_down();
    crate::vault::open_vault(app, desk.path("vault")).unwrap();
    assert_eq!(files(), before);
}

#[test]
fn a_detail_with_more_than_one_value_is_counted() {
    let desk = Desk::with_games();
    let (app, orbit) = (&desk.app, orbit(&desk));
    assert_eq!(value_counts(app, orbit).unwrap().get(&Field::Genre), None);
    let genre = Kind::Detail(Field::Genre);
    for own in ["Space", "Sport"] {
        let own = Pick::Value(own.into());
        assert!(choose_alternative(app, orbit, genre, own).unwrap().change.is_some());
    }
    assert_eq!(value_counts(app, orbit).unwrap().get(&Field::Genre), Some(&2));
}
