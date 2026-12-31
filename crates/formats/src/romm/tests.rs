use super::*;
use fixtures::tree;
use tempfile::{TempDir, tempdir};

/// The settings of the research card: `super_nes` is another folder for `snes`, and `nes` has
/// two layouts.
const CARD: &str = r#"
filesystem:
  structure:
    default: "roms/{platform}/{game}"
    firmware: "bios/{platform}"
    nes:
      - "roms/{platform}/{game}"
      - "roms/{platform}/{category}/{game}"
system:
  platforms:
    super_nes: "snes"
"#;

fn library(config: &str, files: &[&str]) -> TempDir {
    let root = tempdir().unwrap();
    tree(root.path(), &[("config/config.yml", config.as_bytes())]);
    files.iter().for_each(|file| tree(root.path(), &[(file, b"game")]));
    root
}

fn layout(config: &str, files: &[&str]) -> Result<Layout, String> {
    Layout::read(library(config, files).path())
}

/// The folder that a layout has for a console, when the server has these folders.
fn folder(layout: &Layout, console: &str, there: &[&str]) -> Option<String> {
    let usual = systems::folders("romm").unwrap().for_system(console).unwrap();
    let there: Vec<String> = there.iter().map(|name| name.to_string()).collect();
    layout.console_folder(usual, &there)
}

#[test]
fn a_renamed_folder_leads_to_the_same_console_as_its_usual_name() {
    let layout = layout(CARD, &["roms/snes/Star Otter (USA).sfc"]).unwrap();
    assert_eq!(layout.games, "roms");
    let snes = |there: &[&str]| folder(&layout, "snes", there);
    assert_eq!(snes(&["psx", "snes"]).as_deref(), Some("snes"));
    assert_eq!(snes(&["psx", "super_nes"]).as_deref(), Some("super_nes"));
    assert_eq!(snes(&["Super_NES"]).as_deref(), Some("Super_NES"), "RomM ignores case");
    assert_eq!(snes(&["snes", "super_nes"]).as_deref(), Some("snes"));
    assert_eq!(snes(&[]).as_deref(), Some("super_nes"), "it says where the folder will be");
    assert_eq!(folder(&layout, "psx", &["super_nes"]), None);
}

#[test]
fn a_folder_with_another_name_that_romm_takes_is_not_made_twice() {
    let layout = layout(CARD, &[]).unwrap();
    assert_eq!(folder(&layout, "megadrive", &["megadrive"]).as_deref(), Some("megadrive"));
    assert_eq!(folder(&layout, "megadrive", &["genesis", "megadrive"]).as_deref(), Some("genesis"));
    // For RomM `pc` is Windows, and elsewhere DOS.
    assert_eq!(folder(&layout, "windows", &["pc"]).as_deref(), Some("pc"));
    assert_eq!(folder(&layout, "dos", &["pc"]), None);
    assert_eq!(folder(&layout, "doom", &["gzdoom"]).as_deref(), Some("gzdoom"));
    // Japan's machine is a platform of its own.
    assert_eq!(folder(&layout, "snes", &["sfam"]).as_deref(), Some("super_nes"));
}

#[test]
fn a_usual_name_that_means_another_console_here_is_left_alone() {
    let config = "system:\n  platforms:\n    genesis: segacd\n  versions:\n    md: genesis\n";
    let layout = layout(config, &[]).unwrap();
    assert_eq!(folder(&layout, "megadrive", &["genesis", "md"]).as_deref(), Some("md"));
    assert_eq!(folder(&layout, "segacd", &["genesis"]).as_deref(), Some("genesis"));
}

#[test]
fn structure_b_is_refused_with_the_reason() {
    let declared = "filesystem:\n  structure:\n    default: \"{platform}/roms/{game}\"\n";
    let old = "filesystem:\n  roms_folder: games\n  firmware_folder: bios\n";
    for (config, files, folder) in [
        (declared, &[][..], "roms"),
        (declared, &["snes/roms/Star Otter (USA).sfc"], "roms"),
        // RomM up to 5.2 found this structure by itself, and newer versions keep it.
        (old, &["snes/games/Star Otter (USA).sfc", "bios/x.bin"], "games"),
        // RomM doesn't start with this one.
        ("", &["snes/roms/Star Otter (USA).sfc"], "roms"),
        ("filesystem: {}", &["snes/roms/Star Otter (USA).sfc"], "roms"),
    ] {
        let problem = layout(config, files).unwrap_err();
        let reason = format!("in a folder {folder} inside the folder of each console");
        assert!(problem.contains(&reason) && problem.contains("structure B"), "{problem}");
    }
}

