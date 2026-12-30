//! Only a part: systems, lists and single games as one selection.

use super::arcade_import::{library, sets};
use super::*;
use crate::import::match_certainty::Matcher;
use crate::import::plan::Blocker;
use crate::import::selection::{Status, Take};
use crate::import::source::FoundGame;
use crate::reference::Reference;
use crate::testing::vault;
use fixtures::{Snapshot, bytes, disc, rom, tree, zip};
use std::time::{Duration, Instant};
use tempfile::tempdir;

/// A Batocera card with three systems, one favourite, a collection across two systems and a
/// BIOS that only PlayStation games need.
fn card(root: &Path) -> Source {
    let list = |games: &[(&str, bool)]| {
        let games = games.iter().map(|(name, favourite)| {
            let favourite = if *favourite { "<favorite>true</favorite>" } else { "" };
            format!("<game><path>./{name}</path>{favourite}</game>")
        });
        format!("<gameList>{}</gameList>", games.collect::<String>())
    };
    tree(
        root,
        &[
            ("batocera.conf", b"system.language=en_US\n"),
            ("system/batocera.conf", b"system.language=en_US\n"),
            ("roms/snes/Orbit.sfc", &rom::snes(1, false)),
            ("roms/snes/Comet.sfc", &rom::snes(2, false)),
            (
                "roms/snes/gamelist.xml",
                list(&[("Orbit.sfc", false), ("Comet.sfc", true)]).as_bytes(),
            ),
            ("roms/gb/Pebble.gb", &rom::gb(3)),
            ("roms/gb/Drift.gb", &rom::gb(4)),
            ("roms/gb/gamelist.xml", list(&[("Pebble.gb", false), ("Drift.gb", false)]).as_bytes()),
            ("roms/psx/Voyage.chd", &disc::chd(5, b"CHT2", None)),
            ("roms/psx/gamelist.xml", list(&[("Voyage.chd", false)]).as_bytes()),
            ("bios/scph5502.bin", &bytes(6, 4096)),
            ("system/configs/retroarch/config/Snes9x/snes.cfg", b"video_scale = \"3\""),
            (
                "system/configs/emulationstation/collections/custom-Trip.cfg",
                b"./roms/snes/Orbit.sfc\n./roms/gb/Pebble.gb\n",
            ),
        ],
    );
    read(root)
}

fn key(source: &Source, name: &str) -> String {
    let game = source.games.iter().find(|game| game.name == name);
    game.unwrap_or_else(|| panic!("no {name}")).key().to_string()
}

/// What the window ticks: the games of a group, of a list from every system, or single games.
#[derive(Clone, Copy)]
enum Pick<'a> {
    System(&'a str),
    List(&'a str),
    Games(&'a [String]),
}

/// Ticks games of Only a part, or unticks them with `on` false, as the window does.
fn pick(choices: &mut Choices, source: &Source, pick: Pick, on: bool) {
    let games = &source.games;
    let keys: Vec<&str> = match pick {
        Pick::System(id) => {
            let of_group = |game: &&FoundGame| source.groups[game.group].id == id;
            games.iter().filter(of_group).map(FoundGame::key).collect()
        }
        Pick::List(id) => {
            let list = source.lists.iter().find(|list| list.id == id).unwrap();
            list.games.iter().map(|&index| games[index].key()).collect()
        }
        Pick::Games(keys) => keys.iter().map(String::as_str).collect(),
    };
    let picked = choices.picked.get_or_insert_default();
    for key in keys {
        if on {
            picked.insert(key.to_string());
        } else {
            picked.remove(key);
        }
    }
}

/// Only a part, with nothing chosen at first.
fn only(source: &Source, picks: &[Pick]) -> Choices {
    let mut choices = Choices { picked: Some(Default::default()), ..Choices::default() };
    for one in picks {
        pick(&mut choices, source, *one, true);
    }
    choices
}

fn group<'a>(plan: &'a ImportPlan, folder: &str) -> &'a plan::PlannedGroup {
    plan.groups.iter().find(|group| group.folder == folder).unwrap()
}

fn list<'a>(plan: &'a ImportPlan, id: &str) -> &'a plan::PlannedList {
    plan.lists.iter().find(|list| list.id == id).unwrap()
}

