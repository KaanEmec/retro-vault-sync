use std::collections::BTreeMap;
use std::fs;

use formats::model::{Field, MediaType};

use super::*;
use crate::catalog::edits::Edit;
use crate::catalog::files::FileKind;
use crate::catalog::lookups::{FoundPicture, LookupPlan, LookupState, Placed, Take};
use crate::catalog::matches::Match;
use crate::catalog::questions::QuestionState;
use crate::online_sources::thumbnails::tests::{NoKeys, SNES, cover, game, page, pretend, setup};
use crate::reference::database_files::{add, files, read_files};
use crate::vault::Vault;

/// The game databases of `dir`, with libretro's genre list for the Super Nintendo when `genre`.
fn reference(dir: &Path, genre: bool) -> Reference {
    let databases = dir.join("databases");
    if genre {
        let console = "Nintendo - Super Nintendo Entertainment System";
        let text = format!(
            "clrmamepro (\n\tname \"{console}\"\n)\n\ngame (\n\tcomment \"Orbit Racer (USA)\"\n\
             \tgenre \"Racing\"\n\trom ( crc 0000000A )\n)\n"
        );
        fixtures::write(&dir.join("lists"), "genre.dat", text.as_bytes());
        let files = [dir.join("lists/genre.dat")];
        let prepared =
            read_files("libretro-database", "invented", &files, &databases, &()).unwrap();
        add(prepared, &databases, &BTreeMap::new(), None).unwrap();
    }
    let (reference, broken) = Reference::open_all(&files(&databases).unwrap());
    assert!(broken.is_empty(), "{broken:?}");
    reference
}

fn plan(games: &[i64], kinds: &[MediaType], details: bool) -> LookupPlan {
    LookupPlan {
        games: games.to_vec(),
        kinds: kinds.to_vec(),
        details,
        sites: vec![LIBRETRO_THUMBNAILS.id.into()],
        scope: "ticked".into(),
    }
}

fn covers(vault: &Vault, release: i64) -> Vec<(i64, bool)> {
    let game = vault.catalog.releases(&[release]).unwrap().remove(0);
    let covers = game.media.iter().filter(|media| media.kind == MediaType::Cover);
    let mut covers: Vec<(i64, bool)> = covers.map(|media| (media.file.id, media.is_main)).collect();
    covers.sort();
    covers
}

fn title(vault: &Vault, release: i64) -> String {
    vault.catalog.releases(&[release]).unwrap().remove(0).title().to_string()
}

/// Stops the work once the queue reached its game `after`, as closing the app does.
struct CloseAfter {
    after: u64,
    reached: std::sync::atomic::AtomicU64,
}

impl Progress for CloseAfter {
    fn report(&self, stage: &str, done: u64, _: u64, _: &str) {
        if stage == "lookup" {
            self.reached.store(done, std::sync::atomic::Ordering::Relaxed);
        }
    }
    fn cancelled(&self) -> bool {
        self.reached.load(std::sync::atomic::Ordering::Relaxed) >= self.after
    }
}

