use super::copying::everything;
use super::*;
use crate::arcade::choose_arcade_list;
use crate::attention::{Answer, answer_questions, attention, undo_answers};
use crate::database::{
    BetterDetails, DatabaseKnown, add_database_file, database_known, databases, fill_details,
    find_better_details, read_database_file, undo_fill,
};
use crate::details::game_details;
use crate::export::{ExportRequest, plan_export};
use crate::library::ArcadeSet;
use formats::model::Field;
use std::collections::BTreeMap;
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

/// Two arcade games and one that no list knows, already in the vault when a list comes.
#[test]
fn a_list_added_as_a_database_knows_the_arcade_games_that_are_there() {
    let desk = Desk::new();
    let other = fixtures::zip(&[("prog.bin", b"another dump"), ("more.bin", b"more")]);
    tree(
        &desk.path("source"),
        &[
            ("ROMs/fbneo/orbitk.zip", &fixtures::zip(&[("prog.bin", FILE)])),
            ("ROMs/fbneo/orbitkj.zip", &other),
            ("ROMs/fbneo/mystery.zip", &other),
        ],
    );
    fixtures::write(&desk.path("source"), "ES-DE/gamelists/", b"");
    desk.import("source", Some("vault"));
    let settled = || desk.wait(|| !desk.app.hashing.is_running());
    settled();
    let set = |title: &str| {
        let games = crate::library::list_games(&desk.app, every_game(), 0, 9).unwrap().rows;
        let game = games.into_iter().find(|game| game.title == title).unwrap();
        let details = game_details(&desk.app, game.id).unwrap();
        assert_eq!(details.arcade_set, game.arcade_set);
        (game.arcade_set, details)
    };
    assert_eq!(set("orbitk").0, None, "no list was asked");

    let rom = format!(
        r#"<rom name="prog.bin" size="{}" crc="{:08x}"/>"#,
        FILE.len(),
        crc32fast::hash(FILE)
    );
    let list = format!(
        r#"<datafile><header><name>FinalBurn Neo - Arcade Games</name><version>1</version></header>
        <game name="orbitk"><description>Orbit Kite (World)</description><year>1991</year>{rom}
        </game><game name="orbitkj" cloneof="orbitk"><description>Orbit Kite (Japan)</description>
        <year>1992</year>{rom}<rom name="japan.bin" size="1" crc="00000001"/></game></datafile>"#
    );
    fs::write(desk.path("fbneo.dat"), list).unwrap();
    read_database_file(&desk.app, desk.path("fbneo.dat")).unwrap();
    let id = add_database_file(&desk.app, BTreeMap::new(), None).unwrap();
    settled();
    let (known, orbit) = set("orbitk");
    assert_eq!((known, orbit.recognised.unwrap().lacks), (Some(ArcadeSet::Content), None));
    let (known, japan) = set("orbitkj");
    assert_eq!(known, Some(ArcadeSet::Name));
    let japan_id = japan.id;
    let japan = japan.recognised.unwrap();
    assert_eq!((japan.by.as_str(), japan.verified), ("name", false));
    let lacks = japan.lacks.as_ref().unwrap();
    assert_eq!(
        (&lacks.missing[..], &lacks.other[..]),
        (&["japan.bin".into()][..], &["prog.bin".into()][..])
    );
    super::shapes::check("Recognised", &japan);
    super::shapes::check("Lacks", lacks);
    let (known, mystery) = set("mystery");
    assert_eq!((known, mystery.recognised), (Some(ArcadeSet::None), None));

    // Settings says what the database knows. Only the person's press fills anything.
    let all = databases(&desk.app).unwrap();
    super::shapes::check("Database", &all[0]);
    let given = [Field::ReleaseDate, Field::Title, Field::Revision];
    assert_eq!((&all[0].fields[..], all[0].read_again), (&given[..], false));
    let known = database_known(&desk.app, id).unwrap();
    super::shapes::check("DatabaseKnown", &known);
    assert_eq!(known, DatabaseKnown { games: 2, by_name: 1, details: 6, unfilled: 2 });
    let filled = || {
        let details = game_details(&desk.app, japan_id).unwrap();
        let value = |field| details.fields.iter().find(|f| f.field == field)?.value.clone();
        [Field::ReleaseDate, Field::Title, Field::Revision].iter().all(|f| value(*f).is_some())
    };
    assert!(!filled());
    let change = fill_details(&desk.app).unwrap().change.unwrap();
    assert!(filled());
    undo_fill(&desk.app, change).unwrap();
    assert!(!filled());
}

