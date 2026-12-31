use super::*;
use crate::database::{add_database_file, databases, read_database_file, remove_database};
use crate::details::{DetailChanges, game_details, save_details};
use crate::find::{
    FoundChoice, LookupRequest, LookupStatus, answer_online_source, choose_found, continue_lookup,
    lookup_results, lookup_setup, lookup_status, online_sources, start_lookup, stop_lookup,
    undo_lookup,
};
use crate::library::list_games;
use engine::catalog::edits::Imported;
use engine::catalog::lookups::{Found, FoundPicture, How, LookupPlan, LookupState};
use formats::model::{Field, MediaType};
use std::collections::{BTreeMap, HashMap};
use std::fs;

/// The small library with a database that knows Kite by its content, and Kite's id.
fn with_database() -> (Desk, i64) {
    let desk = Desk::with_games();
    fs::write(desk.path("gba.dat"), super::database::kite_list("\tusers 2\n")).unwrap();
    read_database_file(&desk.app, desk.path("gba.dat")).unwrap();
    add_database_file(&desk.app, BTreeMap::new(), None).unwrap();
    desk.wait(|| !desk.app.hashing.is_running());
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

#[test]
fn a_game_counts_once_every_site_was_asked_and_as_one_to_check_while_a_picture_asks() {
    let (desk, kite) = with_database();
    let site = "libretro-thumbnails";
    let plan = LookupPlan {
        games: vec![kite],
        kinds: vec![MediaType::Logo],
        sites: vec![site.into()],
        ..LookupPlan::default()
    };
    let lookup = desk.app.read(|vault| Ok(vault.catalog.start_lookup(&plan)?)).unwrap();
    let by_checksum = Found { how: Some(How::SameFile), ..Found::default() };
    let keep = |site: &str, found: &Found| {
        desk.app.read(|vault| Ok(vault.catalog.keep_found(lookup, kite, site, found)?)).unwrap();
    };
    keep("databases", &by_checksum);
    let status = || lookup_status(&desk.app).unwrap().unwrap();
    assert_eq!((status().same_file, status().to_check), (0, 0));
    assert_eq!(lookup_results(&desk.app).unwrap()[0].verdict, "queued");

    // The database knows the file, but the site has only a picture with the same title.
    let picture = FoundPicture {
        kind: MediaType::Logo,
        how: How::TitleOnly,
        id: "a.png".into(),
        file: None,
        region: None,
        source: None,
        beside: false,
        main_before: None,
        question: None,
        earlier: false,
        made_main: false,
    };
    keep(site, &Found { how: Some(How::TitleOnly), pictures: vec![picture], fields: Vec::new() });
    desk.app.read(|vault| Ok(vault.catalog.finish_lookup(site, kite)?)).unwrap();
    assert_eq!((status().same_file, status().to_check), (0, 1));
    assert_eq!(lookup_results(&desk.app).unwrap()[0].verdict, "title_only");
}

#[test]
fn a_lookup_stopped_while_a_site_asked_to_wait_shows_no_error() {
    use std::io::{Read, Write};
    let (desk, kite) = with_database();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = stream.read(&mut [0; 4096]);
        let answer = "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 3600\r\n\
                      Content-Length: 0\r\nConnection: close\r\n\r\n";
        stream.write_all(answer.as_bytes()).unwrap();
    });
    *crate::state::lock(&desk.app.looking.server) = url;
    answer_online_source(&desk.app, "libretro-thumbnails".into(), true).unwrap();
    let request = LookupRequest {
        games: vec![kite],
        kinds: vec![MediaType::Logo],
        details: false,
        scope: "one".into(),
    };
    start_lookup(&desk.app, request).unwrap();
    let status = || lookup_status(&desk.app).unwrap().unwrap();
    desk.wait(|| status().state == "waiting");
    assert!(status().sites[0].waits_until.is_some());
    stop_lookup(&desk.app).unwrap();
    assert_eq!((status().state, status().error), ("stopped", None));
}

