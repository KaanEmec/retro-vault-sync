//! Measures the engine with an invented vault of 100,000 games and 1,000,000 files.
//!
//! `cargo run --release -p speed` takes three to six minutes and 2 GB in the temporary
//! folder (`TMPDIR`). It fails when a count is wrong or a limit is exceeded.

mod details;
mod launchbox;
mod library;
mod lists;
mod measure;
mod playlists;
mod shelf;

use engine::catalog::destinations::{Choice, Rule};
use engine::catalog::files::Status;
use engine::catalog::questions::QuestionState;
use engine::catalog::search::{Filter, Sort};
use engine::export::{self, Scope};
use engine::health::{self, Depth};
use engine::import::{self, Choices, Goal, Lists, Request, Source};
use engine::manage;
use engine::reference::Reference;
use engine::vault::Vault;
use formats::detect::detect;
use formats::model::{Field, MediaType};
use library::{Contents, SYSTEMS};
use measure::Results;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::Path;
use std::slice;
use std::time::Instant;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const SEED: u64 = 20_260_730;
const GAMES: usize = 100_000;
const FILES: u64 = 1_000_000;
/// Games in one transaction while the vault is made.
const STEP: usize = 500;
/// The vault whose files are on the drive is a twentieth, so that a run stays short.
const SMALL: usize = 20;
const SHELF_GAMES: usize = 5_000;
const LAUNCHBOX_GAMES: usize = 20_000;

fn main() -> Result<()> {
    let started = Instant::now();
    if cfg!(debug_assertions) {
        println!("This build isn't optimised. Use --release, the limits are made for it.");
    }
    let folder = tempfile::tempdir()?;
    println!("seed: {SEED}");
    measure::print_computer(folder.path())?;
    let mut results = Results::new();
    // First, so that the peak memory is its own.
    launchbox_work(folder.path(), &mut results)?;

    let root = folder.path().join("large");
    let contents = fill(&Vault::create(&root)?, &mut results)?;
    // A new connection has nothing in its cache.
    let vault = results.time("open the vault", 500, 5, |_| Ok(Vault::open(&root)?))?;
    catalog_work(&vault, &contents, &mut results)?;
    println!(
        "{} games, {} files, {} problems",
        contents.games.len(),
        contents.files,
        contents.problems.len()
    );

    let reference = lists::build(folder.path(), SEED)?;
    let recognise = |_| Ok(import::recognise(&vault, &reference, &())?);
    results.time("recognise: a new game database", 90_000, 1, recognise)?;
    results.time("recognise: the next start", 5000, 3, recognise)?;
    let imported = import_work(&vault, folder.path(), &mut results)?;
    playlist_work(folder.path(), &mut results)?;
    results.time("recognise: read 15,000 new games", 60_000, 1, recognise)?;
    export_work(&vault, &contents, &imported, folder.path(), &mut results)?;
    details::work(&vault, folder.path(), &mut results)?;
    drop(vault);
    check_work(&folder.path().join("small"), &mut results)?;
    // Windows removes no file that is open.
    drop(reference);
    folder.close()?;

    println!("whole run: {} s", started.elapsed().as_secs());
    if results.slow.is_empty() {
        Ok(())
    } else {
        Err(format!("over the limit: {}", results.slow.join(", ")).into())
    }
}

fn fill(vault: &Vault, results: &mut Results) -> Result<Contents> {
    let catalog = &vault.catalog;
    let mut contents = Contents::new(catalog, SEED)?;
    results.time("catalog: store 500 games, 5,000 files", 2000, GAMES / STEP, |run| {
        Ok(contents.add_games(catalog, run * STEP..(run + 1) * STEP)?)
    })?;
    catalog.batch(|| contents.finish(catalog, FILES))?;
    library::write_files(vault, true)?;
    results
        .time("catalog: rebuild the search index", 60_000, 1, |_| Ok(catalog.rebuild_search()?))?;
    Ok(contents)
}

