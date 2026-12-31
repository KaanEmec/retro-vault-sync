use super::*;
use crate::game_lists::{
    accept_list_offer, add_to_game_list, decline_list_offer, delete_game_list, game_list_games,
    list_offers, move_in_game_list, new_game_list, remove_from_game_list, rename_game_list,
};
use crate::library::{change_tags, game_ids, library_summary, set_favorite};
use fixtures::tree;

fn titles(desk: &Desk, list: i64) -> Vec<String> {
    let page = game_list_games(&desk.app, list, 0, 100).unwrap();
    page.rows.into_iter().map(|row| row.title).collect()
}

#[test]
fn a_list_by_hand_keeps_its_order_and_its_games_once_and_leaves_them_when_deleted() {
    let desk = Desk::with_games();
    let app = &desk.app;
    let games = game_ids(app, every_game()).unwrap();
    change_tags(app, games.clone(), vec!["Travel".into()], Vec::new()).unwrap();
    let list = new_game_list(app, "Weekend".into(), None, vec![games[2], games[0]]).unwrap();
    add_to_game_list(app, list, vec![games[0], games[1]]).unwrap();
    let all = titles(&desk, list);
    assert_eq!(all.len(), 3);
    let page = game_list_games(app, list, 1, 1).unwrap();
    assert_eq!((page.total, page.rows[0].title.as_str()), (3, all[1].as_str()));

    // Moved and removed by hand. A move sends no news, so the window loads nothing again.
    let heard = desk.events("library-changed").len();
    move_in_game_list(app, list, games[0], 0).unwrap();
    assert_eq!(desk.events("library-changed").len(), heard);
    remove_from_game_list(app, list, vec![games[0]]).unwrap();
    move_in_game_list(app, list, games[1], 0).unwrap();
    let summary = library_summary(app).unwrap();
    assert_eq!(summary.game_lists[0].games, Some(2));
    assert_eq!(titles(&desk, list), [all[2].clone(), all[0].clone()]);

    rename_game_list(app, list, "Holiday".into()).unwrap();
    let taken = new_game_list(app, "holiday".into(), None, Vec::new()).unwrap_err();
    assert_eq!(taken.kind, "refused");
    delete_game_list(app, list).unwrap();
    let summary = library_summary(app).unwrap();
    assert!(summary.game_lists.is_empty());
    assert_eq!((summary.games, summary.tags[0].games), (3, 3));
}

#[test]
fn a_list_by_rule_finds_its_games_in_title_order() {
    let desk = Desk::with_games();
    let app = &desk.app;
    let rule = GameQuery { favorites: true, ..every_game() };
    let list = new_game_list(app, "Best".into(), Some(rule), Vec::new()).unwrap();
    let before = titles(&desk, list);
    set_favorite(app, game_ids(app, every_game()).unwrap(), true).unwrap();
    let after = titles(&desk, list);
    assert_eq!(after.len(), before.len() + 2);
    assert!(after.is_sorted(), "{after:?}");
    let summary = library_summary(app).unwrap();
    let best = &summary.game_lists[0];
    assert_eq!((best.games, best.rule.as_ref().unwrap().favorites), (None, true));
    // A rule names no single games, and a list by rule takes no games by hand.
    let both = new_game_list(app, "Both".into(), Some(every_game()), vec![1]).unwrap_err();
    assert_eq!(both.kind, "refused");
    let import = GameQuery { import_id: Some(1), ..every_game() };
    assert!(new_game_list(app, "Last".into(), Some(import), Vec::new()).is_err());
    assert!(add_to_game_list(app, list, vec![1]).is_err());
}

#[test]
fn a_collection_of_an_imported_source_is_offered_and_becomes_a_list_after_a_yes() {
    let desk = Desk::new();
    library(&desk.path("source"));
    let lines =
        "%ROMPATH%/gba/Orbit (USA).gba\n%ROMPATH%/psx/Sea/Voyage.m3u\n%ROMPATH%/gba/Gone.gba\n";
    tree(&desk.path("source"), &[("ES-DE/collections/custom-Trip.cfg", lines.as_bytes())]);
    tree(&desk.path("source"), &[("ES-DE/collections/custom-Spare.cfg", lines.as_bytes())]);
    desk.import("source", Some("vault"));
    let offers = list_offers(&desk.app).unwrap();
    assert_eq!(offers.len(), 2, "{offers:?}");
    let trip = offers.iter().find(|offer| offer.name == "Trip").unwrap();
    assert!(trip.source.ends_with("· ES-DE"), "{}", trip.source);
    assert_eq!(trip.games.len(), 2);
    assert_eq!(trip.unresolved.len(), 1, "{:?}", trip.unresolved);

    let list = accept_list_offer(&desk.app, trip.source_id, "Trip".into(), "Road trip".into());
    let titles = titles(&desk, list.unwrap());
    assert_eq!(titles, trip.games.iter().map(|game| game.title.clone()).collect::<Vec<_>>());
    decline_list_offer(&desk.app, trip.source_id, "Spare".into()).unwrap();
    assert!(list_offers(&desk.app).unwrap().is_empty());
}