#[test]
fn a_lookup_of_details_waits_for_games_that_are_still_being_recognised() {
    let (desk, kite) = with_database();
    let (send, begun) = std::sync::mpsc::channel();
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let app = desk.app.clone();
    let recognising = std::thread::spawn(move || {
        let work = |_: &std::sync::atomic::AtomicBool| {
            send.send(()).unwrap();
            wait.recv().unwrap();
        };
        app.hashing.run("recognise", work).unwrap();
    });
    begun.recv().unwrap();
    let request =
        LookupRequest { games: vec![kite], kinds: Vec::new(), details: true, scope: "one".into() };
    start_lookup(&desk.app, request).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    let status = lookup_status(&desk.app).unwrap().unwrap();
    assert_eq!((status.state, status.sites[0].asked), ("running", 0));
    go.send(()).unwrap();
    recognising.join().unwrap();
    assert_eq!(ended(&desk).sites[0].asked, 1);
}

/// The small library, its database, and a lookup that waits for a site which asks for an hour.
fn waiting_lookup() -> (Desk, i64) {
    use std::io::{Read, Write};
    let (desk, kite) = with_database();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let _ = stream.read(&mut [0; 4096]);
            let answer = "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 3600\r\n\
                          Content-Length: 0\r\nConnection: close\r\n\r\n";
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    *crate::state::lock(&desk.app.looking.server) = url;
    answer_online_source(&desk.app, "libretro-thumbnails".into(), true).unwrap();
    let request = LookupRequest {
        games: vec![kite],
        kinds: vec![MediaType::Logo],
        details: true,
        scope: "one".into(),
    };
    start_lookup(&desk.app, request).unwrap();
    desk.wait(|| lookup_status(&desk.app).unwrap().unwrap().state == "waiting");
    (desk, kite)
}

/// Windows neither removes nor replaces a file that is open.
#[test]
fn a_database_is_replaced_and_removed_while_a_lookup_waits_for_its_site() {
    let (desk, _) = waiting_lookup();
    fs::write(desk.path("new.dat"), super::database::kite_list("\tusers 4\n")).unwrap();
    read_database_file(&desk.app, desk.path("new.dat")).unwrap();
    add_database_file(&desk.app, BTreeMap::new(), Some("0001".into())).unwrap();
    let id = databases(&desk.app).unwrap()[0].id.clone();
    remove_database(&desk.app, id).unwrap();
    assert!(databases(&desk.app).unwrap().is_empty());
    assert_eq!(lookup_status(&desk.app).unwrap().unwrap().state, "waiting", "it goes on");
    stop_lookup(&desk.app).unwrap();
}

#[test]
fn details_wait_until_a_database_has_changed_and_stop_still_works() {
    let (desk, kite) = with_database();
    let changing = crate::state::lock(&desk.app.looking.databases);
    let request =
        LookupRequest { games: vec![kite], kinds: Vec::new(), details: true, scope: "one".into() };
    start_lookup(&desk.app, request).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(200));
    let status = lookup_status(&desk.app).unwrap().unwrap();
    assert_eq!((status.state, status.sites[0].asked), ("running", 0));
    stop_lookup(&desk.app).unwrap();
    drop(changing);
    continue_lookup(&desk.app).unwrap();
    assert_eq!(ended(&desk).sites[0].asked, 1);
}

#[test]
fn a_lookup_says_that_it_waits_for_recognising() {
    let (desk, kite) = with_database();
    let (send, begun) = std::sync::mpsc::channel();
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let app = desk.app.clone();
    let recognising = std::thread::spawn(move || {
        let work = |_: &std::sync::atomic::AtomicBool| {
            send.send(()).unwrap();
            wait.recv().unwrap();
        };
        app.hashing.run("recognise", work).unwrap();
    });
    begun.recv().unwrap();
    let request =
        LookupRequest { games: vec![kite], kinds: Vec::new(), details: true, scope: "one".into() };
    assert!(start_lookup(&desk.app, request).unwrap().recognising);
    go.send(()).unwrap();
    recognising.join().unwrap();
    assert!(!ended(&desk).recognising);
}