/// Fails with both numbers when the engine found something else than the vault holds.
fn expect<T: PartialEq + std::fmt::Debug>(what: &str, found: T, wanted: T) -> Result<()> {
    if found == wanted { Ok(()) } else { Err(format!("{what}: {found:?}, not {wanted:?}").into()) }
}

fn catalog_work(vault: &Vault, contents: &Contents, results: &mut Results) -> Result<()> {
    let catalog = &vault.catalog;
    let games = contents.games.len() as u64;
    expect("files", catalog.file_count()?, contents.files)?;

    let list =
        |filter: &Filter, offset| Ok(catalog.list(filter, Sort::Title, false, offset, 100)?);
    let all = Filter::default();
    let page = results.time("list: first 100 games", 500, 20, |_| list(&all, 0))?;
    expect("games", page.total, games)?;
    expect("systems", page.systems.len(), SYSTEMS.len())?;
    let page =
        results.time("list: 100 games from the middle", 1000, 20, |_| list(&all, games / 2))?;
    expect("rows", page.rows.len(), 100)?;
    let one = Filter { system: Some("nes".into()), ..Filter::default() };
    let page = results.time("list: one system", 500, 20, |_| list(&one, 0))?;
    expect("games of one system", page.total, games.div_ceil(SYSTEMS.len() as u64))?;
    let bare = Filter { missing_media: Some(MediaType::Cover), ..Filter::default() };
    let page = results.time("list: games without a cover", 500, 20, |_| list(&bare, 0))?;
    expect("games without a cover", page.total, contents.without_cover)?;
    let letter = Filter { text: "a".into(), ..Filter::default() };
    results.time("search: one letter", 500, 20, |_| list(&letter, 0))?;
    let words = Filter { text: "voy cedi".into(), ..Filter::default() };
    results.time("search: two words", 500, 20, |_| list(&words, 0))?;
    let ids = results.time("list: the ids of all games", 500, 20, |_| {
        Ok(catalog.list_ids(&all, Sort::Title, false)?)
    })?;
    expect("different games", BTreeSet::from_iter(ids).len(), contents.games.len())?;
    results.time("list: numbers and regions for the filters", 500, 20, |_| {
        Ok((catalog.totals()?, catalog.regions()?, catalog.tags()?))
    })?;
    game_lists(catalog, contents, results)?;
    results.time("one game with everything", 50, 20, |run| {
        Ok(catalog.releases(&[contents.games[run * 97]])?)
    })?;

    let problems = results.time("attention: problems", 1000, 20, |_| Ok(catalog.problems()?))?;
    let found =
        problems.iter().flat_map(|p| p.releases.iter().map(|r| (p.name.clone(), r.release)));
    expect("problems", BTreeSet::from_iter(found) == contents.problems, true)?;
    let asked = results
        .time("attention: questions", 500, 20, |_| Ok(catalog.questions(QuestionState::Open)?))?;
    expect("questions", asked.len(), contents.questions)?;

    results.time("tag 10,000 games", 5000, 3, |run| {
        Ok(catalog.tag(&contents.games[..10_000], &format!("Tag {run}"), true)?)
    })?;

    let preview = |games: &[i64]| Ok(manage::preview_removal(vault, games)?);
    results.time("removal preview: 100 games", 500, 20, |_| preview(&contents.games[..100]))?;
    results
        .time("removal preview: 10,000 games", 3000, 5, |_| preview(&contents.games[..10_000]))?;
    let removal =
        results.time("removal preview: all games", 20_000, 1, |_| preview(&contents.games))?;
    expect("games to remove", removal.games, games)?;
    Ok(())
}

