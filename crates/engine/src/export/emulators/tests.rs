use super::*;
use crate::backup;
use crate::catalog::files::FileKind;
use crate::catalog::system::SettingsUse;
use crate::drive::Volume;
use crate::export::destinations::{EmulatorFor, choose_emulator};
use crate::export::place::Look;
use crate::export::plan::build;
use crate::export::testing::{file, look, planned, single, whole, write};
use crate::export::warnings::{Cause, Warning};
use crate::export::{Answer, Chosen, Plan, State, What};
use crate::testing::{put, vault};
use crate::vault::Vault;
use crate::{Error, Result};
use formats::gamelist::{self, Dialect};
use formats::model::Field;
use formats::rules;
use formats::write::offer;
use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const KEPT: &str = ".retro-vault-sync/kept/original";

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

fn chosen(name: &str) -> Chosen {
    Chosen { name: name.into(), settings: None }
}

/// The console gets one emulator and Kite another one.
fn request(target: &str, card: &Path, kite: i64, console: &str, game: &str) -> Request {
    let mut request = whole(target, card, &["psx"]);
    request.emulators.consoles.insert("psx".into(), chosen(console));
    request.emulators.games.insert(kite, chosen(game));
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

#[test]
fn a_game_s_emulator_choice_wins_over_its_console_s_in_retrobat() {
    let settings = "<?xml version=\"1.0\"?>\n<config>\n\t<string name=\"global.retroachievements.password\" value=\"invented\" />\n</config>\n";
    let path = "emulationstation/.emulationstation/es_settings.cfg";
    let (_dir, vault, card, [kite, orbit]) = library(&[(path, settings)]);
    let request = request("retrobat", &card, kite, "mednafen/psx", "duckstation");
    let plan = planned(&vault, &request);
    // Its own checks follow the same order: only Orbit gets mednafen, which can't open it.
    let [warning] = warned(&plan, Cause::FileFormat)[..] else {
        panic!("{:#?}", plan.checks.warnings);
    };
    assert_eq!(warning.games, [orbit]);
    export(&vault, &request);

    let expected = settings.replace(
        "</config>",
        // The card shows only the core for a whole console.
        "\t<string name=\"psx.core\" value=\"psx\" />\n</config>",
    );
    assert_eq!(text(&card, path), expected);
    let list = list(&card, "roms/psx/gamelist.xml", "retrobat");
    assert_eq!(choice(&list, "Kite.chd"), pair("duckstation", None));
    assert_eq!(choice(&list, "Orbit.chd"), (None, None));
}

#[test]
fn an_emulator_choice_of_mednafen_for_a_chd_game_on_retrobat_is_warned_about() {
    let (_dir, vault, card, [kite, orbit]) = library(&[]);
    let mut request = whole("retrobat", &card, &["psx"]);
    request.emulators.games.insert(orbit, chosen("mednafen/psx"));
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

/// Kept core options of SwanStation and of another core.
fn kept_settings(vault: &Vault) {
    for (core, bytes) in [
        ("SwanStation", "swanstation_Console_Region = \"NTSC-U\"\n"),
        ("PCSX-ReARMed", "x = \"1\"\n"),
    ] {
        let path = format!("configs/retroarch/default/config/{core}/{core}.opt");
        let file = put(vault, FileKind::Settings, &path, bytes.as_bytes());
        let use_ = SettingsUse {
            emulator: format!("retroarch/{core}"),
            preset: "default".into(),
            kind: "core-options".into(),
            system: Some("psx".into()),
            release: None,
        };
        vault.catalog.add_settings_use(file, &use_).unwrap();
    }
}

/// RetroArch on its own, with its settings folder: its card shows that it reads and keeps them.
fn retroarch() -> Target {
    let target = rules::get("retroarch-linux").unwrap();
    Target { retroarch: Some(".config/retroarch".into()), ..target.clone() }
}

fn planned_for(vault: &Vault, request: &Request, target: &Target) -> Plan {
    let look = Look { target: Cow::Owned(target.clone()), ..look(request, "msdos") };
    build(vault, request.clone(), look, &()).unwrap()
}

#[test]
fn an_emulator_choice_saves_a_settings_file_before_it_changes() {
    let conf = "global.ratio=4/3\npsx.core=mednafen_psx\n";
    let (_dir, vault, card, _) = library(&[("system/batocera.conf", conf)]);
    kept_settings(&vault);
    let mut request = whole("batocera", &card, &["psx"]);
    let with_settings =
        Chosen { settings: Some("default".into()), ..chosen("libretro/swanstation") };
    request.emulators.consoles.insert("psx".into(), with_settings);

    // The plan shows the file that changes, and why the kept settings stay in the vault.
    let plan = planned(&vault, &request);
    let changed = file(&plan, "system/batocera.conf");
    assert_eq!((changed.what, changed.state), (What::List, State::Updated));
    assert!(plan.files.iter().all(|file| file.what != What::Settings));
    let (folder, why) = plan.notes.iter().find(|(_, why)| why.contains("kept settings")).unwrap();
    assert_eq!(folder, "system/configs/retroarch");
    assert!(why.contains("A test on a device has to show it first."), "{why}");

    export(&vault, &request);
    assert_eq!(text(&card, &format!("{KEPT}/system/batocera.conf")), conf);
    let new = text(&card, "system/batocera.conf");
    assert!(new.starts_with("global.ratio=4/3\npsx.core=swanstation\n"), "{new}");
}

#[test]
fn an_emulator_choice_sends_kept_settings_to_retroarch_only_after_keeping_the_old_file() {
    let on_card = ".config/retroarch/config/SwanStation/SwanStation.opt";
    let theirs = "swanstation_Console_Region = \"PAL\"\n";
    let (_dir, vault, card, _) = library(&[(on_card, theirs)]);
    kept_settings(&vault);
    let target = retroarch();
    let sets = settings_sets(&vault.catalog, &target, "psx", "libretro/swanstation").unwrap();
    assert_eq!(sets, ["default"]);
    let mut request = whole("retroarch-linux", &card, &["psx"]);
    request.root_on_device = Some("/home/ada".into());
    let with_settings =
        Chosen { settings: Some("default".into()), ..chosen("libretro/swanstation") };
    request.emulators.consoles.insert("psx".into(), with_settings);

    // Only the settings of SwanStation go along, and someone else's file needs a yes.
    let plan = planned_for(&vault, &request, &target);
    let settings = plan.files.iter().filter(|file| file.what == What::Settings);
    assert_eq!(settings.map(|file| file.path.as_str()).collect::<Vec<_>>(), [on_card]);
    assert_eq!(file(&plan, on_card).state, State::Conflicting);
    write(&vault, plan, &()).unwrap();
    assert_eq!(text(&card, on_card), theirs);

    let shown = file(&planned_for(&vault, &request, &target), on_card).shown.clone().unwrap();
    request.answers.insert(on_card.into(), Answer::Replace { shown });
    let (_, report) = write(&vault, planned_for(&vault, &request, &target), &()).unwrap();
    assert!(report.failed.is_empty(), "{:#?}", report.failed);
    assert_eq!(text(&card, on_card), "swanstation_Console_Region = \"NTSC-U\"\n");
    assert_eq!(text(&card, &format!("{KEPT}/{on_card}")), theirs);
    assert!(!card.join(".config/retroarch/config/PCSX-ReARMed").exists());
}

#[test]
fn an_emulator_choice_takes_no_settings_where_no_source_shows_them_kept() {
    let why = |id: &str, name: &str| why_no_settings(rules::get(id).unwrap(), "psx", name);
    assert!(why("retrobat", "libretro/swanstation").unwrap().contains("every start"));
    assert!(why("es-de-linux", "SwanStation").unwrap().contains("device"));
    assert!(why("batocera", "libretro/swanstation").unwrap().contains("device"));
    assert!(why("onion", "libretro/swanstation").unwrap().contains("device"));
    assert!(why("batocera", "duckstation").unwrap().contains("cores only"));
    assert_eq!(why_no_settings(&retroarch(), "psx", "libretro/swanstation"), None);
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
    kept_settings(&vault);
    let id = remembered(&vault, &card, &["batocera", "arkos", "retrobat"]);
    let choose = |app: &str, of: EmulatorFor, chosen: Option<Chosen>| {
        choose_emulator(&vault, id, app, of, chosen)
    };
    let psx = || EmulatorFor::Console("psx".into());
    choose("batocera", psx(), Some(chosen("libretro/swanstation"))).unwrap();
    choose("retrobat", psx(), Some(chosen("mednafen/psx"))).unwrap();
    choose("batocera", EmulatorFor::Game(kite), Some(chosen("duckstation"))).unwrap();
    choose("arkos", EmulatorFor::Game(kite), Some(chosen("retroarch/swanstation"))).unwrap();

    // Only what the target lists, in its own words, and settings that the vault has.
    let why = refused(choose("batocera", psx(), Some(chosen("SwanStation"))));
    assert_eq!(why, "Batocera doesn't list SwanStation for this console");
    assert!(
        refused(choose("arkos", psx(), Some(chosen("retroarch/swanstation"))))
            .contains("whole console")
    );
    let with_settings =
        Chosen { settings: Some("default".into()), ..chosen("libretro/swanstation") };
    assert!(refused(choose("batocera", psx(), Some(with_settings))).contains("device"));
    let standalone = Chosen { settings: Some("default".into()), ..chosen("duckstation") };
    assert!(refused(choose("batocera", psx(), Some(standalone))).contains("cores only"));
    // RetroBat's whole console takes only a core, and DuckStation has none there.
    let why = refused(choose("retrobat", psx(), Some(chosen("duckstation"))));
    assert!(why.contains("Choose it for single games."), "{why}");
    choose("retrobat", EmulatorFor::Game(kite), Some(chosen("duckstation"))).unwrap();

    backup::take(&vault).unwrap();
    choose("batocera", psx(), None).unwrap();
    let root = vault.root().to_path_buf();
    let found = backup::list(&root).unwrap().remove(0);
    drop(vault);
    let vault = backup::restore(&root, &found).unwrap();
    let apps = vault.catalog.destination(id).unwrap().apps;
    assert_eq!(apps[0].emulators.consoles["psx"], chosen("libretro/swanstation"));
    assert_eq!(apps[2].emulators.consoles["psx"], chosen("mednafen/psx"));
    assert_eq!(apps[0].emulators.games[&kite], chosen("duckstation"));
    assert_eq!(apps[1].emulators.games[&kite], chosen("retroarch/swanstation"));
}