#[test]
fn a_lookup_fills_gaps_and_an_edited_title_changes_only_when_the_person_takes_the_new_one() {
    let (dir, vault, online, lists) = setup();
    let site = pretend(vec![
        (format!("{SNES}/Named_Boxarts/"), page(&["Orbit Racer (USA)"])),
        (format!("{SNES}/Named_Boxarts/Orbit Racer (USA).png"), cover()),
    ]);
    let orbit = game(&vault, "a.sfc", Some("Orbit Racer (USA)"));
    vault.catalog.edit(&[orbit], Field::Title, &Edit::Set("My Racer".into())).unwrap();
    let reference = reference(dir.path(), true);
    let sources =
        Sources { online: &online, server: &site.url, lists: &lists, reference: &reference };
    start(&vault, &plan(&[orbit], &[MediaType::Cover], true)).unwrap();
    assert_eq!(run(&vault, &sources, &()).unwrap(), Outcome::default());

    let lookup = vault.catalog.lookup().unwrap().unwrap();
    assert_eq!(lookup.state, LookupState::Finished);
    let found = vault.catalog.found(lookup.id).unwrap();
    let sites: Vec<&str> = found.iter().map(|(_, site, _)| site.as_str()).collect();
    assert_eq!(sites, [DATABASES, LIBRETRO_THUMBNAILS.id]);
    // The empty genre is filled. The title differs and is only offered.
    let fields: Vec<(Field, &str, bool)> =
        found[0].2.fields.iter().map(|f| (f.field, f.value.as_str(), f.gap)).collect();
    assert_eq!(fields, [(Field::Genre, "Racing", true), (Field::Title, "Orbit Racer", false)]);
    assert_eq!(vault.catalog.field(orbit, Field::Genre).unwrap().shown(), Some("Racing"));
    assert_eq!(title(&vault, orbit), "My Racer", "an edit is never replaced by itself");
    let picture = &found[1].2.pictures[0];
    assert_eq!((picture.how, picture.beside), (How::SameFile, false));
    assert_eq!(vault.catalog.placed(orbit, picture).unwrap().0, Placed::Main);

    let take = |take| Choice::Field { field: Field::Title, take };
    choose(&vault, orbit, &take(true)).unwrap();
    assert_eq!(title(&vault, orbit), "Orbit Racer");
    choose(&vault, orbit, &take(false)).unwrap();
    assert_eq!(title(&vault, orbit), "My Racer");
    assert!(vault.catalog.field(orbit, Field::Title).unwrap().is_personal());
    choose(&vault, orbit, &take(true)).unwrap();

    // Undo takes everything back, and the picture leaves the vault for the bin.
    let file = covers(&vault, orbit)[0].0;
    undo(&vault).unwrap();
    assert!(covers(&vault, orbit).is_empty());
    assert_eq!(vault.catalog.field(orbit, Field::Genre).unwrap().shown(), None);
    assert_eq!(title(&vault, orbit), "My Racer");
    assert!(vault.catalog.files(&[file]).unwrap().is_empty());
    assert_eq!(vault.catalog.lookup().unwrap().unwrap().state, LookupState::Undone);
}

#[test]
fn a_found_cover_leaves_comes_beside_or_becomes_main_as_the_person_chooses() {
    let (dir, vault, online, lists) = setup();
    let site = pretend(vec![
        (format!("{SNES}/Named_Boxarts/"), page(&["Orbit Racer (USA)"])),
        (format!("{SNES}/Named_Boxarts/Orbit Racer (USA).png"), cover()),
    ]);
    let orbit = game(&vault, "a.sfc", Some("Orbit Racer (USA)"));
    let own = crate::testing::put(&vault, FileKind::Media, "media/snes/covers/own.png", b"own");
    vault.catalog.add_media(orbit, &crate::testing::media(own, MediaType::Cover)).unwrap();
    let reference = reference(dir.path(), false);
    let sources =
        Sources { online: &online, server: &site.url, lists: &lists, reference: &reference };
    start(&vault, &plan(&[orbit], &[MediaType::Cover], false)).unwrap();
    run(&vault, &sources, &()).unwrap();
    let found = covers(&vault, orbit).iter().find(|(file, _)| *file != own).unwrap().0;
    assert_eq!(covers(&vault, orbit), [(own, true), (found, false)], "beside by itself");

    let id = format!("{}/Named_Boxarts/Orbit Racer (USA).png", &SNES[1..]);
    let take = |take| Choice::Picture { id: id.clone(), take };
    choose(&vault, orbit, &take(Take::Main)).unwrap();
    assert_eq!(covers(&vault, orbit), [(own, false), (found, true)]);
    choose(&vault, orbit, &take(Take::Leave)).unwrap();
    assert_eq!(covers(&vault, orbit), [(own, true)]);
    choose(&vault, orbit, &take(Take::Beside)).unwrap();
    assert_eq!(covers(&vault, orbit), [(own, true), (found, false)]);
    // Made main in the results it is still the lookup's, unlike one chosen elsewhere since.
    choose(&vault, orbit, &take(Take::Main)).unwrap();
    undo(&vault).unwrap();
    assert_eq!(covers(&vault, orbit), [(own, true)]);
}