/// Twenty lists by rule, each the favourites of a system, and one by hand of 10,000 games.
fn game_lists(
    catalog: &engine::catalog::Catalog,
    contents: &Contents,
    results: &mut Results,
) -> Result<()> {
    let mut rules = Vec::new();
    for system in &SYSTEMS[..20] {
        let rule = Filter { system: Some(system.to_string()), favorite: true, ..Filter::default() };
        rules.push(catalog.new_list(&format!("Favourite {system}"), Some(&rule))?);
    }
    let by_hand = catalog.new_list("By hand", None)?;
    catalog.add_to_list(by_hand, &contents.games[..10_000])?;
    let lists = results.time("game lists: all 21", 500, 20, |_| Ok(catalog.game_lists()?))?;
    expect("game lists", lists.len(), 21)?;
    results.time("game lists: the games of a list by rule", 500, 20, |run| {
        Ok(catalog.list_games(rules[run % rules.len()])?)
    })?;
    let games = results
        .time("game lists: 10,000 games by hand", 500, 20, |_| Ok(catalog.list_games(by_hand)?))?;
    expect("games of the list by hand", games.len(), 10_000)?;
    results.time("game lists: one move in 10,000 games by hand", 500, 20, |run| {
        Ok(catalog.move_in_list(by_hand, games[run], 9_999 - run as u64)?)
    })?;
    Ok(())
}

/// Returns the games of the last import. Their files are really there.
fn import_work(vault: &Vault, folder: &Path, results: &mut Results) -> Result<Vec<i64>> {
    let shelves: Vec<_> = (0..3).map(|number| folder.join(format!("shelf {number}"))).collect();
    for (number, shelf) in shelves.iter().enumerate() {
        shelf::write(shelf, SEED, number as u64, SHELF_GAMES);
    }
    let reference = Reference::none();
    let mut sources = Vec::new();
    results.time("import: read 5,000 games", 5000, 3, |run| {
        let chosen = shelves[run].clone();
        let request = Request { found: detect(&chosen).remove(0), chosen, media: None };
        let lists = Lists { reference: &reference, arcade: &[] };
        sources.push(Source::read(request, lists, &())?);
        Ok(())
    })?;
    let choices = Choices::default();
    let plan = results.time("import: compare and plan 5,000 games", 5000, 3, |run| {
        let compared = import::compare(&sources[run], vault, &())?;
        let goal = Goal { vault: Some(vault.root()), compared: Some(&compared), ..Goal::default() };
        Ok(import::plan(&sources[run], &choices, &goal)?)
    })?;
    expect("new games", plan.new_games, SHELF_GAMES)?;
    let report = results.time("import: copy 5,000 games, 10,000 files", 60_000, 2, |run| {
        let id = import::begin(vault, &sources[run], &choices)?;
        Ok(import::run(vault, &sources[run], &choices, &reference, id, &())?)
    })?;
    expect("copied", (report.games_added, report.files_written), (SHELF_GAMES, 2 * SHELF_GAMES))?;
    Ok(report.releases.iter().flat_map(|&(first, last)| first..=last).collect())
}

/// Reading touches every line of every playlist, its file and its thumbnails.
fn playlist_work(folder: &Path, results: &mut Results) -> Result<()> {
    let root = folder.join("retroarch");
    playlists::write(&root);
    let mut found = detect(&root.join("RetroArch")).remove(0);
    found.moved.insert(r"D:\Games".into(), root.join("Games"));
    let library =
        results.time("import: read RetroArch playlists of 50,000 games", 2000, 3, |_| {
            Ok(formats::read::read(&found)?)
        })?;
    expect("games in the playlists", library.entries.len(), playlists::GAMES)?;
    let favourites = library.entries.iter().filter(|e| e.fields.contains_key(&Field::Favorite));
    expect("favourites", favourites.count(), playlists::GAMES / 50)?;
    Ok(())
}