/// Whether the plan takes the game with this title, and why.
fn take(source: &Source, plan: &ImportPlan, title: &str) -> Take {
    let at = source.games.iter().position(|game| plan::title(game) == title);
    plan.taken[at.unwrap_or_else(|| panic!("no {title}"))]
}

#[test]
fn the_favourites_and_custom_collections_are_offered_with_their_number_of_games() {
    let dir = tempdir().unwrap();
    let source = card(dir.path());
    let plan = planned(&source, &Choices::default(), None);
    let lists: Vec<_> =
        plan.lists.iter().map(|l| (l.id.as_str(), l.name.as_str(), l.games)).collect();
    assert_eq!(lists, [("favourites", "", 1), ("collection/Trip", "Trip", 2)]);
}

#[test]
fn nothing_is_chosen_at_first_and_one_custom_collection_brings_its_games_from_every_system() {
    let dir = tempdir().unwrap();
    let source = card(dir.path());
    let before = Snapshot::take(dir.path());
    let nothing = planned(&source, &only(&source, &[]), None);
    assert_eq!((nothing.new_games, nothing.left_out_games), (0, 5));
    assert!(nothing.blockers.contains(&Blocker::NothingNew));
    assert!(nothing.settings.is_empty(), "settings come with the first game");

    let choices = only(&source, &[Pick::List("collection/Trip")]);
    let plan = planned(&source, &choices, None);
    assert_eq!((plan.new_games, plan.left_out_games), (2, 3));
    assert_eq!((group(&plan, "snes").chosen, group(&plan, "gb").chosen), (1, 1));
    assert!(plan.system_files.is_empty(), "no game of the collection needs the BIOS");
    let settings = dir.path().join("system/configs/retroarch/config/Snes9x/snes.cfg");
    assert_eq!(plan.settings, [settings]);

    let (_vault_dir, vault) = vault();
    let report = start(&vault, &source, &choices, &()).unwrap();
    assert_eq!(report.games_added, 2);
    assert_eq!(titles(&vault), ["Orbit", "Pebble"]);
    assert!(vault.catalog.system_files().unwrap().is_empty());
    assert!(before.diff(&Snapshot::take(dir.path())).is_empty());
}

#[test]
fn a_chosen_game_brings_the_system_files_of_its_system() {
    let dir = tempdir().unwrap();
    let source = card(dir.path());
    let everything = planned(&source, &Choices::default(), None);
    assert_eq!(everything.system_files, [dir.path().join("bios/scph5502.bin")]);

    let voyage = [key(&source, "Voyage.chd")];
    let choices = only(&source, &[Pick::Games(&voyage)]);
    assert_eq!(planned(&source, &choices, None).system_files, everything.system_files);
    let (_vault_dir, vault) = vault();
    start(&vault, &source, &choices, &()).unwrap();
    assert_eq!(titles(&vault), ["Voyage"]);
    assert_eq!(vault.catalog.system_files().unwrap().len(), 1);
}

#[test]
fn an_arcade_game_brings_the_sets_it_needs_also_when_they_werent_ticked() {
    let dir = tempdir().unwrap();
    library(dir.path(), true);
    let source = read_with(dir.path(), None, &[sets("2")]);
    let before = Snapshot::take(dir.path());
    let clone = [key(&source, "orbitkj.zip")];
    let choices = only(&source, &[Pick::Games(&clone)]);
    let plan = planned(&source, &choices, None);
    let mut along = plan.along.clone();
    along.sort();
    assert_eq!(along, ["Orbit BIOS", "Orbit Kite (World)", "Orbit Sound"]);
    assert_eq!((plan.new_games, group(&plan, "arcade").chosen), (2, 2), "the BIOS isn't counted");
    let take = |title: &str| take(&source, &plan, title);
    assert_eq!(take("Orbit Kite (Japan)"), Take::Chosen);
    assert_eq!(take("Orbit Kite (World)"), Take::Along);
    assert_eq!(take("mystery.zip"), Take::Out);

    // Taking the parent out leaves it with the game that needs it.
    let mut fewer = choices.clone();
    pick(&mut fewer, &source, Pick::Games(&[key(&source, "orbitk.zip")]), false);
    assert_eq!(planned(&source, &fewer, None).along.len(), 3);

    let (_vault_dir, vault) = vault();
    start(&vault, &source, &choices, &()).unwrap();
    let mut files: Vec<String> =
        releases(&vault).iter().filter_map(|r| Some(r.entry()?.name.clone())).collect();
    files.sort();
    assert_eq!(files, ["orbbios.zip", "orbitk.zip", "orbitkj.zip", "orbsnd.zip"]);
    assert!(vault.catalog.problems().unwrap().is_empty(), "the clone has all it needs");
    assert!(vault.root().join("roms/arcade/orbitk/orbitk.chd").is_file(), "with the disk");
    assert!(before.diff(&Snapshot::take(dir.path())).is_empty());
}

