use super::copying::everything;
use super::*;
use crate::arcade::choose_arcade_list;
use crate::details::game_details;
use crate::export::{ExportRequest, plan_export};
use std::fs;

const FILE: &[u8] = b"invented arcade program";

/// One arcade set and a list that knows it.
fn arcade(desk: &Desk) -> PathBuf {
    let set = fixtures::zip(&[("prog.bin", FILE)]);
    let source = desk.path("source");
    tree(
        &source,
        &[("ROMs/arcade/orbitk.zip", &set), ("ROMs/gba/Kite (Europe).gba", &rom::gba(2))],
    );
    fixtures::write(&source, "ES-DE/gamelists/", b"");
    let list = format!(
        r#"<datafile><header><name>Invented</name><version>2</version></header>
        <game name="orbitk"><description>Orbit Kite (World)</description>
        <rom name="prog.bin" size="{}" crc="{:08x}"/></game></datafile>"#,
        FILE.len(),
        crc32fast::hash(FILE)
    );
    fixtures::write(desk.dir.path(), "sets.dat", list.as_bytes());
    desk.path("sets.dat")
}

#[test]
fn a_list_chosen_before_the_first_import_names_its_games_and_stays_with_the_vault() {
    let desk = Desk::new();
    let list = arcade(&desk);
    let before = desk.scan("source").arcade_list.unwrap();
    assert_eq!((before.path, before.readable), (None, false));
    let no_list = desk.path("source/ROMs/arcade/orbitk.zip");
    assert_eq!(choose_arcade_list(&desk.app, Some(no_list)).unwrap_err().kind, "invalid");

    choose_arcade_list(&desk.app, Some(list.clone())).unwrap();
    desk.import("source", Some("vault"));
    let games = crate::library::list_games(&desk.app, every_game(), 0, 9).unwrap().rows;
    let orbit = games.iter().find(|game| game.system == "arcade").unwrap();
    assert_eq!(orbit.title, "Orbit Kite (World)");
    let known = game_details(&desk.app, orbit.id).unwrap().recognised.unwrap();
    assert_eq!((known.database.as_str(), known.verified), ("arcade", true));
    assert_eq!(desk.app.vault().unwrap().catalog.arcade_list().unwrap(), Some(list));
}

#[test]
fn an_export_goes_on_without_a_list_that_is_gone() {
    let desk = Desk::new();
    let list = arcade(&desk);
    desk.import("source", Some("vault"));
    choose_arcade_list(&desk.app, Some(list.clone())).unwrap();
    assert_eq!(desk.event_names().last().unwrap(), "library-changed");
    fs::create_dir(desk.path("card")).unwrap();
    let mut request = everything(&desk, "batocera", "card");
    let plan = |request: &ExportRequest| plan_export(&desk.app, request.clone()).unwrap();
    assert!(plan(&request).arcade_list.unwrap().readable);
    fs::remove_file(&list).unwrap();
    let without = plan(&request);
    let shown = without.arcade_list.unwrap();
    assert_eq!((shown.path, shown.readable, without.games), (Some(list), false, 2));
    request.scope.systems = vec!["gba".into()];
    assert!(plan(&request).arcade_list.is_none(), "nobody asks without an arcade game");
}