/// A LaunchBox library is read and planned in one pass, into an empty vault.
fn launchbox_work(folder: &Path, results: &mut Results) -> Result<()> {
    let drive = folder.join("launchbox");
    launchbox::write(&drive, LAUNCHBOX_GAMES);
    let vault = Vault::create(&folder.join("launchbox vault"))?;
    let reference = Reference::none();
    let chosen = drive.join("LaunchBox");
    let plan = results.time("import: read and plan 20,000 LaunchBox games", 20_000, 1, |_| {
        let request =
            Request { found: detect(&chosen).remove(0), chosen: chosen.clone(), media: None };
        let lists = Lists { reference: &reference, arcade: &[] };
        let source = Source::read(request, lists, &())?;
        let compared = import::compare(&source, &vault, &())?;
        let goal = Goal { vault: Some(vault.root()), compared: Some(&compared), ..Goal::default() };
        Ok(import::plan(&source, &Choices::default(), &goal)?)
    })?;
    expect("new LaunchBox games", plan.new_games, LAUNCHBOX_GAMES)?;
    let covers = plan.media.iter().find(|total| total.kind == MediaType::Cover);
    expect("LaunchBox covers", covers.map_or(0, |total| total.files), LAUNCHBOX_GAMES)?;
    drop(vault);
    fs::remove_dir_all(&drive)?;
    Ok(())
}

fn export_work(
    vault: &Vault,
    contents: &Contents,
    imported: &[i64],
    folder: &Path,
    results: &mut Results,
) -> Result<()> {
    let root = folder.join("card");
    fs::create_dir(&root)?;
    let plan = |games: &[i64]| {
        let scope = Scope { added: games.to_vec(), ..Scope::default() };
        let request = export::Request {
            target: "es-de-linux".into(),
            root: root.clone(),
            scope,
            ..Default::default()
        };
        Ok(export::plan::plan(vault, request, &())?)
    };
    let everything = export::Request {
        target: "es-de-linux".into(),
        root: root.clone(),
        scope: Scope { added: contents.games.clone(), ..Scope::default() },
        ..Default::default()
    };
    // Asked for at every tick.
    let (games, _) = results.time("export: count and add up all games", 250, 20, |_| {
        Ok(export::plan::total(&vault.catalog, &everything)?)
    })?;
    let complete =
        |games: &[i64]| games.iter().filter(|id| !contents.incomplete.contains(id)).count();
    expect("games in the total", games as usize, complete(&contents.games))?;
    let some = &contents.games[..10_000];
    let planned = results.time("export: plan 10,000 games", 5000, 3, |_| plan(some))?;
    expect("games to export", planned.included().count(), complete(some))?;
    let all = &contents.games;
    let planned = results.time("export: plan all games", 60_000, 2, |_| plan(all))?;
    expect("games to export", planned.included().count(), complete(all))?;
    let paths: BTreeSet<&str> = planned.files.iter().map(|file| file.path.as_str()).collect();
    expect("different files to export", paths.len(), planned.files.len())?;
    let retroarch = export::Request {
        target: "retroarch-linux".into(),
        root_on_device: Some("/home/ada".into()),
        ..everything.clone()
    };
    let both = [everything.clone(), retroarch];
    let together =
        results.time("export: plan all games for two apps together", 120_000, 1, |_| {
            Ok(export::apps::plan(vault, both.to_vec(), &())?)
        })?;
    let [es_de, retroarch] = &together.plans[..] else { return Err("two plans".into()) };
    expect("games for the second app", retroarch.included().count(), complete(all))?;
    let roms = |plan: &export::Plan| {
        let files = plan.files.iter().filter(|file| file.what == export::What::Game);
        files.map(|file| file.path.clone()).collect::<BTreeSet<_>>()
    };
    expect("game files that both apps share", roms(retroarch), roms(es_de))?;

    let first = plan(imported)?;
    let mut first = Some(first);
    let operation = results.time("export: write 5,000 games, 10,000 files", 120_000, 1, |_| {
        let plan = first.take().ok_or("written already")?;
        let id = export::journal::begin(vault, &plan)?;
        export::write::run(vault, plan, id, &())?;
        Ok(id)
    })?;
    let again = results.time("export: plan 5,000 games again", 5000, 3, |_| plan(imported))?;
    expect("nothing new to export", again.is_up_to_date(), true)?;
    update_work(vault, &root, operation, imported, results)?;
    waiting_work(vault, folder, results)
}