#[test]
fn a_name_match_waits_and_its_undo_keeps_not_the_same() {
    let (dir, vault, online, lists) = setup();
    let site = pretend(vec![
        (format!("{SNES}/Named_Boxarts/"), page(&["Tidal Drift (USA)", "Café Rally (France)"])),
        (format!("{SNES}/Named_Boxarts/Tidal Drift (USA).png"), cover()),
        (format!("{SNES}/Named_Boxarts/Café Rally (France).png"), fixtures::png(8, 8, [4; 3])),
    ]);
    let tidal = game(&vault, "Tidal Drift (Europe).sfc", None);
    let cafe = game(&vault, "Café Rally (France).sfc", None);
    let reference = reference(dir.path(), false);
    let sources =
        Sources { online: &online, server: &site.url, lists: &lists, reference: &reference };
    start(&vault, &plan(&[tidal, cafe], &[MediaType::Cover], false)).unwrap();
    run(&vault, &sources, &()).unwrap();
    let lookup = vault.catalog.lookup().unwrap().unwrap();
    let found = vault.catalog.found(lookup.id).unwrap();
    let how: Vec<Option<How>> = found.iter().map(|(_, _, found)| found.how).collect();
    assert_eq!(how, [Some(How::TitleOnly), Some(How::SameName)]);
    let question = |at: usize| found[at].2.pictures[0].question.unwrap();
    screenscraper::answer(&vault, &[question(0)], QuestionState::Rejected, &()).unwrap();
    screenscraper::answer(&vault, &[question(1)], QuestionState::Accepted, &()).unwrap();
    assert_eq!(covers(&vault, cafe).len(), 1);

    undo(&vault).unwrap();
    assert!(covers(&vault, cafe).is_empty());
    assert!(vault.catalog.question(question(1)).unwrap().is_none(), "a yes is forgotten");
    let no = vault.catalog.question(question(0)).unwrap().unwrap();
    assert_eq!(no.state, QuestionState::Rejected, "Not the same stays remembered");
}

#[test]
fn closing_the_app_during_500_lookups_goes_on_where_it_stopped() {
    let (dir, vault, online, lists) = setup();
    let names: Vec<String> = (0..500).map(|n| format!("Game {n} (USA)")).collect();
    let mut pages: Vec<(String, Vec<u8>)> = names
        .iter()
        .enumerate()
        .map(|(n, name)| {
            let picture = fixtures::png(8, 8, [(n % 256) as u8, (n / 256) as u8, 7]);
            (format!("{SNES}/Named_Boxarts/{name}.png"), picture)
        })
        .collect();
    let listed: Vec<&str> = names.iter().map(String::as_str).collect();
    pages.push((format!("{SNES}/Named_Boxarts/"), page(&listed)));
    let site = pretend(pages);
    let games: Vec<i64> = names
        .iter()
        .enumerate()
        .map(|(n, name)| game(&vault, &format!("{n}.sfc"), Some(name)))
        .collect();
    let reference = reference(dir.path(), false);
    let sources =
        Sources { online: &online, server: &site.url, lists: &lists, reference: &reference };
    start(&vault, &plan(&games, &[MediaType::Cover], false)).unwrap();
    let closing = CloseAfter { after: 200, reached: Default::default() };
    assert!(matches!(run(&vault, &sources, &closing), Err(Error::Cancelled)));
    let asked = site.asked().len();
    assert_eq!(asked, 202, "the list and the covers of the first 201 games");
    assert_eq!(vault.catalog.queued_lookups(LIBRETRO_THUMBNAILS.id).unwrap().len(), 300);
    let lookup = vault.catalog.lookup().unwrap().unwrap();
    assert_eq!(lookup.state, LookupState::Running, "the window shows it as closed");
    let done = vault.catalog.found(lookup.id).unwrap().len();
    assert_eq!(done + vault.catalog.queued_lookups(LIBRETRO_THUMBNAILS.id).unwrap().len(), 500);

    // The app opens again.
    let root = vault.root().to_path_buf();
    drop(vault);
    let mut vault = Vault::open(&root).unwrap();
    vault.bin = fixtures::bin;
    let online = Online::new(&dir.path().join("settings"), Box::new(NoKeys));
    let sources =
        Sources { online: &online, server: &site.url, lists: &lists, reference: &reference };
    assert_eq!(run(&vault, &sources, &()).unwrap(), Outcome::default());

    // Only the cover that was being fetched when the app closed is asked again.
    let mut asked = site.asked();
    assert!(asked.len() <= 502, "{}", asked.len());
    asked.sort();
    asked.dedup();
    assert_eq!(asked.len(), 501, "every cover, and the list once");
    let lookup = vault.catalog.lookup().unwrap().unwrap();
    assert_eq!(lookup.state, LookupState::Finished);
    assert_eq!(vault.catalog.found(lookup.id).unwrap().len(), 500);
    assert!(games.iter().all(|&game| covers(&vault, game).len() == 1));
    assert!(fs::read(lists.join(&SNES[1..]).join("Named_Boxarts.txt")).is_ok());
}

