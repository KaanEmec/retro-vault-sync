use super::*;
use crate::database::{
    FilledDetails, add_database_file, download_game_database, fill_details, read_database_file,
    remove_game_database, undo_fill, use_game_database_file,
};
use crate::details::game_details;
use crate::error::Result;
use crate::import::cancel_task;
use crate::library::{library_summary, list_games, set_favorite};
use engine::Error;
use engine::progress::Progress;
use formats::model::Field;
use formats::model::Provided;
use std::collections::BTreeMap;
use std::fs;
use std::sync::mpsc::channel;

#[test]
fn a_download_goes_on_while_the_first_import_makes_its_vault() {
    let desk = Desk::new();
    library(&desk.path("source"));
    let app = desk.app.clone();
    let (sender, started) = channel();
    let download = std::thread::spawn(move || {
        app.run_task("database", |progress| -> Result<()> {
            sender.send(()).unwrap();
            while !progress.cancelled() {
                sleep(Duration::from_millis(2));
            }
            Err(Error::Cancelled.into())
        })
    });
    started.recv().unwrap();
    is_done(&desk.import("source", Some("vault")));
    cancel_task(&desk.app, "scan".into()).unwrap();
    assert!(desk.app.download.is_running() && !download.is_finished());
    cancel_task(&desk.app, "database".into()).unwrap();
    assert_eq!(download.join().unwrap().unwrap_err().kind, "cancelled");
}

#[test]
fn games_are_recognised_on_also_when_the_database_stays_as_it_is() {
    let desk = Desk::with_games();
    let looked = || desk.events("library-changed").len();
    fs::write(desk.path("notes.txt"), "no database").unwrap();
    let before = looked();
    use_game_database_file(&desk.app, desk.path("notes.txt")).unwrap_err();
    desk.wait(|| looked() > before);
    let before = looked();
    remove_game_database(&desk.app).unwrap();
    desk.wait(|| looked() > before);
    assert_eq!(download_game_database(&desk.app).unwrap_err().kind, "refused");
}

/// A libretro-shaped list that knows Kite by its content, with a genre and `more`.
pub(super) fn kite_list(more: &str) -> String {
    let content = fixtures::rom::gba(2);
    format!(
        "clrmamepro (\n\tname \"Nintendo - Game Boy Advance\"\n)\n\ngame (\n\
         \tcomment \"Kite (Europe)\"\n\tgenre \"Puzzle\"\n{more}\
         \trom ( name \"Kite (Europe).gba\" size {} crc {:08x} )\n)\n",
        content.len(),
        crc32fast::hash(&content)
    )
}

#[test]
fn empty_details_are_filled_from_a_database_named_in_the_details_and_undone_as_one() {
    let desk = Desk::with_games();
    fs::write(desk.path("gba.dat"), kite_list("\tusers 2\n")).unwrap();
    read_database_file(&desk.app, desk.path("gba.dat")).unwrap();
    let looked = || desk.events("library-changed").len();
    let before = looked();
    add_database_file(&desk.app, BTreeMap::new()).unwrap();
    desk.wait(|| looked() > before);

    let filled = fill_details(&desk.app).unwrap();
    let change = filled.change.expect("the run can be undone");
    assert_eq!(filled, FilledDetails { games: 1, details: 2, change: Some(change) });
    let query = GameQuery { text: "Kite".into(), ..every_game() };
    let kite = list_games(&desk.app, query, 0, 1).unwrap().rows[0].id;
    let details = game_details(&desk.app, kite).unwrap();
    let genre = details.fields.iter().find(|value| value.field == Field::Genre).unwrap();
    assert_eq!(genre.value.as_deref(), Some("Puzzle"));
    assert_eq!(genre.provided, Some(Provided { by: "gba.dat".into(), ..Default::default() }));
    // The database is named once, under the value, and isn't a library the value came from.
    assert_eq!(genre.source, None);
    super::shapes::check("FieldValue", genre);
    super::shapes::check("Provided", genre.provided.as_ref().unwrap());
    let players = details.fields.iter().find(|value| value.field == Field::Players).unwrap();
    assert_eq!(players.value.as_deref(), Some("1-2"));

    let last = library_summary(&desk.app).unwrap().last_change.unwrap();
    assert_eq!((last.action, last.games), ("details", 1));
    // A second run fills nothing and can't be undone; the first one still can.
    let again = fill_details(&desk.app).unwrap();
    assert_eq!(again, FilledDetails { games: 0, details: 0, change: None });
    undo_fill(&desk.app, change).unwrap();
    let details = game_details(&desk.app, kite).unwrap();
    let genre = details.fields.iter().find(|value| value.field == Field::Genre).unwrap();
    assert_eq!((genre.value.as_deref(), genre.provided.as_ref()), (None, None));
}

#[test]
fn undo_of_a_filling_takes_back_nothing_newer() {
    let desk = Desk::with_games();
    fs::write(desk.path("gba.dat"), kite_list("")).unwrap();
    read_database_file(&desk.app, desk.path("gba.dat")).unwrap();
    let looked = || desk.events("library-changed").len();
    let before = looked();
    add_database_file(&desk.app, BTreeMap::new()).unwrap();
    desk.wait(|| looked() > before);
    let change = fill_details(&desk.app).unwrap().change.unwrap();
    let query = GameQuery { text: "Kite".into(), ..every_game() };
    let kite = list_games(&desk.app, query, 0, 1).unwrap().rows[0].id;
    set_favorite(&desk.app, vec![kite], true).unwrap();

    assert_eq!(undo_fill(&desk.app, change).unwrap_err().kind, "refused");
    let last = library_summary(&desk.app).unwrap().last_change.unwrap();
    assert_eq!(last.action, "favorite", "the newer change can still be undone");
    let details = game_details(&desk.app, kite).unwrap();
    let genre = details.fields.iter().find(|value| value.field == Field::Genre).unwrap();
    assert_eq!(genre.value.as_deref(), Some("Puzzle"));
}