/// Five more remembered destinations, which take every console and the favourites besides. Export
/// counts what waits for one, and the header how many of the six have anything waiting, after
/// every change.
fn waiting_work(vault: &Vault, folder: &Path, results: &mut Results) -> Result<()> {
    let mut rules: Vec<Rule> =
        SYSTEMS.iter().map(|system| Rule::System { system: system.to_string() }).collect();
    rules.push(Rule::Favourites);
    let choice = Choice { rules, ..Choice::default() };
    let volume = engine::drive::Volume { id: "speed".into(), mount: Default::default() };
    let apps = [export::Request { target: "es-de-linux".into(), ..Default::default() }];
    let mut ids = Vec::new();
    for at in 0..5 {
        let root = folder.join(format!("waiting-{at}"));
        ids.push(vault.catalog.add_destination("Card", &volume, &root, None, &apps, &choice)?);
    }
    let waiting = results.time("waiting: count for one destination", 250, 5, |_| {
        Ok(vault.catalog.waiting(ids[0])?)
    })?;
    expect("games waiting", waiting, Default::default())?;
    let count = results.time("waiting: destinations with any, of six", 1000, 5, |_| {
        Ok(vault.catalog.destinations_waiting()?)
    })?;
    // The card of the update before, whose update was only planned.
    expect("destinations waiting", count, 1)
}

/// The card of the last export is remembered, with a record of 1,000,000 files for all games.
/// Its update chooses every console without the 5,000 games that are on the card.
fn update_work(
    vault: &Vault,
    card: &Path,
    operation: i64,
    imported: &[i64],
    results: &mut Results,
) -> Result<()> {
    let destination = export::destinations::remember_export(vault, operation, "Card")?;
    let rules = SYSTEMS.iter().map(|system| Rule::System { system: system.to_string() });
    let choice = Choice { rules: rules.collect(), added: Vec::new(), removed: imported.to_vec() };
    vault.catalog.set_choice(destination, &choice)?;
    grow_record(vault, card)?;
    let request = export::update::requests(vault, destination)?.remove(0);
    // The same games once without the comparison, for the time that it takes alone.
    let once = export::Request { update: None, ..request.clone() };
    results.time("update: plan its games without comparing", 60_000, 1, |_| {
        Ok(export::plan::plan(vault, once.clone(), &())?)
    })?;
    let update = results.time("update: compare the vault, card and record", 60_000, 2, |_| {
        Ok(export::plan::plan(vault, request.clone(), &())?)
    })?;
    let files: usize = update.gone.iter().map(|game| game.files.len()).sum();
    let wanted = (imported.len(), 2 * imported.len());
    expect("games and files no longer chosen", (update.gone.len(), files), wanted)?;
    changes_back_work(vault, card, (&request, &update), results)?;

    // RetroArch joins ES-DE on the card, and both are compared at once.
    let mut apps = vault.catalog.destination(destination)?.apps;
    let root_on_device = Some("/home/ada".into());
    apps.push(export::Request {
        target: "retroarch-linux".into(),
        root_on_device,
        ..apps[0].clone()
    });
    vault.catalog.set_apps(destination, &apps)?;
    let requests = export::update::requests(vault, destination)?;
    let together = results.time("update: compare two apps together", 120_000, 1, |_| {
        Ok(export::apps::plan(vault, requests.clone(), &())?)
    })?;
    let gone = together.plans.iter().flat_map(|plan| &plan.gone);
    let files: usize = gone.clone().map(|game| game.files.len()).sum();
    expect("games and files no longer chosen, once", (gone.count(), files), wanted)?;
    saves_work(vault, card, &together.plans, results)
}