fn kinds_of(vault: &Vault, release: i64, kind: MediaType) -> usize {
    let game = vault.catalog.releases(&[release]).unwrap().remove(0);
    game.media.iter().filter(|media| media.kind == kind).count()
}

#[test]
fn a_picture_of_a_game_cut_off_part_way_is_in_the_results_and_its_undo() {
    let (dir, vault, online, lists) = setup();
    let snap = format!("{SNES}/Named_Snaps/Orbit Racer (USA).png");
    let site = pretend(vec![
        (format!("{SNES}/Named_Boxarts/"), page(&["Orbit Racer (USA)"])),
        (format!("{SNES}/Named_Snaps/"), page(&["Orbit Racer (USA)"])),
        (format!("{SNES}/Named_Boxarts/Orbit Racer (USA).png"), cover()),
        (snap.clone(), fixtures::png(8, 8, [3; 3])),
        // The screenshot fails once, after the cover came in.
        (format!("!{snap}"), Vec::new()),
    ]);
    let orbit = game(&vault, "a.sfc", Some("Orbit Racer (USA)"));
    let reference = reference(dir.path(), false);
    let sources =
        Sources { online: &online, server: &site.url, lists: &lists, reference: &reference };
    let kinds = [MediaType::Cover, MediaType::Screenshot];
    start(&vault, &plan(&[orbit], &kinds, false)).unwrap();
    assert!(run(&vault, &sources, &()).is_err());
    assert_eq!(kinds_of(&vault, orbit, MediaType::Cover), 1);
    run(&vault, &sources, &()).unwrap();

    let lookup = vault.catalog.lookup().unwrap().unwrap();
    assert_eq!(lookup.state, LookupState::Finished);
    let found = vault.catalog.found(lookup.id).unwrap();
    let pictures: Vec<MediaType> = found[0].2.pictures.iter().map(|p| p.kind).collect();
    assert_eq!(pictures, kinds, "both, also the one before the failure");
    undo(&vault).unwrap();
    assert_eq!(kinds_of(&vault, orbit, MediaType::Cover), 0);
    assert_eq!(kinds_of(&vault, orbit, MediaType::Screenshot), 0);

    // The same lookup again finds them again.
    start(&vault, &plan(&[orbit], &kinds, false)).unwrap();
    run(&vault, &sources, &()).unwrap();
    assert_eq!(kinds_of(&vault, orbit, MediaType::Cover), 1);
    assert_eq!(kinds_of(&vault, orbit, MediaType::Screenshot), 1);
}