/// A library calls the set Orbit Jump. Filling offers the list's title, and nothing changes before
/// the person's yes.
#[test]
fn a_title_of_an_arcade_list_waits_in_needs_attention() {
    let desk = Desk::new();
    let list = arcade(&desk);
    let named =
        b"<gameList><game><path>./orbitk.zip</path><name>Orbit Jump</name></game></gameList>";
    fixtures::write(&desk.path("source"), "ES-DE/gamelists/arcade/gamelist.xml", named);
    desk.import("source", Some("vault"));
    let text = fs::read_to_string(&list).unwrap();
    fs::write(&list, text.replace("Invented", "FinalBurn Neo - Arcade Games")).unwrap();
    read_database_file(&desk.app, list).unwrap();
    add_database_file(&desk.app, BTreeMap::new(), None).unwrap();
    desk.wait(|| !desk.app.hashing.is_running());
    let filled = fill_details(&desk.app).unwrap();
    assert_eq!((filled.details, filled.titles), (1, 1));

    let group = || {
        let groups = attention(&desk.app, false).unwrap().questions;
        groups.into_iter().find(|group| group.id == "arcade-title")
    };
    let question = group().unwrap().questions.remove(0);
    super::shapes::check("Question", &question);
    let current = question.current.as_ref().unwrap().text.as_str();
    assert_eq!((question.kind, current), ("field", "Orbit Jump"));
    assert_eq!(question.incoming.text, "Orbit Kite");
    answer_questions(&desk.app, vec![question.id], Answer::Accept, None).unwrap();
    assert!(group().is_none());
    let games = crate::library::list_games(&desk.app, every_game(), 0, 9).unwrap().rows;
    assert!(games.iter().any(|game| game.title == "Orbit Kite"));
}

#[test]
fn a_better_year_is_offered_taken_and_brought_back() {
    let desk = Desk::new();
    let source = desk.path("source");
    let set = fixtures::zip(&[("prog.bin", FILE)]);
    let gamelist = b"<gameList><game><path>./orbitk.zip</path><name>Kite</name>\
        <releasedate>19940101T000000</releasedate></game></gameList>";
    tree(
        &source,
        &[("ROMs/arcade/orbitk.zip", &set), ("ES-DE/gamelists/arcade/gamelist.xml", gamelist)],
    );
    desk.import("source", Some("vault"));
    let list = format!(
        r#"<datafile><header><name>FinalBurn Neo - Arcade Games</name><version>1</version></header>
        <game name="orbitk"><description>Orbit Kite (World)</description><year>1991</year>
        <rom name="prog.bin" size="{}" crc="{:08x}"/></game></datafile>"#,
        FILE.len(),
        crc32fast::hash(FILE)
    );
    fs::write(desk.path("fbneo.dat"), list).unwrap();
    read_database_file(&desk.app, desk.path("fbneo.dat")).unwrap();
    add_database_file(&desk.app, BTreeMap::new(), None).unwrap();
    desk.wait(|| !desk.app.hashing.is_running());

    let game = crate::library::list_games(&desk.app, every_game(), 0, 1).unwrap().rows[0].id;
    let year = || {
        let fields = game_details(&desk.app, game).unwrap().fields;
        let year = fields.into_iter().find(|field| field.field == Field::ReleaseDate).unwrap();
        super::shapes::check("FieldValue", &year);
        year
    };
    let before = year().value.unwrap();
    assert!(before.starts_with("1994"));
    let found = find_better_details(&desk.app).unwrap();
    super::shapes::check("BetterDetails", &found);
    assert_eq!(found, BetterDetails { games: 1, details: 1 });
    assert_eq!(year().value.as_ref(), Some(&before), "only offered");

    let offered = || {
        let groups = attention(&desk.app, false).unwrap().questions;
        groups.into_iter().find(|group| group.kind == "better-detail")
    };
    let question = offered().unwrap().questions.remove(0);
    super::shapes::check("Question", &question);
    super::shapes::check("QuestionSide", &question.incoming);
    assert_eq!(question.incoming.text, "1991");
    assert_eq!(question.incoming.source.as_deref(), Some("fbneo.dat"));
    assert_eq!(question.current.unwrap().text, before);

    answer_questions(&desk.app, vec![question.id], Answer::Accept, None).unwrap();
    let taken = year();
    assert_eq!((taken.value.as_deref(), taken.edited), (Some("1991"), true));
    assert_eq!(taken.original.as_ref(), Some(&before), "the library's stays underneath");
    assert_eq!(taken.taken_from.as_deref(), Some("fbneo.dat"));
    assert!(offered().is_none());
    undo_answers(&desk.app).unwrap();
    assert_eq!(year().value, Some(before));
    assert!(offered().is_some());
}

#[test]
fn a_chosen_list_is_compared_with_the_arcade_games_that_are_there() {
    let desk = Desk::new();
    let list = arcade(&desk);
    desk.import("source", Some("vault"));
    choose_arcade_list(&desk.app, Some(list)).unwrap();
    desk.wait(|| !desk.app.hashing.is_running());
    let games = crate::library::list_games(&desk.app, every_game(), 0, 9).unwrap().rows;
    let orbit = games.iter().find(|game| game.system == "arcade").unwrap();
    assert_eq!((orbit.title.as_str(), orbit.arcade_set), ("orbitk", Some(ArcadeSet::Content)));
    assert!(games.iter().filter(|game| game.system == "gba").all(|game| game.arcade_set.is_none()));
}