/// RetroArch keeps a battery save of 10,000 games. The backup links each one by the names of
/// every game of the card, copies them, and the next time finds nothing new. Another 100 have no
/// game, so each time the names of all games are gone through for them again.
fn saves_work(
    vault: &Vault,
    card: &Path,
    plans: &[export::Plan],
    results: &mut Results,
) -> Result<()> {
    let games = plans[0].files.iter().filter(|file| file.what == export::What::Game);
    let stems: BTreeSet<&str> = games.map(|file| formats::paths::file_stem(&file.path)).collect();
    let folder = card.join(".config/retroarch/saves");
    fs::create_dir_all(&folder)?;
    let strangers: Vec<String> = (0..100).map(|n| format!("No game of the vault {n}")).collect();
    let saves = stems.len().min(10_000) + strangers.len();
    let stems = strangers.iter().map(String::as_str).chain(stems);
    for (at, stem) in stems.take(saves).enumerate() {
        fs::write(folder.join(format!("{stem}.srm")), fixtures::bytes(at as u64, 8192))?;
    }
    // An update review reads the card's record for the changes that come back, and the saves
    // use it too.
    let old = export::changes_back::Lists::read(vault, plans, &())?.old_names;
    let back = results.time("saves: back up 10,000 of 100,000 games", 60_000, 1, |_| {
        Ok(export::saves::back_up(vault, plans, &old, &())?)
    })?;
    expect("saves copied", back.backup.recorded.copies.len(), saves)?;
    let again = results.time("saves: look again, nothing new", 30_000, 2, |_| {
        Ok(export::saves::back_up(vault, plans, &old, &())?)
    })?;
    expect("saves copied again", (again.backup.found, again.backup.recorded.backup), (saves, None))
}

/// Every chosen game was played on the card and is a favourite there. Its lists are read apart
/// from comparing them with the vault and taking the changes.
fn changes_back_work(
    vault: &Vault,
    card: &Path,
    (request, update): (&export::Request, &export::Plan),
    results: &mut Results,
) -> Result<()> {
    let mut files: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    for file in update.files.iter().filter(|file| file.what == export::What::Game) {
        files.entry(file.game.ok_or("a game file has its game")?).or_default().push(&file.path);
    }
    let mut lists: BTreeMap<String, String> = BTreeMap::new();
    for (at, game) in update.games.iter().enumerate() {
        let (Some(folder), None, false) = (&game.folder, &game.excluded, game.needed) else {
            continue;
        };
        let below = format!("ROMs/{folder}/");
        let files = files.get(&at).into_iter().flatten();
        // The launcher names a game by its file, or by the folder that stands for it.
        let mut paths: BTreeSet<&str> = BTreeSet::new();
        for path in files.filter_map(|path| path.strip_prefix(&below)) {
            paths.insert(path);
            paths.extend(path.rsplit_once('/').map(|(folder, _)| folder));
        }
        let title = game.title.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let list = lists.entry(format!("ES-DE/gamelists/{folder}/gamelist.xml")).or_default();
        for path in paths {
            let path = path.replace('&', "&amp;").replace('<', "&lt;");
            list.push_str(&format!(
                "<game><path>./{path}</path><name>{title}</name><favorite>true</favorite>\
                 <playcount>2</playcount><playtime>600</playtime></game>\n"
            ));
        }
    }
    for (path, entries) in &lists {
        let place = card.join(path);
        fs::create_dir_all(place.parent().ok_or("a list has a folder")?)?;
        fs::write(place, format!("<?xml version=\"1.0\"?>\n<gameList>\n{entries}</gameList>\n"))?;
    }
    let read = results.time("changes back: read the record and the lists", 30_000, 2, |_| {
        Ok(export::changes_back::Lists::read(vault, slice::from_ref(update), &())?)
    })?;
    let games = update.included().count();
    let favourite = Filter { favorite: true, ..Filter::default() };
    let had: HashSet<i64> =
        vault.catalog.list_ids(&favourite, Sort::Title, false)?.into_iter().collect();
    let new = update.included().filter(|game| !had.contains(&game.release)).count();
    let brought =
        results.time("changes back: compare 100,000 games and take", 60_000, 1, |_| {
            Ok(export::changes_back::take(vault, slice::from_ref(update), &read, &())?)
        })?;
    expect("favourites and games played", (brought.favourites, brought.played), (new, games))?;
    let again = results.time("changes back: compare 100,000 games again", 30_000, 2, |_| {
        Ok(export::changes_back::take(vault, slice::from_ref(update), &read, &())?)
    })?;
    expect("games played again", (again.favourites, again.played, again.questions), (0, 0, 0))?;

    // Played once more. The review of the update plans, brings back and plans again, as the
    // window does.
    for path in lists.keys() {
        let place = card.join(path);
        let text = fs::read_to_string(&place)?;
        fs::write(place, text.replace("<playcount>2</playcount>", "<playcount>3</playcount>"))?;
    }
    let name = "update review: plan, bring back, plan again";
    let brought = results.time(name, 180_000, 1, |_| {
        let plan = export::plan::plan(vault, request.clone(), &())?;
        let brought = export::changes_back::from_plans(vault, slice::from_ref(&plan), &())?;
        drop(plan);
        if brought.changed_vault() {
            export::plan::plan(vault, request.clone(), &())?;
        }
        Ok(brought)
    })?;
    expect("games played once more", brought.played, games)
}