#[test]
fn undo_keeps_a_found_cover_that_the_person_chose_as_main_since() {
    let (dir, vault, online, lists) = setup();
    let site = pretend(vec![
        (format!("{SNES}/Named_Boxarts/"), page(&["Orbit Racer (USA)"])),
        (format!("{SNES}/Named_Boxarts/Orbit Racer (USA).png"), cover()),
    ]);
    let orbit = game(&vault, "a.sfc", Some("Orbit Racer (USA)"));
    let own = crate::testing::put(&vault, FileKind::Media, "media/snes/covers/own.png", b"own");
    vault.catalog.add_media(orbit, &crate::testing::media(own, MediaType::Cover)).unwrap();
    let reference = reference(dir.path(), false);
    let sources =
        Sources { online: &online, server: &site.url, lists: &lists, reference: &reference };
    start(&vault, &plan(&[orbit], &[MediaType::Cover], false)).unwrap();
    run(&vault, &sources, &()).unwrap();
    let game = vault.catalog.releases(&[orbit]).unwrap().remove(0);
    let theirs = game.media.iter().find(|m| m.kind == MediaType::Cover && m.file.id != own);
    let (media, found) = theirs.map(|m| (m.id, m.file.id)).unwrap();
    vault.catalog.choose_main_media(media, MediaType::Cover).unwrap();

    undo(&vault).unwrap();
    assert_eq!(covers(&vault, orbit), [(own, false), (found, true)]);
    assert_eq!(vault.catalog.files(&[found]).unwrap().len(), 1, "not in the bin");
}

#[test]
fn undo_keeps_a_question_that_an_earlier_lookup_asked() {
    let (dir, vault, online, lists) = setup();
    let site = pretend(vec![
        (format!("{SNES}/Named_Boxarts/"), page(&["Tidal Drift (USA)"])),
        (format!("{SNES}/Named_Boxarts/Tidal Drift (USA).png"), cover()),
    ]);
    let tidal = game(&vault, "Tidal Drift (Europe).sfc", None);
    let reference = reference(dir.path(), false);
    let sources =
        Sources { online: &online, server: &site.url, lists: &lists, reference: &reference };
    start(&vault, &plan(&[tidal], &[MediaType::Cover], false)).unwrap();
    run(&vault, &sources, &()).unwrap();
    let lookup = vault.catalog.lookup().unwrap().unwrap();
    let question = vault.catalog.found(lookup.id).unwrap()[0].2.pictures[0].question.unwrap();

    start(&vault, &plan(&[tidal], &[MediaType::Cover], false)).unwrap();
    run(&vault, &sources, &()).unwrap();
    let lookup = vault.catalog.lookup().unwrap().unwrap();
    let again = &vault.catalog.found(lookup.id).unwrap()[0].2.pictures[0];
    assert_eq!(again.question, Some(question));
    undo(&vault).unwrap();
    let kept = vault.catalog.question(question).unwrap();
    assert_eq!(kept.map(|q| q.state), Some(QuestionState::Open), "the first lookup's question");
}

#[test]
fn leaving_a_filled_detail_out_and_taking_it_again_keeps_what_every_database_said() {
    let (_dir, vault, _, _) = setup();
    let orbit = game(&vault, "a.sfc", Some("Orbit Racer (USA)"));
    let said = vec![("a.dat".to_string(), "Racing".to_string()), ("b.dat".into(), "Action".into())];
    let found = crate::catalog::database_details::Found {
        release: orbit,
        field: Field::Genre,
        values: said.clone(),
    };
    vault.catalog.fill_found(&[found]).unwrap();
    let mut genre = crate::catalog::lookups::FoundField {
        field: Field::Genre,
        value: "Racing".into(),
        by: "a.dat".into(),
        gap: true,
        before: Some(Default::default()),
    };
    genre.before = vault.catalog.take_found_field(orbit, &genre, false).unwrap();
    assert_eq!(vault.catalog.field(orbit, Field::Genre).unwrap().shown(), None);
    assert!(vault.catalog.database_values(orbit).unwrap().is_empty());
    vault.catalog.take_found_field(orbit, &genre, true).unwrap();
    assert_eq!(vault.catalog.database_values(orbit).unwrap()[&Field::Genre], said);
}