#[test]
fn a_game_deleted_after_its_lookup_is_no_longer_counted() {
    let (desk, _) = waiting_lookup();
    stop_lookup(&desk.app).unwrap();
    let query = GameQuery { text: "Kite".into(), ..every_game() };
    let kite = list_games(&desk.app, query, 0, 1).unwrap().rows[0].id;
    crate::library::remove_games(&desk.app, vec![kite]).unwrap();
    let status = lookup_status(&desk.app).unwrap().unwrap();
    assert_eq!(status.games, 0);
    assert!(status.sites.iter().all(|site| (site.asked, site.total) == (0, 0)), "{status:?}");
}

#[test]
fn undo_leaves_a_cover_that_a_library_imported_since_has_too() {
    use std::io::{Read, Write};
    let (desk, kite) = with_database();
    let cover = fixtures::png(600, 800, [7, 7, 7]);
    let served = cover.clone();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut head = [0; 4096];
            let read = stream.read(&mut head).unwrap();
            let body = match String::from_utf8_lossy(&head[..read]).contains(".png ") {
                true => served.clone(),
                false => b"<a href=\"Kite%20%28Europe%29.png\">x</a>\n".to_vec(),
            };
            let length = body.len();
            let head =
                format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n");
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    *crate::state::lock(&desk.app.looking.server) = url;
    answer_online_source(&desk.app, "libretro-thumbnails".into(), true).unwrap();
    let request = LookupRequest {
        games: vec![kite],
        kinds: vec![MediaType::Cover],
        details: false,
        scope: "one".into(),
    };
    start_lookup(&desk.app, request).unwrap();
    ended(&desk);
    let covers = || {
        let game = desk.app.read(|vault| Ok(vault.catalog.releases(&[kite])?.remove(0))).unwrap();
        game.media.iter().filter(|media| media.kind == MediaType::Cover).count()
    };
    assert_eq!(covers(), 1, "the lookup brought it");
    let path = "ES-DE/downloaded_media/gba/covers/Kite (Europe).png";
    fixtures::tree(&desk.path("source"), &[(path, &cover)]);
    desk.import("source", None);
    assert_eq!(covers(), 1, "one, now of the library too");
    undo_lookup(&desk.app).unwrap();
    assert_eq!(covers(), 1);
}

#[test]
fn a_detail_that_a_library_brought_after_the_lookup_is_shown_beside_the_found_one() {
    let (desk, kite) = with_database();
    let request =
        LookupRequest { games: vec![kite], kinds: Vec::new(), details: true, scope: "one".into() };
    start_lookup(&desk.app, request).unwrap();
    ended(&desk);
    let genre = || {
        let fields = lookup_results(&desk.app).unwrap().remove(0).fields;
        let genre = fields.into_iter().find(|value| value.field == Field::Genre).unwrap();
        (genre.mine, genre.taken)
    };
    assert_eq!(genre(), (None, true));
    let kart = |vault: &engine::vault::Vault| {
        let library = vault.catalog.add_source("es-de", None, "/cards/old")?;
        let values = BTreeMap::from([(Field::Genre, "Kart".to_string())]);
        let brought = Imported { source: Some(library), values, ..Imported::default() };
        Ok(vault.catalog.merge_fields(kite, &brought)?)
    };
    desk.app.change(kart).unwrap();
    assert_eq!(genre(), (Some("Kart".into()), false));
    choose_found(&desk.app, kite, FoundChoice::Field { field: Field::Genre, take: true }).unwrap();
    assert_eq!(genre(), (Some("Kart".into()), true));
}
