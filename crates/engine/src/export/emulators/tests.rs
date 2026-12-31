use crate::backup;
use crate::drive::Volume;
use crate::export::destinations::{EmulatorFor, choose_emulator, remember_export};
use crate::export::testing::{file, planned, single, whole, write};
use crate::export::warnings::{Cause, Warning};
use crate::export::{Plan, Request, State, What};
use crate::testing::vault;
use crate::vault::Vault;
use crate::{Error, Result};
use formats::gamelist::{self, Dialect};
use formats::model::Field;
use formats::rules;
use formats::write::offer;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const KEPT: &str = ".retro-vault-sync/kept/original";

/// What the exports after the first one kept of this file, before they changed it.
fn kept_later(card: &Path, path: &str) -> Vec<String> {
    let exports = fs::read_dir(card.join(".retro-vault-sync/kept")).unwrap();
    let exports = exports.map(|entry| entry.unwrap().path()).filter(|e| !e.ends_with("original"));
    exports.filter_map(|export| fs::read_to_string(export.join(path)).ok()).collect()
}

/// Two PlayStation games in the vault, and a card with these files.
fn library(files: &[(&str, &str)]) -> (TempDir, Vault, PathBuf, [i64; 2]) {
    let (dir, vault) = vault();
    let games = ["Kite", "Orbit"].map(|title| single(&vault, "psx", title, "chd"));
    let card = dir.path().join("card");
    fs::create_dir_all(&card).unwrap();
    for (path, text) in files {
        fixtures::write(&card, path, text.as_bytes());
    }
    (dir, vault, card, games)
}

/// The console gets one emulator and Kite another one.
fn request(target: &str, card: &Path, kite: i64, console: &str, game: &str) -> Request {
    let mut request = whole(target, card, &["psx"]);
    request.emulators.consoles.insert("psx".into(), console.into());
    request.emulators.games.insert(kite, game.into());
    request
}

fn export(vault: &Vault, request: &Request) {
    let (_, report) = write(vault, planned(vault, request), &()).unwrap();
    assert!(report.failed.is_empty(), "{:#?}", report.failed);
}

fn text(card: &Path, path: &str) -> String {
    fs::read_to_string(card.join(path)).unwrap_or_else(|_| panic!("no {path}"))
}

fn list(card: &Path, path: &str, product: &str) -> gamelist::List {
    gamelist::read(text(card, path).as_bytes(), Dialect::of(product)).unwrap()
}

/// What the list chose for a game, as emulator and core.
fn choice(list: &gamelist::List, file: &str) -> (Option<String>, Option<String>) {
    let entry = list.entries.iter().find(|entry| entry.file == file).unwrap();
    let get = |field| entry.fields.get(&field).cloned().filter(|value| !value.is_empty());
    (get(Field::Emulator), get(Field::Core))
}

fn pair(emulator: &str, core: Option<&str>) -> (Option<String>, Option<String>) {
    (Some(emulator.into()), core.map(String::from))
}

fn warned(plan: &Plan, cause: Cause) -> Vec<&Warning> {
    plan.checks.warnings.iter().filter(|warning| warning.cause == cause).collect()
}

#[test]
fn an_emulator_choice_is_offered_in_the_words_of_each_target() {
    let es_de = offer(rules::get("es-de-linux").unwrap(), "psx").unwrap();
    assert!(es_de.emulators.contains(&"DuckStation (Standalone)"), "{es_de:?}");
    assert_eq!((es_de.usual, es_de.not_for_console), ("Beetle PSX", None));
    let batocera = offer(rules::get("batocera").unwrap(), "psx").unwrap();
    assert!(batocera.emulators.contains(&"libretro/swanstation"), "{batocera:?}");
    let retrobat = offer(rules::get("retrobat").unwrap(), "psx").unwrap();
    assert!(retrobat.emulators.contains(&"mednafen/psx"), "{retrobat:?}");
    // ArkOS keeps a game's choice in its list, and no source says where a console's goes.
    let arkos = offer(rules::get("arkos").unwrap(), "psx").unwrap();
    assert!(arkos.not_for_console.unwrap().contains("whole console"));
    // MinUI has no file for a choice at all.
    let minui = offer(rules::get("minui").unwrap(), "psx").unwrap_err();
    assert!(minui.starts_with("No source says where MinUI"), "{minui}");
}