#[test]
fn the_games_can_have_a_folder_with_another_name() {
    for (config, files, games) in [
        ("", &[][..], "roms"),
        ("# nothing is set\n", &["roms/snes/"], "roms"),
        (
            "filesystem:\n  structure:\n    default: library/games/{platform}/{game}",
            &[],
            "library/games",
        ),
        ("filesystem:\n  structure:\n    Default: '{platform}/{game}'", &["snes/"], ""),
        ("filesystem:\n  roms_folder: games", &["games/snes/"], "games"),
        ("filesystem:\n  roms_folder: games", &[], "games"),
        ("filesystem:\n  roms_folder: .", &["snes/"], ""),
        // The old names count only where the new setting is missing.
        (
            "filesystem:\n  roms_folder: old\n  structure:\n    default: new/{platform}/{game}",
            &["old/snes/"],
            "new",
        ),
    ] {
        assert_eq!(layout(config, files).unwrap().games, games, "{config}");
    }
}

#[test]
fn a_console_whose_games_lie_deeper_is_not_shown() {
    let layout = layout(CARD, &[]).unwrap();
    assert_eq!((layout.hides("nes"), layout.hides("snes")), (None, None));
    let config = "
filesystem:
  structure:
    default: roms/{platform}/{game}
    SNES: roms/{platform}/{region}/{game}
    psx: roms/psx/{game}
exclude:
  platforms: ['gb*']
";
    let own = self::layout(config, &[]).unwrap();
    let hidden = ["snes", "gba"].map(|folder| own.hides(folder).unwrap());
    assert!(hidden[0].contains("config.yml expects the games of snes in folders below"));
    assert!(hidden[1].contains("config.yml excludes the folder gba"));
    assert_eq!((own.hides("psx"), own.hides("nes")), (None, None));

    let deeper = "filesystem: {structure: {default: 'roms/{platform}/{region}/{game}'}}";
    let problem = self::layout(deeper, &[]).unwrap_err();
    assert!(
        problem.contains("more folders between a console and its games: {region}"),
        "{problem}"
    );
}

/// The answers are those of Python's `fnmatch`.
#[test]
fn an_excluded_platform_can_be_a_pattern() {
    for (pattern, name, fit) in [
        ("snes", "snes", true),
        ("sn*", "snes", true),
        ("sn*", "nes", false),
        ("*e*s", "snes", true),
        ("*", "", true),
        ("", "nes", false),
        ("?nes", "snes", true),
        ("?nes", "nes", false),
        ("SN*", "snes", false),
        ("ps[x2]", "ps2", true),
        ("ps[1-3]", "ps2", true),
        ("ps[!1-3]", "ps2", false),
        ("ps[!1-3]", "psx", true),
        ("[]a]", "]", true),
        ("ps[x", "ps[x", true),
    ] {
        assert_eq!(fits(pattern, name), fit, "{pattern} {name}");
    }
}

#[test]
fn settings_that_romm_cannot_use_stop_the_export() {
    for config in ["filesystem: [", "filesystem: {structure: {default: 'roms/{game}'}}"] {
        assert!(layout(config, &["roms/snes/"]).is_err(), "{config}");
    }
    let mut bomb = "a0: &a0 [x, x, x, x, x, x, x, x, x, x]\n".to_string();
    for level in 1..10 {
        let ten = vec![format!("*a{}", level - 1); 10].join(", ");
        bomb += &format!("a{level}: &a{level} [{ten}]\n");
    }
    let problem = layout(&bomb, &["roms/snes/"]).unwrap_err();
    assert!(problem.contains("config.yml can't be read: it is too large"), "{problem}");
}

#[test]
fn no_setting_leads_out_of_the_library() {
    for config in [
        "filesystem: {roms_folder: ../games}",
        "filesystem: {roms_folder: 'C:\\games'}",
        "filesystem: {structure: {default: 'C:/games/{platform}/{game}'}}",
    ] {
        let problem = layout(config, &[]).unwrap_err();
        assert!(problem.contains("outside its library"), "{problem}");
    }
    let named = layout("system: {platforms: {'../snes': snes}}", &[]).unwrap();
    assert_eq!(folder(&named, "snes", &[]), None);
}

#[test]
fn the_folder_around_the_library_leads_to_it() {
    let problem = layout("", &["library/roms/snes/Star Otter (USA).sfc"]).unwrap_err();
    assert!(problem.ends_with("Choose the folder library instead."), "{problem}");
    // A console that nobody knows, in structure B.
    let problem = layout("", &["myconsole/roms/Game.bin"]).unwrap_err();
    assert!(problem.contains("structure B") && !problem.contains("myconsole"), "{problem}");
}

/// RomM's example for Docker has `library` and `config` beside each other.
#[test]
fn the_settings_are_also_found_beside_the_library() {
    let config = "filesystem: {structure: {default: '{platform}/roms/{game}'}}";
    let server = library(config, &["library/snes/roms/Star Otter (USA).sfc"]);
    assert!(Layout::read(&server.path().join("library")).unwrap_err().contains("structure B"));
}