/// Adds lines for files of every game to the card's record, up to a million. Few of them are
/// there.
fn grow_record(vault: &Vault, card: &Path) -> Result<()> {
    let catalog = rusqlite::Connection::open(vault.root().join("library.sqlite"))?;
    let mut games = catalog.prepare("SELECT id, added_at FROM releases ORDER BY id")?;
    let games = games.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)));
    let games: Vec<(i64, String)> = games?.collect::<rusqlite::Result<_>>()?;
    let record = card.join(".retro-vault-sync/manifest.tsv");
    let mut text = fs::read_to_string(&record)?;
    let lines = text.lines().count() as u64 - 1;
    for line in 0..FILES - lines {
        let (id, added_at) = &games[line as usize % games.len()];
        let game = format!("{}/{id}/{added_at}", vault.id());
        let line = format!("{:064}\t1\t0\t\t{game}\tes-de-linux\tROMs/more/{id}/{line}.bin\n", 0);
        text.push_str(&line);
    }
    fs::write(record, text)?;
    Ok(())
}

fn check_work(root: &Path, results: &mut Results) -> Result<()> {
    let vault = Vault::create(root)?;
    let mut contents = Contents::new(&vault.catalog, SEED)?;
    contents.add_games(&vault.catalog, 0..GAMES / SMALL)?;
    vault.catalog.batch(|| contents.finish(&vault.catalog, FILES / SMALL as u64))?;
    library::write_files(&vault, false)?;
    let wrong = (contents.missing.len() as u64, contents.changed.len() as u64);
    let checked = results.time("health: quick check of 50,000 files", 30_000, 3, |_| {
        Ok(health::check(&vault, Depth::Quick, &())?)
    })?;
    expect("checked files", checked.files, contents.files)?;
    expect("missing and changed files", (checked.missing, checked.changed), wrong)?;

    let healthy = vault.catalog.files_after(0, 1000)?;
    let healthy = healthy.iter().filter(|file| file.status == Status::Available).take(100);
    for file in healthy {
        fs::write(vault.resolve(&file.path)?, "other bytes")?;
    }
    let checked = results.time("health: again after 100 changes", 30_000, 1, |_| {
        Ok(health::check(&vault, Depth::Quick, &())?)
    })?;
    expect("changed files", checked.changed, wrong.1 + 100)
}