#[test]
fn a_game_s_emulator_choice_wins_over_its_console_s_in_es_de() {
    let (_dir, vault, card, [kite, _]) = library(&[]);
    let request = request("es-de-linux", &card, kite, "SwanStation", "DuckStation (Standalone)");
    export(&vault, &request);
    // ES-DE takes a game's own label first, then the console's.
    let list = list(&card, "ES-DE/gamelists/psx/gamelist.xml", "es-de");
    assert_eq!(list.alternative_emulator.as_deref(), Some("SwanStation"));
    assert_eq!(choice(&list, "Kite.chd"), pair("DuckStation (Standalone)", None));
    assert_eq!(choice(&list, "Orbit.chd"), (None, None));
}

#[test]
fn a_game_s_emulator_choice_wins_over_its_console_s_in_batocera() {
    let conf = "global.retroachievements.password=invented\n";
    let (_dir, vault, card, [kite, _]) = library(&[("system/batocera.conf", conf)]);
    let request = request("batocera", &card, kite, "libretro/pcsx_rearmed", "libretro/swanstation");
    export(&vault, &request);
    // Batocera reads the line of a game before the line of its console.
    let expected = [
        conf,
        "psx.core=pcsx_rearmed\n",
        "psx.emulator=libretro\n",
        "psx[\"Kite.chd\"].core=swanstation\n",
        "psx[\"Kite.chd\"].emulator=libretro\n",
    ];
    assert_eq!(text(&card, "system/batocera.conf"), expected.concat());
}

const RETROBAT_SETTINGS: &str = "emulationstation/.emulationstation/es_settings.cfg";
const RETROBAT_OLD: &str = "<?xml version=\"1.0\"?>\n<config>\n\t<string name=\"global.retroachievements.password\" value=\"invented\" />\n</config>\n";

#[test]
fn a_game_s_emulator_choice_wins_over_its_console_s_in_retrobat() {
    let (_dir, vault, card, [kite, _]) = library(&[(RETROBAT_SETTINGS, RETROBAT_OLD)]);
    let request = request("retrobat", &card, kite, "libretro/swanstation", "duckstation");
    export(&vault, &request);

    let expected = RETROBAT_OLD.replace(
        "</config>",
        // The card shows only the core for a whole console.
        "\t<string name=\"psx.core\" value=\"swanstation\" />\n</config>",
    );
    assert_eq!(text(&card, RETROBAT_SETTINGS), expected);
    let list = list(&card, "roms/psx/gamelist.xml", "retrobat");
    assert_eq!(choice(&list, "Kite.chd"), pair("duckstation", None));
    assert_eq!(choice(&list, "Orbit.chd"), (None, None));
}

#[test]
fn an_emulator_choice_of_mednafen_on_retrobat_is_for_single_games_only() {
    // RetroBat takes the core of a whole console only with libretro, so `psx` would be its
    // core for Beetle PSX's place.
    let (_dir, vault, card, [kite, orbit]) = library(&[(RETROBAT_SETTINGS, RETROBAT_OLD)]);
    let offer = offer(rules::get("retrobat").unwrap(), "psx").unwrap();
    let (_, why) = offer.only_for_games.iter().find(|(name, _)| *name == "mednafen/psx").unwrap();
    assert!(why.ends_with("Choose mednafen/psx for single games."), "{why}");

    let mut request = whole("retrobat", &card, &["psx"]);
    request.emulators.consoles.insert("psx".into(), "mednafen/psx".into());
    request.emulators.games.insert(kite, "mednafen/psx".into());
    let plan = planned(&vault, &request);
    // Only Kite has it, so only Kite is warned about.
    let [warning] = warned(&plan, Cause::FileFormat)[..] else {
        panic!("{:#?}", plan.checks.warnings);
    };
    assert_eq!(warning.games, [kite]);
    assert!(!warning.games.contains(&orbit));
    assert!(plan.notes.iter().any(|(_, note)| note == why), "{:#?}", plan.notes);
    export(&vault, &request);
    assert_eq!(text(&card, RETROBAT_SETTINGS), RETROBAT_OLD);
}