#[test]
fn a_vault_from_before_lookups_opens_and_looks_up() {
    let (dir, vault, online, lists) = setup();
    let orbit = game(&vault, "a.sfc", Some("Orbit Racer (USA)"));
    let root = vault.root().to_path_buf();
    drop(vault);
    let old = rusqlite::Connection::open(root.join("library.sqlite")).unwrap();
    let migrations = crate::catalog::MIGRATIONS;
    let at =
        migrations.iter().position(|step| step.contains("CREATE TABLE found_lookups")).unwrap();
    old.execute_batch("DROP TABLE found_games; DROP TABLE found_lookups;").unwrap();
    old.pragma_update(None, "user_version", at as i64).unwrap();
    drop(old);

    let mut vault = Vault::open(&root).unwrap();
    vault.bin = fixtures::bin;
    assert_eq!(vault.catalog.lookup().unwrap(), None);
    let site = pretend(vec![
        (format!("{SNES}/Named_Boxarts/"), page(&["Orbit Racer (USA)"])),
        (format!("{SNES}/Named_Boxarts/Orbit Racer (USA).png"), cover()),
    ]);
    let reference = reference(dir.path(), false);
    let sources =
        Sources { online: &online, server: &site.url, lists: &lists, reference: &reference };
    start(&vault, &plan(&[orbit], &[MediaType::Cover], false)).unwrap();
    run(&vault, &sources, &()).unwrap();
    assert_eq!(covers(&vault, orbit).len(), 1);
}