/// On the route without new games, a clone that stays in the source doesn't bring its parent
/// along, even though the vault has the parent.
#[test]
fn a_game_that_stays_in_the_source_brings_nothing_along() {
    let dir = tempdir().unwrap();
    library(dir.path(), true);
    let source = read_with(dir.path(), None, &[sets("2")]);
    let (_vault_dir, vault) = vault();
    start(&vault, &source, &only(&source, &[Pick::Games(&[key(&source, "orbitk.zip")])]), &())
        .unwrap();

    let clone = [key(&source, "orbitkj.zip")];
    let choices = Choices { no_new_games: true, ..only(&source, &[Pick::Games(&clone)]) };
    let plan = planned(&source, &choices, Some(&vault));
    let take = |title: &str| take(&source, &plan, title);
    assert_eq!((take("Orbit Kite (Japan)"), take("Orbit Kite (World)")), (Take::Stays, Take::Out));
}

#[test]
fn taking_a_game_out_in_one_view_takes_it_out_of_the_others_with_partial_ticks() {
    let dir = tempdir().unwrap();
    let source = card(dir.path());
    let mut choices = only(&source, &[Pick::System("snes"), Pick::List("collection/Trip")]);
    let plan = planned(&source, &choices, None);
    assert_eq!(plan.new_games, 3, "Orbit is in both and counts once");
    assert_eq!((group(&plan, "snes").chosen, group(&plan, "snes").games), (2, 2));
    assert_eq!((list(&plan, "favourites").chosen, list(&plan, "collection/Trip").chosen), (1, 2));

    pick(&mut choices, &source, Pick::Games(&[key(&source, "Orbit.sfc")]), false);
    let plan = planned(&source, &choices, None);
    assert_eq!(plan.new_games, 2);
    assert_eq!((group(&plan, "snes").chosen, group(&plan, "snes").games), (1, 2));
    let trip = list(&plan, "collection/Trip");
    assert_eq!((trip.chosen, trip.games), (1, 2));
    assert_eq!(list(&plan, "favourites").chosen, 1);
    assert_eq!(take(&source, &plan, "Orbit"), Take::Out);

    pick(&mut choices, &source, Pick::System("gb"), false);
    let plan = planned(&source, &choices, None);
    assert_eq!((list(&plan, "collection/Trip").chosen, plan.new_games), (0, 1));
}

#[test]
fn every_game_is_listed_with_its_file_and_the_vault_game_it_is_and_all_new_ones_can_be_ticked() {
    let dir = tempdir().unwrap();
    let source = card(dir.path());
    let (_vault_dir, vault) = vault();
    start(&vault, &source, &only(&source, &[Pick::Games(&[key(&source, "Comet.sfc")])]), &())
        .unwrap();
    let choices = only(&source, &[]);
    let compared = compare(&source, &vault, &()).unwrap();
    let rows = games(&source, &choices, Some(&compared));
    let comet = releases(&vault)[0].id;
    let listed: Vec<_> = rows
        .iter()
        .map(|row| (row.group.as_str(), row.file.as_str(), row.status, row.vault_game))
        .collect();
    assert_eq!(
        listed,
        [
            ("gb", "Pebble.gb", Status::New, None),
            ("gb", "Drift.gb", Status::New, None),
            ("psx", "Voyage.chd", Status::New, None),
            ("snes", "Orbit.sfc", Status::New, None),
            ("snes", "Comet.sfc", Status::InVault, Some(comet)),
        ]
    );
    assert_eq!(rows[0].id, key(&source, "Pebble.gb"), "the key that `picked` holds");

    // The window searches and filters the list itself, and ticks all that it shows.
    let keys: Vec<String> =
        rows.into_iter().filter(|row| row.status == Status::New).map(|row| row.id).collect();
    let mut all_new = choices.clone();
    pick(&mut all_new, &source, Pick::Games(&keys), true);
    let plan = planned(&source, &all_new, Some(&vault));
    assert_eq!((plan.new_games, plan.existing_games), (4, 0));
}

