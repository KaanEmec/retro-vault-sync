//! Choosing and removing a game's alternatives through the commands.

use super::*;
use crate::alternatives::*;
use crate::details::{add_media, game_details, set_main_media};
use crate::library::{list_games, undo_change};
use crate::tests::shapes::check;
use engine::catalog::alternatives::Among;
use engine::import::enrich::Kind;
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
    let (earlier, last) = (chosen.change.unwrap(), removed.change.unwrap());
    assert!(undo_alternative(app, earlier).is_err(), "only the last change is undone");
    undo_alternative(app, last).unwrap();
    let back = alternatives(app, orbit, cover).unwrap();
    let file = back.iter().find(|a| a.current).map(|a| a.file_id);
    assert_eq!(file, Some(card.file_id), "back in use, under a new id");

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
    let counts = apply_choice(app, vec![orbit], cover, Among::Source(source)).unwrap();
    assert_eq!((counts.changes.len(), counts.already, counts.own), (0, 0, 1));
    let all = alternatives(app, orbit, cover).unwrap();
    assert_eq!(all[0].source, None, "the person's own choice stays");
    assert_eq!(counts.change, None, "nothing changed");
    let detail = Kind::Detail(Field::Genre);
    assert!(preview_choice(app, vec![orbit], detail, Among::Region("Europe".into())).is_err());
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
