use super::*;
use crate::database::{add_database_file, read_database_file};
use crate::details::{DetailChanges, game_details, save_details};
use crate::find::{
    FoundChoice, LookupRequest, LookupStatus, answer_online_source, choose_found, continue_lookup,
    lookup_results, lookup_setup, lookup_status, online_sources, start_lookup, undo_lookup,
};
use crate::library::list_games;
use engine::catalog::lookups::LookupState;
use formats::model::{Field, MediaType};
use std::collections::{BTreeMap, HashMap};
use std::fs;

/// The small library with a database that knows Kite by its content, and Kite's id.
fn with_database() -> (Desk, i64) {
    let desk = Desk::with_games();
    fs::write(desk.path("gba.dat"), super::database::kite_list("\tusers 2\n")).unwrap();
    read_database_file(&desk.app, desk.path("gba.dat")).unwrap();
    let looked = || desk.events("library-changed").len();
    let before = looked();
    add_database_file(&desk.app, BTreeMap::new()).unwrap();
    desk.wait(|| looked() > before);
    let query = GameQuery { text: "Kite".into(), ..every_game() };
    let kite = list_games(&desk.app, query, 0, 1).unwrap().rows[0].id;
    (desk, kite)
}

/// Waits until the work in the background ended, and with it the lookup.
fn ended(desk: &Desk) -> LookupStatus {
    desk.wait(|| !desk.app.looking.is_running());
    let status = lookup_status(&desk.app).unwrap().unwrap();
    assert_eq!(status.state, "finished", "{status:?}");
    status
}

fn title(desk: &Desk, game: i64) -> Option<String> {
    let details = game_details(&desk.app, game).unwrap();
    details.fields.into_iter().find(|value| value.field == Field::Title).unwrap().value
}

#[test]
fn a_lookup_without_the_site_fills_details_and_an_edited_title_changes_only_when_chosen() {
    let (desk, kite) = with_database();
    let set = HashMap::from([(Field::Title, Some("Kite DX".to_string()))]);
    save_details(&desk.app, kite, DetailChanges { set, revert: Vec::new() }).unwrap();

    let setup = lookup_setup(&desk.app, vec![kite]).unwrap();
    super::shapes::check("LookupSetup", &setup);
    super::shapes::check("SetupGame", &setup.games[0]);
    super::shapes::check("OnlineSource", &setup.sites[0]);
    assert!(setup.databases);
    assert_eq!(setup.sites[0].allowed, None);
    assert!(setup.games[0].lacks.contains(&"details".to_string()), "{setup:?}");

    // "Not now": the site stays out, also when covers are asked for, and only Settings asks again.
    answer_online_source(&desk.app, "libretro-thumbnails".into(), false).unwrap();
    assert_eq!(online_sources(&desk.app).unwrap()[0].allowed, Some(false));
    let request = LookupRequest {
        games: vec![kite],
        kinds: vec![MediaType::Cover],
        details: true,
        scope: "one".into(),
    };
    start_lookup(&desk.app, request).unwrap();
    let status = ended(&desk);
    super::shapes::check("LookupStatus", &status);
    super::shapes::check("SiteProgress", &status.sites[0]);
    let sites: Vec<_> = status.sites.iter().map(|site| site.id).collect();
    assert_eq!(sites, ["databases"]);
    assert_eq!((status.same_file, status.sites[0].asked), (1, 1));

    let found = lookup_results(&desk.app).unwrap();
    super::shapes::check("FoundGame", &found[0]);
    assert_eq!((found[0].id, found[0].verdict), (kite, "same_file"));
    let value = |field| found[0].fields.iter().find(|value| value.field == field).unwrap();
    super::shapes::check("FoundValue", value(Field::Genre));
    assert!(value(Field::Genre).gap && value(Field::Genre).taken);
    let offered = value(Field::Title);
    assert_eq!((offered.mine.as_deref(), offered.found.as_str()), (Some("Kite DX"), "Kite"));
    assert!(offered.edited && !offered.taken);
    assert_eq!(title(&desk, kite).as_deref(), Some("Kite DX"));

    let take = |take| FoundChoice::Field { field: Field::Title, take };
    choose_found(&desk.app, kite, take(true)).unwrap();
    assert_eq!(title(&desk, kite).as_deref(), Some("Kite"));
    choose_found(&desk.app, kite, take(false)).unwrap();
    assert_eq!(title(&desk, kite).as_deref(), Some("Kite DX"));

    undo_lookup(&desk.app).unwrap();
    assert_eq!(lookup_status(&desk.app).unwrap().unwrap().state, "undone");
    let details = game_details(&desk.app, kite).unwrap();
    let genre = details.fields.iter().find(|value| value.field == Field::Genre).unwrap();
    assert_eq!(genre.value, None);
    assert_eq!(title(&desk, kite).as_deref(), Some("Kite DX"));
}

#[test]
fn a_lookup_that_ran_when_the_app_closed_shows_so_and_continues() {
    let (desk, kite) = with_database();
    let request = LookupRequest {
        games: vec![kite],
        kinds: Vec::new(),
        details: true,
        scope: "ticked".into(),
    };
    start_lookup(&desk.app, request).unwrap();
    ended(&desk);
    // As if the app had closed while it ran: running in the catalog, with no work in the app.
    desk.app
        .read(|vault| {
            let lookup = vault.catalog.lookup()?.unwrap();
            Ok(vault.catalog.set_lookup_state(lookup.id, LookupState::Running)?)
        })
        .unwrap();
    assert_eq!(lookup_status(&desk.app).unwrap().unwrap().state, "closed");
    continue_lookup(&desk.app).unwrap();
    ended(&desk);
}
