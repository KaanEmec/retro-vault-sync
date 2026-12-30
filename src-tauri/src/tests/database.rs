use super::*;
use crate::database::{download_game_database, remove_game_database, use_game_database_file};
use crate::error::Result;
use crate::import::cancel_task;
use engine::Error;
use engine::progress::Progress;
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