#[test]
fn each_game_says_whether_it_is_new_in_the_vault_or_familiar_and_each_system_how_many_are_in_it() {
    let (dir, other) = (tempdir().unwrap(), tempdir().unwrap());
    let source = card(dir.path());
    let (_vault_dir, vault) = vault();
    start(&vault, &source, &only(&source, &[Pick::Games(&[key(&source, "Comet.sfc")])]), &())
        .unwrap();
    // Another file with the same title.
    tree(other.path(), &[("gb/Drift.gb", &rom::gb(40))]);
    import(&vault, &read(other.path()));

    let compared = compare(&source, &vault, &()).unwrap();
    let rows = games(&source, &Choices::default(), Some(&compared));
    let status = |title: &str| rows.iter().find(|row| row.title == title).unwrap().status;
    assert_eq!(status("Comet"), Status::InVault);
    assert_eq!(status("Drift"), Status::Familiar);
    assert_eq!(status("Orbit"), Status::New);
    let plan = planned(&source, &Choices::default(), Some(&vault));
    assert_eq!((group(&plan, "snes").existing_games, group(&plan, "gb").existing_games), (1, 0));
    assert_eq!((plan.new_games, plan.existing_games, plan.familiar_games), (4, 1, 1));
}

#[test]
fn a_game_called_not_the_same_no_longer_looks_familiar() {
    let (dir, other) = (tempdir().unwrap(), tempdir().unwrap());
    let source = card(dir.path());
    let (_vault_dir, vault) = vault();
    tree(other.path(), &[("gb/Drift.gb", &rom::gb(40))]);
    import(&vault, &read(other.path()));
    let drift = source.games.iter().position(|game| game.name == "Drift.gb").unwrap();
    let theirs = releases(&vault).into_iter().find(|r| r.title() == "Drift").unwrap();
    let reference = Reference::none();
    let matcher = Matcher::new(&vault.catalog, &reference).unwrap();
    // Only a part offers only the chosen games for Check matches.
    assert!(matcher.side(&source, drift, &only(&source, &[]), &()).unwrap().is_none());
    let side = matcher.side(&source, drift, &Choices::default(), &()).unwrap().unwrap();
    matcher.not_the_same(theirs.id, &side).unwrap();

    let compared = compare(&source, &vault, &()).unwrap();
    let rows = games(&source, &Choices::default(), Some(&compared));
    let row = rows.iter().find(|row| row.title == "Drift").unwrap();
    assert_eq!(row.status, Status::New);
}

/// `.fds` games often lie among the NES games, and need the system file of the disk system.
#[test]
fn a_cartridge_of_a_related_console_brings_the_system_files_of_its_own_console() {
    let dir = tempdir().unwrap();
    card(dir.path());
    let mut disk = b"FDS\x1a".to_vec();
    disk.extend(bytes(7, 65_500));
    tree(
        dir.path(),
        &[
            ("roms/nes/Kite.fds", &disk),
            ("roms/nes/gamelist.xml", b"<gameList><game><path>./Kite.fds</path></game></gameList>"),
            ("bios/disksys.rom", &bytes(8, 8192)),
        ],
    );
    let source = read(dir.path());
    let kite = [key(&source, "Kite.fds")];
    let plan = planned(&source, &only(&source, &[Pick::Games(&kite)]), None);
    assert_eq!(plan.system_files, [dir.path().join("bios/disksys.rom")]);
}