#[test]
fn a_found_picture_and_a_choice_read_only_their_own_game() {
    let (_dir, vault, _, _) = setup();
    let orbit = game(&vault, "a.sfc", Some("Orbit Racer (USA)"));
    let other = game(&vault, "b.sfc", Some("Tidal Drift (USA)"));
    let lookup = start(&vault, &plan(&[orbit, other], &[MediaType::Cover], false)).unwrap();
    // What the other game has can't be read, so any reading of the whole lookup fails.
    let direct = rusqlite::Connection::open(vault.root().join("library.sqlite")).unwrap();
    let unreadable = "INSERT INTO found_games (lookup_id, release_id, site, found)
                      VALUES (?1, ?2, 'a', '?')";
    direct.execute(unreadable, (lookup, other)).unwrap();
    drop(direct);
    assert!(vault.catalog.found(lookup).is_err());

    let picture = FoundPicture {
        kind: MediaType::Cover,
        how: How::SameName,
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
    let site = LIBRETRO_THUMBNAILS.id;
    vault.catalog.add_found(lookup, orbit, site, Some(&picture)).unwrap();
    vault.catalog.add_found(lookup, orbit, site, None).unwrap();
    let found = vault.catalog.found_for(lookup, orbit).unwrap();
    assert_eq!(found[0].1.pictures, [picture]);
    choose(&vault, orbit, &Choice::Picture { id: "a.png".into(), take: Take::Leave }).unwrap();
}

#[test]
fn a_match_by_name_that_the_person_accepted_fills_details_but_its_cover_still_asks() {
    let (dir, vault, online, lists) = setup();
    let site = pretend(vec![
        (format!("{SNES}/Named_Boxarts/"), page(&["Orbit Racer (USA)"])),
        (format!("{SNES}/Named_Boxarts/Orbit Racer (USA).png"), cover()),
    ]);
    let orbit = game(&vault, "a.sfc", Some("Orbit Racer (USA)"));
    let matched = vault.catalog.matches(&[orbit]).unwrap().remove(&orbit).unwrap();
    let answered = Match { algo: ANSWER.into(), verified: false, ..matched };
    vault.catalog.set_match(orbit, &answered).unwrap();
    let reference = reference(dir.path(), true);
    let sources =
        Sources { online: &online, server: &site.url, lists: &lists, reference: &reference };
    start(&vault, &plan(&[orbit], &[MediaType::Cover], true)).unwrap();
    run(&vault, &sources, &()).unwrap();

    let lookup = vault.catalog.lookup().unwrap().unwrap();
    let found = vault.catalog.found(lookup.id).unwrap();
    let how: Vec<Option<How>> = found.iter().map(|(_, _, found)| found.how).collect();
    assert_eq!(how, [Some(How::Known), Some(How::SameName)], "nothing knows its checksum");
    assert_eq!(vault.catalog.field(orbit, Field::Genre).unwrap().shown(), Some("Racing"));
    assert!(covers(&vault, orbit).is_empty(), "only a match by checksum adds by itself (D-111)");
    assert!(found[1].2.pictures[0].question.is_some());
}

#[test]
fn an_arcade_game_is_known_by_its_set_name_which_is_never_offered_as_its_title() {
    let (dir, vault, online, lists) = setup();
    let lists_of = dir.path().join("lists");
    fixtures::write(&lists_of, "nplayers.ini", b"[NPlayers]\norbitk=2P alt\nmoonr=2P alt\n");
    let databases = dir.path().join("databases");
    let prepared =
        crate::reference::database_files::read(&lists_of.join("nplayers.ini"), &databases, &());
    add(prepared.unwrap(), &databases, &BTreeMap::new(), None).unwrap();
    let mut games = Vec::new();
    for (file, title) in [("orbitk.zip", "Orbit Kite"), ("moonr.zip", "Moon Racer")] {
        let mut new = crate::testing::game("arcade", title);
        let path = format!("roms/arcade/{file}");
        let rom = crate::testing::put(&vault, FileKind::Rom, &path, file.as_bytes());
        new.parts.push(crate::testing::part(file, rom, crate::catalog::releases::Role::Entry));
        games.push(vault.catalog.add_release(&new).unwrap());
    }
    // One is also in a list that the person added, by its checksum.
    let matched = Match {
        database: "mame".into(),
        list: "MAME".into(),
        version: "1".into(),
        entry: "moonr".into(),
        algo: "crc32".into(),
        verified: true,
    };
    vault.catalog.set_match(games[1], &matched).unwrap();
    let reference = reference(dir.path(), false);
    let sources = Sources { online: &online, server: "", lists: &lists, reference: &reference };
    let details = LookupPlan { games: games.clone(), details: true, ..LookupPlan::default() };
    start(&vault, &details).unwrap();
    run(&vault, &sources, &()).unwrap();
    let lookup = vault.catalog.lookup().unwrap().unwrap();
    let found = vault.catalog.found(lookup.id).unwrap();
    let how: Vec<Option<How>> = found.iter().map(|(_, _, found)| found.how).collect();
    assert_eq!(how, [Some(How::Known), Some(How::SameFile)]);
    for (_, _, found) in &found {
        let fields: Vec<Field> = found.fields.iter().map(|field| field.field).collect();
        assert_eq!(fields, [Field::Players]);
    }
}

#[test]
fn undo_leaves_what_an_import_or_the_person_said_since() {
    use crate::catalog::edits::Imported;
    let (dir, vault, online, lists) = setup();
    let games = [
        game(&vault, "a.sfc", Some("Orbit Racer (USA)")),
        game(&vault, "b.sfc", Some("Orbit Racer (USA)")),
    ];
    let reference = reference(dir.path(), true);
    let sources = Sources { online: &online, server: "", lists: &lists, reference: &reference };
    let details = LookupPlan { games: games.to_vec(), details: true, ..LookupPlan::default() };
    start(&vault, &details).unwrap();
    run(&vault, &sources, &()).unwrap();
    let source = vault.catalog.add_source("es-de", None, "/cards/old").unwrap();
    let brought = Imported {
        source: Some(source),
        values: [(Field::Genre, "Racing".to_string())].into(),
        ..Imported::default()
    };
    vault.catalog.merge_fields(games[0], &brought).unwrap();
    vault.catalog.edit(&[games[1]], Field::Genre, &Edit::Set("Kart".into())).unwrap();

    undo(&vault).unwrap();
    let genre = |game| vault.catalog.field(game, Field::Genre).unwrap();
    assert_eq!((genre(games[0]).shown(), genre(games[0]).source), (Some("Racing"), Some(source)));
    assert_eq!((genre(games[1]).shown(), genre(games[1]).imported), (Some("Kart"), None));
}