#[test]
fn an_emulator_choice_of_mednafen_for_a_chd_game_on_retrobat_is_warned_about() {
    let (_dir, vault, card, [kite, orbit]) = library(&[]);
    let mut request = whole("retrobat", &card, &["psx"]);
    request.emulators.games.insert(orbit, "mednafen/psx".into());
    let plan = planned(&vault, &request);
    let [warning] = warned(&plan, Cause::FileFormat)[..] else {
        panic!("{:#?}", plan.checks.warnings);
    };
    assert_eq!(
        (warning.games.as_slice(), warning.text.as_str()),
        (&[orbit][..], "mednafen doesn't open .chd files.")
    );
    // RetroBat would drop the choice, so the list doesn't name it, and says why.
    assert!(plan.notes.iter().any(|(_, note)| note.contains("doesn't open .chd")));
    assert!(!warning.games.contains(&kite));
}

#[test]
fn an_emulator_choice_checks_system_files_for_the_chosen_emulator() {
    let (_dir, vault, card, [kite, orbit]) = library(&[]);
    // Beetle PSX, the usual one, needs a BIOS for both games.
    let usual = planned(&vault, &whole("es-de-linux", &card, &["psx"]));
    let [warning] = warned(&usual, Cause::SystemFile)[..] else { panic!() };
    assert_eq!(warning.games, [kite, orbit]);
    // SwanStation starts without one, DuckStation doesn't.
    let request = request("es-de-linux", &card, kite, "SwanStation", "DuckStation (Standalone)");
    let plan = planned(&vault, &request);
    let [warning] = warned(&plan, Cause::SystemFile)[..] else {
        panic!("{:#?}", plan.checks.warnings);
    };
    assert_eq!(warning.games, [kite]);
}

#[test]
fn an_emulator_choice_saves_a_settings_file_before_it_changes() {
    let conf = "global.ratio=4/3\npsx.core=mednafen_psx\n";
    let (_dir, vault, card, _) = library(&[("system/batocera.conf", conf)]);
    let mut request = whole("batocera", &card, &["psx"]);
    request.emulators.consoles.insert("psx".into(), "libretro/swanstation".into());

    // The plan shows the file that changes.
    let plan = planned(&vault, &request);
    let changed = file(&plan, "system/batocera.conf");
    assert_eq!((changed.what, changed.state), (What::List, State::Updated));

    export(&vault, &request);
    assert_eq!(text(&card, &format!("{KEPT}/system/batocera.conf")), conf);
    let new = text(&card, "system/batocera.conf");
    assert!(new.starts_with("global.ratio=4/3\npsx.core=swanstation\n"), "{new}");
}

fn remembered(vault: &Vault, card: &Path, apps: &[&str]) -> i64 {
    let volume = Volume { id: "card".into(), mount: PathBuf::new() };
    let apps: Vec<Request> = apps.iter().map(|target| whole(target, card, &[])).collect();
    vault
        .catalog
        .add_destination("Handheld", &volume, card, None, &apps, &Default::default())
        .unwrap()
}