/// Neo Geo games in an arcade folder name the BIOS archive that lies with the system files.
#[test]
fn an_arcade_game_brings_the_bios_archive_it_names_from_the_system_files() {
    let dir = tempdir().unwrap();
    card(dir.path());
    let rom = |name: &str, merge: bool| {
        let crc = crc32fast::hash(name.as_bytes());
        let merge = if merge { format!(r#" merge="{name}""#) } else { String::new() };
        format!(r#"<rom name="{name}"{merge} size="{}" crc="{crc:08x}"/>"#, name.len())
    };
    let dat = format!(
        r#"<datafile><header><name>Invented</name><version>1</version></header>
        <game name="kite" romof="neogeo"><description>Kite (World)</description>{}{}</game>
        <game name="neogeo" isbios="yes"><description>Neo Geo</description>{}</game></datafile>"#,
        rom("kite.bin", false),
        rom("sfix.sfix", true),
        rom("sfix.sfix", false),
    );
    let list = SetList::read(dat.as_bytes()).unwrap();
    let set = |name: &str| zip(&[(name, name.as_bytes())]);
    tree(
        dir.path(),
        &[("roms/arcade/kite.zip", &set("kite.bin")), ("bios/neogeo.zip", &set("sfix.sfix"))],
    );
    let source = read_with(dir.path(), None, &[list]);
    let neogeo = dir.path().join("bios/neogeo.zip");
    assert!(planned(&source, &Choices::default(), None).system_files.contains(&neogeo));
    let kite = [key(&source, "kite.zip")];
    let plan = planned(&source, &only(&source, &[Pick::Games(&kite)]), None);
    assert!(plan.system_files.contains(&neogeo), "{:?}", plan.system_files);
    assert!(!plan.system_files.contains(&dir.path().join("bios/scph5502.bin")));
}

/// Folders such as `arcade/` and `cps/` hold games of one system.
#[test]
fn a_clone_brings_its_parent_from_another_folder_of_its_system() {
    let dir = tempdir().unwrap();
    library(&dir.path().join("Sets"), true);
    std::fs::rename(dir.path().join("Sets/arcade"), dir.path().join("cps")).unwrap();
    std::fs::create_dir(dir.path().join("arcade")).unwrap();
    std::fs::rename(dir.path().join("cps/orbitkj.zip"), dir.path().join("arcade/orbitkj.zip"))
        .unwrap();
    std::fs::remove_dir(dir.path().join("Sets")).unwrap();
    let source = read_with(dir.path(), None, &[sets("2")]);
    let clone = [key(&source, "orbitkj.zip")];
    let choices = only(&source, &[Pick::Games(&clone)]);
    let plan = planned(&source, &choices, None);
    assert_eq!(plan.along.len(), 3, "{:?}", plan.along);

    let (_vault_dir, vault) = vault();
    start(&vault, &source, &choices, &()).unwrap();
    assert!(vault.catalog.problems().unwrap().is_empty(), "the clone has all it needs");
    let again = read_with(dir.path(), None, &[sets("2")]);
    let plan = planned(&again, &only(&again, &[Pick::Games(&clone)]), Some(&vault));
    assert!(plan.along.is_empty(), "the vault has them: {:?}", plan.along);
}

#[test]
fn a_folder_that_is_left_out_gives_no_sets_to_the_games_of_another() {
    let dir = tempdir().unwrap();
    library(&dir.path().join("Sets"), true);
    std::fs::rename(dir.path().join("Sets/arcade"), dir.path().join("cps")).unwrap();
    std::fs::create_dir(dir.path().join("arcade")).unwrap();
    std::fs::rename(dir.path().join("cps/orbitkj.zip"), dir.path().join("arcade/orbitkj.zip"))
        .unwrap();
    std::fs::remove_dir(dir.path().join("Sets")).unwrap();
    let source = read_with(dir.path(), None, &[sets("2")]);
    let cps =
        plan::GroupChoice { id: "cps".into(), system: Some("arcade".into()), included: false };
    let choices = Choices { groups: vec![cps], ..Choices::default() };
    let plan = planned(&source, &choices, None);
    assert!(plan.along.is_empty(), "{:?}", plan.along);
    assert_eq!(plan.new_games, 1);

    let (_vault_dir, vault) = vault();
    start(&vault, &source, &choices, &()).unwrap();
    let names: Vec<String> =
        releases(&vault).iter().filter_map(|r| Some(r.entry()?.name.clone())).collect();
    assert_eq!(names, ["orbitkj.zip"]);
    assert!(!vault.catalog.problems().unwrap().is_empty(), "the clone lacks its parent");
}

#[test]
fn an_unknown_folder_is_asked_for_only_when_one_of_its_games_is_chosen() {
    let dir = tempdir().unwrap();
    tree(dir.path(), &[("gb/Orbit.gb", &rom::gb(1)), ("Shelf/Ant.bin", b"Ant")]);
    let source = read(dir.path());
    let orbit = [key(&source, "Orbit.gb")];
    let mut choices = only(&source, &[Pick::Games(&orbit)]);
    let plan = planned(&source, &choices, None);
    assert!(!plan.blockers.contains(&Blocker::Question));
    assert!(!group(&plan, "Shelf").question);

    pick(&mut choices, &source, Pick::System("Shelf"), true);
    let plan = planned(&source, &choices, None);
    assert!(plan.blockers.contains(&Blocker::Question));
    assert!(group(&plan, "Shelf").question);

    // Leave it out.
    let shelf = plan::GroupChoice { id: "Shelf".into(), system: None, included: false };
    choices.groups.push(shelf);
    let plan = planned(&source, &choices, None);
    assert!(!plan.blockers.contains(&Blocker::Question));
    assert_eq!(plan.new_games, 1);
}

#[test]
fn a_second_import_remembers_what_was_left_out_and_the_answers_for_unknown_folders() {
    let dir = tempdir().unwrap();
    tree(
        dir.path(),
        &[
            ("gb/Orbit.gb", &rom::gb(1)),
            ("gb/Tide.gb", &rom::gb(2)),
            ("Shelf/Ant.bin", b"Ant"),
            ("Box/Bee.bin", b"Bee"),
        ],
    );
    let source = read(dir.path());
    let (_vault_dir, vault) = vault();
    assert_eq!(remembered(&source, &vault).unwrap(), Choices::default());
    let picks = [key(&source, "Orbit.gb"), key(&source, "Ant.bin")];
    let mut choices = only(&source, &[Pick::Games(&picks)]);
    let answers = vec![
        plan::GroupChoice { id: "Box".into(), system: None, included: false },
        plan::GroupChoice { id: "Shelf".into(), system: Some("atari2600".into()), included: true },
    ];
    // The window sends every folder, also those that the source names.
    let known = plan::GroupChoice { id: "gb".into(), system: Some("gb".into()), included: true };
    choices.groups = [answers.clone(), vec![known]].concat();
    start(&vault, &source, &choices, &()).unwrap();
    assert_eq!(titles(&vault), ["Ant", "Orbit"]);

    tree(dir.path(), &[("gb/Wave.gb", &rom::gb(3))]);
    let again = read(dir.path());
    let next = remembered(&again, &vault).unwrap();
    assert_eq!(next.left_out, [key(&again, "Tide.gb")].into());
    let mut remembered_answers = next.groups.clone();
    remembered_answers.sort_by(|a, b| a.id.cmp(&b.id));
    assert_eq!(remembered_answers, answers);
    assert_eq!(next.picked, None, "the route Everything is the usual one");

    // The window starts Only a part with what was left out unticked, and the rest ticked.
    let keys = again.games.iter().map(FoundGame::key);
    let kept = keys.filter(|key| !next.left_out.contains(*key)).map(str::to_string).collect();
    let part = Choices { picked: Some(kept), ..next.clone() };
    let plan = planned(&again, &part, Some(&vault));
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    assert_eq!((plan.new_games, plan.existing_games), (1, 2));
    let take = |title: &str| take(&again, &plan, title);
    assert_eq!((take("Tide"), take("Wave"), take("Bee")), (Take::Out, Take::Chosen, Take::Out));
    // Taking one out leaves the others ticked.
    let mut fewer = part.clone();
    pick(&mut fewer, &again, Pick::Games(&[key(&again, "Wave.gb")]), false);
    assert_eq!(planned(&again, &fewer, Some(&vault)).existing_games, 2);

    // Everything takes all games again, and leaves out only the folder left out.
    let plan = planned(&again, &next, Some(&vault));
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    assert_eq!((plan.new_games, plan.existing_games), (2, 2));
    start(&vault, &again, &next, &()).unwrap();
    assert_eq!(titles(&vault), ["Ant", "Orbit", "Tide", "Wave"]);
    let after = remembered(&read(dir.path()), &vault).unwrap();
    assert!(after.left_out.is_empty());
    assert_eq!(after.groups.len(), 2);
}

#[test]
fn a_known_folder_that_was_left_out_once_comes_in_by_itself_next_time() {
    let dir = tempdir().unwrap();
    tree(dir.path(), &[("gb/Orbit.gb", &rom::gb(1)), ("nes/Tide.nes", &rom::nes(2))]);
    let source = read(dir.path());
    let (_vault_dir, vault) = vault();
    let gb = plan::GroupChoice { id: "gb".into(), system: Some("gb".into()), included: false };
    let choices = Choices { groups: vec![gb], ..Choices::default() };
    start(&vault, &source, &choices, &()).unwrap();
    assert_eq!(titles(&vault), ["Tide"]);

    let next = remembered(&source, &vault).unwrap();
    assert_eq!(next, Choices::default());
    assert_eq!(planned(&source, &next, Some(&vault)).new_games, 1);
}

/// 100 systems with 200 games each and six lists of 500, as the wizard is designed for. A change
/// works on what was read, so the time grows with the games and not with the files.
#[test]
fn with_20000_games_a_change_shows_its_new_numbers_within_half_a_second() {
    let dir = tempdir().unwrap();
    tree(dir.path(), &[("gb/Orbit.gb", &rom::gb(1))]);
    let mut source = read(dir.path());
    let template = source.games[0].clone();
    let base = source.groups[0].clone();
    let (mut found, mut groups, mut known) = (Vec::new(), Vec::new(), Vec::new());
    for system in 0..100 {
        let folder = format!("gb{system}");
        groups.push(source::Group { id: folder.clone(), folder: folder.clone(), ..base.clone() });
        for number in 0..200 {
            let mut game = template.clone();
            game.group = system;
            game.name = format!("Game {number} of {system}.gb");
            game.entries[0].key = format!("{folder}/{}", game.name);
            for part in game.parts.iter_mut().filter_map(|part| part.file.as_mut()) {
                part.path = dir.path().join(&folder).join(&game.name);
            }
            let in_vault = number % 10 == 0;
            known.push(again::ComparedGame {
                systems: if in_vault { vec!["gb".into()] } else { Vec::new() },
                releases: if in_vault { vec![number as i64 + 1] } else { Vec::new() },
                parts: vec![in_vault; game.parts.len()],
                same_title: if number % 10 == 1 { vec!["gb".into()] } else { Vec::new() },
                ..again::ComparedGame::default()
            });
            found.push(game);
        }
    }
    source.lists = (0..6)
        .map(|n| source::SourceList {
            id: format!("collection/List {n}"),
            name: format!("List {n}"),
            games: (n * 3000..n * 3000 + 500).collect(),
        })
        .collect();
    (source.games, source.groups) = (found, groups);
    let compared = again::Compared { games: known, ..again::Compared::default() };
    let goal = Goal { compared: Some(&compared), ..Goal::default() };
    let mut choices = only(&source, &[Pick::List("collection/List 2")]);

    let mut fastest = Duration::MAX;
    for round in 0..3 {
        let started = Instant::now();
        pick(&mut choices, &source, Pick::System("gb42"), round % 2 == 0);
        let plan = plan(&source, &choices, &goal).unwrap();
        let shown = games(&source, &choices, Some(&compared));
        fastest = fastest.min(started.elapsed());
        assert_eq!(shown.len(), 20_000);
        let (chosen, expected) =
            (group(&plan, "gb42").chosen, if round % 2 == 0 { 200 } else { 0 });
        assert_eq!((chosen, list(&plan, "collection/List 2").chosen), (expected, 500));
        assert_eq!(plan.familiar_games, 50 + expected / 10);
    }
    println!("a change among 20,000 games: {fastest:?}");
    // The best of three, because other work on the computer only makes a round slower.
    assert!(fastest < Duration::from_millis(500), "{fastest:?}");
}