fn refused(result: Result<()>) -> String {
    match result {
        Err(Error::Refused(why)) => why,
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_emulator_choice_belongs_to_a_remembered_destination_and_outlasts_a_restore() {
    let (_dir, vault, card, [kite, _]) = library(&[]);
    let id = remembered(&vault, &card, &["batocera", "arkos", "retrobat"]);
    let choose = |app: &str, of: EmulatorFor, name: Option<&str>| {
        choose_emulator(&vault, id, app, of, name.map(String::from))
    };
    let psx = || EmulatorFor::Console("psx".into());
    choose("batocera", psx(), Some("libretro/swanstation")).unwrap();
    choose("retrobat", psx(), Some("libretro/pcsx_rearmed")).unwrap();
    choose("batocera", EmulatorFor::Game(kite), Some("duckstation")).unwrap();
    choose("arkos", EmulatorFor::Game(kite), Some("retroarch/swanstation")).unwrap();

    // Only what the target lists, in its own words.
    let why = refused(choose("batocera", psx(), Some("SwanStation")));
    assert_eq!(why, "Batocera doesn't list SwanStation for this console");
    assert!(
        refused(choose("arkos", psx(), Some("retroarch/swanstation"))).contains("whole console")
    );
    // RetroBat's whole console takes only a core, and only with libretro.
    for name in ["duckstation", "mednafen/psx"] {
        let why = refused(choose("retrobat", psx(), Some(name)));
        assert!(why.ends_with(&format!("Choose {name} for single games.")), "{why}");
    }
    choose("retrobat", EmulatorFor::Game(kite), Some("mednafen/psx")).unwrap();

    backup::take(&vault).unwrap();
    choose("batocera", psx(), None).unwrap();
    let root = vault.root().to_path_buf();
    let found = backup::list(&root).unwrap().remove(0);
    drop(vault);
    let vault = backup::restore(&root, &found).unwrap();
    let apps = vault.catalog.destination(id).unwrap().apps;
    assert_eq!(apps[0].emulators.consoles["psx"], "libretro/swanstation");
    assert_eq!(apps[2].emulators.consoles["psx"], "libretro/pcsx_rearmed");
    assert_eq!(apps[0].emulators.games[&kite], "duckstation");
    assert_eq!(apps[1].emulators.games[&kite], "retroarch/swanstation");
    assert_eq!(apps[2].emulators.games[&kite], "mednafen/psx");
}

const CONF: &str = "system/batocera.conf";

/// Exports Batocera with a choice for the console and one for Kite, and remembers the
/// destination. Returns it, and the request that its app makes.
fn exported_and_remembered(vault: &Vault, card: &Path, kite: i64) -> (i64, Request) {
    let request = request("batocera", card, kite, "libretro/swanstation", "duckstation");
    remembered_after(vault, &request)
}

fn remembered_after(vault: &Vault, request: &Request) -> (i64, Request) {
    let (operation, report) = write(vault, planned(vault, request), &()).unwrap();
    assert!(report.failed.is_empty(), "{:#?}", report.failed);
    let id = remember_export(vault, operation, "Handheld").unwrap();
    (id, app(vault, id))
}

fn app(vault: &Vault, id: i64) -> Request {
    let app = vault.catalog.destination(id).unwrap().apps.remove(0);
    Request { scope: whole(&app.target, &app.root, &["psx"]).scope, ..app }
}

#[test]
fn an_emulator_choice_taken_back_is_unset_at_the_next_export() {
    let conf = "global.ratio=4/3\n";
    let (_dir, vault, card, [kite, _]) = library(&[(CONF, conf)]);
    let (id, request) = exported_and_remembered(&vault, &card, kite);
    let written = &request.emulators.written;
    assert_eq!(written["psx"], "libretro/swanstation", "{written:?}");
    assert_eq!(written["psx/Kite.chd"], "duckstation/", "{written:?}");

    choose_emulator(&vault, id, "batocera", EmulatorFor::Console("psx".into()), None).unwrap();
    choose_emulator(&vault, id, "batocera", EmulatorFor::Game(kite), None).unwrap();
    let request = app(&vault, id);
    // The plan shows the file that changes, and the export keeps it first.
    let plan = planned(&vault, &request);
    assert_eq!(file(&plan, CONF).state, State::Updated);
    let before = text(&card, CONF);
    export(&vault, &request);
    assert_eq!(kept_later(&card, CONF), [before]);
    // Batocera writes `auto` for nothing chosen.
    let expected =
        [conf, "psx.core=auto\n", "psx.emulator=auto\n", "psx[\"Kite.chd\"].emulator=auto\n"];
    assert_eq!(text(&card, CONF), expected.concat());
    // Nothing is left to take back.
    assert!(app(&vault, id).emulators.is_empty(), "{:?}", app(&vault, id).emulators);
    assert!(planned(&vault, &app(&vault, id)).is_up_to_date());
}

#[test]
fn an_emulator_choice_that_someone_changed_there_needs_a_yes() {
    let (_dir, vault, card, [kite, _]) = library(&[(CONF, "")]);
    let (id, request) = exported_and_remembered(&vault, &card, kite);
    let theirs = text(&card, CONF).replace("psx.core=swanstation", "psx.core=pcsx_rearmed");
    fs::write(card.join(CONF), &theirs).unwrap();

    let plan = planned(&vault, &request);
    let [changed] = &plan.changed_choices[..] else { panic!("{:#?}", plan.changed_choices) };
    assert_eq!((changed.key.as_str(), changed.path.as_str()), ("psx", CONF));
    assert_eq!(
        (changed.there.as_str(), changed.ours.as_str()),
        ("libretro/pcsx_rearmed", "libretro/swanstation")
    );
    let (_, note) = plan.notes.iter().find(|(_, note)| note.contains("pcsx_rearmed")).unwrap();
    assert!(note.contains("until you say yes"), "{note}");
    export(&vault, &request);
    assert_eq!(text(&card, CONF), theirs);

    let mut apps = vault.catalog.destination(id).unwrap().apps;
    apps[0].emulators.replace.insert("psx".into());
    vault.catalog.set_apps(id, &apps).unwrap();
    export(&vault, &app(&vault, id));
    assert!(text(&card, CONF).contains("psx.core=swanstation\n"));
    assert_eq!(kept_later(&card, CONF), [theirs]);
    // The yes is used up.
    let emulators = app(&vault, id).emulators;
    assert!(emulators.replace.is_empty());
    assert_eq!(emulators.written["psx"], "libretro/swanstation");
}

#[test]
fn an_emulator_choice_waits_for_the_settings_file_that_the_device_makes() {
    let (_dir, vault, card, [kite, _]) = library(&[]);
    let (id, request) = exported_and_remembered(&vault, &card, kite);
    // Nothing was written into a file that isn't there yet.
    assert!(!card.join(CONF).exists());
    assert!(request.emulators.written.is_empty(), "{:?}", request.emulators.written);

    // The device makes it at its first start, with its own values.
    fs::create_dir_all(card.join("system")).unwrap();
    fs::write(card.join(CONF), "global.ratio=4/3\n").unwrap();
    let request = app(&vault, id);
    let plan = planned(&vault, &request);
    assert!(plan.changed_choices.is_empty(), "{:#?}", plan.changed_choices);
    export(&vault, &request);
    let conf = text(&card, CONF);
    assert!(conf.contains("psx.core=swanstation\n"), "{conf}");
    assert!(conf.contains("psx[\"Kite.chd\"].emulator=duckstation\n"), "{conf}");
    assert_eq!(app(&vault, id).emulators.written["psx"], "libretro/swanstation");
}

#[test]
fn an_emulator_choice_in_a_file_left_alone_is_taken_back_once_it_can_be() {
    let (_dir, vault, card, [kite, _]) = library(&[(RETROBAT_SETTINGS, RETROBAT_OLD)]);
    let mut request = whole("retrobat", &card, &["psx"]);
    request.emulators.consoles.insert("psx".into(), "libretro/swanstation".into());
    let (id, _) = remembered_after(&vault, &request);
    let ours = text(&card, RETROBAT_SETTINGS);
    assert!(ours.contains("value=\"swanstation\""), "{ours}");

    // The file can't be read for a while, so the export leaves it alone.
    fs::write(card.join(RETROBAT_SETTINGS), "<config><string").unwrap();
    choose_emulator(&vault, id, "retrobat", EmulatorFor::Console("psx".into()), None).unwrap();
    // The game list changes at the same time, so the export writes something.
    let duckstation = Some("duckstation".to_string());
    choose_emulator(&vault, id, "retrobat", EmulatorFor::Game(kite), duckstation).unwrap();
    let plan = planned(&vault, &app(&vault, id));
    assert_eq!(file(&plan, RETROBAT_SETTINGS).state, State::Excluded);
    assert_eq!(file(&plan, "roms/psx/gamelist.xml").state, State::Updated);
    export(&vault, &app(&vault, id));
    assert_eq!(app(&vault, id).emulators.written["psx"], "swanstation");

    fs::write(card.join(RETROBAT_SETTINGS), &ours).unwrap();
    export(&vault, &app(&vault, id));
    assert_eq!(text(&card, RETROBAT_SETTINGS), ours.replace("\"swanstation\"", "\"\""));
    assert!(!app(&vault, id).emulators.written.contains_key("psx"));
}
