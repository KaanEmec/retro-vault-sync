//! Traps of the launchers' own folder lists, and the handheld table from the research.

use formats::systems::{Folder, FolderSet, all, find, folders, get};
use std::collections::{HashMap, HashSet};

const HANDHELDS: &str = include_str!("data/handheld-folders.tsv");
/// Written by `data/build/crosswalk.py`.
const CROSSWALK: &str = include_str!("../../../data/build/crosswalk-differences.tsv");

/// Recalbox's own list of console folders, and the folders that we leave out with a reason.
const RECALBOX: &str = include_str!("data/recalbox-folders.txt");
const LEFT_OUT: &str = include_str!("../../../data/build/left-out.tsv");

/// Where our tables differ from the research on purpose: target, console, research, ours, why.
const DIFFERENCES: [(&str, &str, &str, &str, &str); 8] = [
    ("nextui", "pcenginecd", "-", "PCE", "the PCE emulator also plays discs"),
    ("nextui", "neogeo", "-", "FBN", "the arcade emulator also plays Neo Geo"),
    ("spruceos", "wonderswancolor", "WSC", "WS", "rom_utils.py opens WS for the WSC emulator"),
    ("spruceos", "mame", "ARCADE", "MAME2003PLUS", "a MAME emulator with its own folder exists"),
    ("amberelec", "cps1", "arcade", "fbneo", "the arcade folder starts MAME 2003-Plus"),
    ("amberelec", "cps2", "arcade", "fbneo", "the arcade folder starts MAME 2003-Plus"),
    ("amberelec", "cps3", "arcade", "fbneo", "the arcade folder starts MAME 2003-Plus"),
    ("crossmix", "odyssey2", "-", "VIDEOPAC", "Videopac is the European Odyssey 2"),
];

fn set(name: &str) -> &'static FolderSet {
    folders(name).unwrap_or_else(|| panic!("no table {name}"))
}

fn folder(target: &str, system: &str) -> &'static Folder {
    set(target).for_system(system).unwrap_or_else(|| panic!("{target} has no {system}"))
}

fn consoles(target: &str, folder: &str) -> Vec<&'static str> {
    set(target).for_folder(folder).iter().map(|s| s.id).collect()
}

fn rule_files() -> impl Iterator<Item = (&'static str, &'static FolderSet)> {
    formats::rules::all().iter().map(|t| (t.folders.as_str(), set(&t.folders)))
}

#[test]
fn every_console_has_a_readable_and_unique_name_and_mark() {
    let mut marks = HashMap::new();
    for system in all() {
        assert!(!system.name.is_empty() && !system.mark.is_empty(), "{}", system.id);
        assert!(system.mark.chars().count() <= 12, "{}", system.mark);
        assert_eq!(marks.insert(system.mark.to_lowercase(), system.id), None, "{}", system.mark);
    }
    for (id, mark) in [("snes", "SNES"), ("psx", "PS1"), ("gba", "GBA"), ("megadrive", "MD")] {
        assert_eq!(get(id).unwrap().mark, mark);
    }
}

#[test]
fn regional_twins_are_one_console() {
    for (twin, id) in [
        ("genesis", "megadrive"),
        ("famicom", "nes"),
        ("sfc", "snes"),
        ("tg16", "pcengine"),
        ("tg-cd", "pcenginecd"),
        ("megacd", "segacd"),
        ("saturnjp", "saturn"),
        ("Videopac", "odyssey2"),
    ] {
        assert_eq!(find(twin).unwrap().id, id);
        assert_eq!(get(twin), None);
    }
}

#[test]
fn a_console_is_found_by_any_name_people_use() {
    for (name, id) in [
        ("SeventyEightHundred", "atari7800"),
        ("sega genesis", "megadrive"),
        ("Super Nintendo (SFC)", "snes"),
        ("SG1000", "sg-1000"),
        ("Nintendo - Game Boy", "gb"),
        ("Neo Geo Pocket Color", "ngpc"),
        ("PS1", "psx"),
    ] {
        assert_eq!(find(name).map(|s| s.id), Some(id), "{name}");
    }
    assert_eq!(find(""), None);
    assert_eq!(find("Holiday Photos"), None);
}

#[test]
fn a_name_that_means_different_consoles_is_not_guessed() {
    assert_eq!(find("NGC"), None);
    assert_eq!(find("PICO"), None);
    assert_eq!(consoles("crossmix", "NGC"), ["ngpc"]);
    assert_eq!(consoles("onion", "PICO"), ["pico8"]);
    assert_eq!(consoles("batocera", "pico"), ["segapico"]);
}

#[test]
fn folders_exist_for_every_target_and_are_never_empty() {
    for (name, set) in rule_files() {
        assert!(set.iter().count() > 10, "{name}");
        for folder in set.iter() {
            let system = get(folder.system).unwrap_or_else(|| panic!("{name}: {}", folder.system));
            assert!(!folder.name.is_empty(), "{name} {}", folder.system);
            assert!(set.for_folder(folder.name).contains(&system), "{name} {}", folder.system);
        }
    }
    assert!(folders("no-such-launcher").is_none());
    assert!(set("minui").for_system("dreamcast").is_none());
}

#[test]
fn every_recalbox_console_has_a_vault_console_or_a_listed_reason() {
    let reasons: Vec<&str> =
        LEFT_OUT.lines().skip(1).filter_map(|line| line.split('\t').next()).collect();
    let reasons: Vec<&str> = reasons.iter().flat_map(|names| names.split(',')).collect();
    let folders = RECALBOX.lines().filter(|line| !line.starts_with('#'));
    assert_eq!(folders.clone().count(), 184);
    for folder in folders {
        // A port has a folder of its own in `ports`. The picture viewer shows `screenshots`.
        let folder = folder.strip_prefix("%ROOT%/").unwrap_or(folder).trim_start_matches('/');
        let first = folder.split('/').next().unwrap();
        let last = folder.rsplit('/').next().unwrap();
        let has_reason = reasons.contains(&first) || reasons.contains(&last);
        assert!(!consoles("recalbox", folder).is_empty() || has_reason, "{folder}");
    }
    assert_eq!(consoles("recalbox", "pico"), ["segapico"]);
    assert_eq!(consoles("recalbox", "64dd"), ["n64dd"]);
    assert_eq!(consoles("recalbox", "segacd"), ["segacd"]);
}

#[test]
fn folders_are_shared_only_with_a_stated_reason() {
    for (name, set) in rule_files() {
        let mut owners = HashMap::new();
        for folder in set.iter().filter(|f| f.note.is_empty()) {
            let other = owners.insert(folder.name.to_lowercase(), folder.system);
            assert_eq!(other, None, "{name}: {}", folder.name);
        }
        for folder in set.iter().filter(|f| !f.note.is_empty()) {
            assert!(owners.contains_key(&folder.name.to_lowercase()), "{name}: {}", folder.system);
        }
    }
}

#[test]
fn folders_shared_by_two_consoles_name_both_with_their_own_console_first() {
    assert_eq!(consoles("onion", "WS"), ["wonderswan", "wonderswancolor"]);
    assert_eq!(consoles("onion", "ngp"), ["ngp", "ngpc"]);
    assert_eq!(consoles("minui", "Sega Genesis (MD)"), ["megadrive", "segacd"]);
    assert_eq!(consoles("minui", "MD"), ["megadrive", "segacd"]);
    assert_eq!(consoles("nextui", "Sega Genesis (MD)"), ["megadrive"]);
}

/// The tags of other-android.md, "Cannoli". Consoles that share a folder have a note, so the one
/// without is what the tag stands for.
#[test]
fn every_tag_of_cannoli_leads_to_one_console() {
    const TAGS: &str = "GB GBC GBA NES FDS SNES N64 NDS GG SMS MD SG1000 32X SEGACD SATURN PS PSP \
        DC LYNX JAGUAR ATARI2600 ATARI5200 ATARI7800 PCE PCFX PICO8 NGP NGPC WS WSC NEOGEO MAME \
        FBN VIRTUALBOY POKEMINI COLECOVISION VECTREX INTELLIVISION SUPERGRAFX DOS SCUMMVM AMIGA \
        PC PS2 GC WII 3DS WIIU PSVITA PS3 NSW";
    let mut consoles_met = HashSet::new();
    for tag in TAGS.split_whitespace() {
        let own = set("cannoli").iter().filter(|f| f.name == tag && f.note.is_empty());
        let own: Vec<&str> = own.map(|folder| folder.system).collect();
        assert_eq!(own.len(), 1, "{tag}: {own:?}");
        assert_eq!(consoles("cannoli", tag)[0], own[0], "{tag}");
        assert!(consoles_met.insert(own[0]), "{tag}");
    }
    let known: HashSet<&str> = set("cannoli").iter().map(|folder| folder.name).collect();
    assert_eq!(known, TAGS.split_whitespace().collect());
    for (tag, system) in
        [("PC", "windows"), ("PS", "psx"), ("NSW", "switch"), ("FBN", "fbneo"), ("GC", "gc")]
    {
        assert_eq!(consoles("cannoli", tag)[0], system);
    }
    // Elsewhere a PC folder still holds DOS games.
    assert_eq!(find("PC").unwrap().id, "dos");
}

#[test]
fn folders_of_es_de_keep_both_regional_names_on_import_and_one_on_export() {
    for host in ["es-de-windows", "es-de-macos", "es-de-linux", "es-de-android"] {
        assert_eq!(folder(host, "megadrive").name, "megadrive");
        assert_eq!(consoles(host, "genesis"), ["megadrive"]);
        assert_eq!(consoles(host, "megacdjp"), ["segacd"]);
        assert_eq!(folder(host, "sg-1000").name, "sg-1000");
    }
}

#[test]
fn file_types_in_folders_of_es_de_must_match_in_case() {
    let psx = folder("es-de-linux", "psx");
    assert!(psx.accepts(".cue") && psx.accepts("CUE"));
    assert!(!psx.accepts(".Cue"));
    assert!(!folder("retropie", "psx").accepts(".Cue"));
    assert!(folder("batocera", "psx").accepts(".Cue"));
}

#[test]
fn folders_of_emudeck_and_retrodeck_follow_es_de_except_where_they_replace_it() {
    assert_eq!(folder("es-de-linux", "wiiu").name, "wiiu");
    assert_eq!(folder("emudeck", "wiiu").name, "wiiu/roms");
    assert_eq!(folder("emudeck", "wiiu").artwork, "wiiu");
    assert_eq!(consoles("emudeck", "wiiu"), ["wiiu"]);
    assert_eq!(folder("emudeck", "snes").name, "snes");
    assert_eq!(consoles("retrodeck", "2-xl"), ["2-xl"]);
}

#[test]
fn folders_of_the_batocera_family_differ_in_small_ways() {
    assert_eq!(folder("batocera", "sg-1000").name, "sg1000");
    assert_eq!(consoles("batocera", "sg-1000"), ["sg-1000"]);
    assert_eq!(folder("batocera", "segacd").name, "megacd");
    assert_eq!(folder("knulli", "segacd").name, "segacd");
    assert_eq!(folder("batocera", "atarilynx").name, "lynx");
    assert_eq!(folder("batocera", "wonderswancolor").name, "wswanc");
    assert_eq!(folder("retrobat", "gameandwatch").name, "gameandwatch");
    assert_eq!(folder("batocera", "cps2").name, "fbneo");
    assert_eq!(folder("batocera", "cps2").arcade_set, "fbneo");
    assert_eq!(folder("retrobat", "cps2").name, "cps2");
}

#[test]
fn folders_that_were_renamed_are_known_by_both_names_and_written_by_the_new_one() {
    for (target, former, system, name) in [
        ("retrobat", "gw", "gameandwatch", "gameandwatch"),
        ("retrobat", "zinc", "psxarcade", "psxarcade"),
        ("batocera", "segacd", "segacd", "megacd"),
        ("batocera", "o2em", "odyssey2", "odyssey2"),
    ] {
        assert_eq!(consoles(target, former), [system], "{target}");
        assert_eq!(folder(target, system).name, name);
    }
    assert_eq!(folder("retrobat", "gameandwatch").former, ["gw before 8.4.1"]);
}

#[test]
fn a_console_that_batocera_lists_without_an_emulator_has_no_folder_but_a_reason() {
    for system in ["triforce", "j2me"] {
        assert!(set("batocera").for_system(system).is_none(), "{system}");
        assert!(set("batocera").unsupported(system).unwrap().contains("no emulator"));
    }
    assert_eq!(set("batocera").unsupported("psx"), None);
    assert!(set("knulli").for_system("j2me").is_some());
}

#[test]
fn a_console_without_a_default_emulator_says_why() {
    for (name, set) in rule_files() {
        for folder in set.iter().filter(|folder| folder.default_emulator.is_empty()) {
            assert!(!folder.emulator_note.is_empty(), "{name}: {}", folder.system);
        }
    }
    assert!(folder("vault", "psx").emulator_note.contains("asks for a core"));
    assert!(folder("miyoo-stock", "gba").emulator_note.starts_with("Not known"));
}

#[test]
fn default_emulators_of_retropie_put_the_most_common_device_first() {
    let of = |system| folder("retropie", system);
    assert_eq!(of("snes").default_emulator, "lr-snes9x or lr-snes9x2010 or lr-snes9x2002");
    assert!(of("snes").emulator_note.contains("lr-snes9x2010 on Raspberry Pi 2"));
    assert_eq!(of("psx").default_emulator, "lr-pcsx-rearmed");
    assert_eq!(of("vectrex").emulator_note, "");
    assert!(of("arcade").emulator_note.contains("asks on the first start"));
}

#[test]
fn folders_of_the_neo_geo_pocket_color_differ_between_trimui_and_crossmix() {
    assert_eq!(folder("trimui", "ngpc").name, "NGP");
    assert_eq!(folder("crossmix", "ngpc").name, "NGC");
}

#[test]
fn folders_for_artwork_can_have_another_name_than_the_games() {
    assert_eq!(folder("trimui", "pgm").name, "PGM");
    assert_eq!(folder("trimui", "pgm").artwork, "FBNEO");
    assert_eq!(folder("trimui", "gba").artwork, "GBA");
    assert_eq!(folder("muos", "wonderswan").catalogue, "Bandai WonderSwan Color");
}

#[test]
fn folders_of_muos_use_a_name_it_knows() {
    assert_eq!(folder("muos", "zxspectrum").name, "zxs");
    for unknown in ["zxspectrum", "amigacd32", "gx4000", "msxturbor"] {
        let known = set("muos").iter().flat_map(|f| f.also.iter().copied().chain([f.name]));
        assert!(!known.into_iter().any(|n| n == unknown), "{unknown}");
    }
}

#[test]
fn folders_without_a_list_of_file_types_accept_everything() {
    assert!(folder("allium", "gba").accepts("gba"));
    assert!(folder("vault", "psx").accepts(".chd"));
    assert_eq!(folder("vault", "psx").name, "psx");
    assert_eq!(set("vault").iter().count(), all().len());
}

#[test]
fn arcade_folders_say_which_set_their_emulator_needs() {
    for (target, system, set) in [
        ("onion", "arcade", "mame2003_plus"),
        ("onion", "fbneo", "fbneo"),
        ("garlicos", "arcade", "mame2003_plus"),
        ("trimui", "arcade", "fbalpha2012"),
        ("es-de-linux", "fbneo", "fbneo"),
        ("darkos", "mame", "mame2010"),
        ("onion", "gba", ""),
        ("miyoo-stock", "arcade", ""),
        ("onion", "neogeo", "fbalpha2012"),
        ("es-de-linux", "neogeo", "fbneo"),
        ("miyoo-stock", "neogeo", ""),
        ("pakui", "arcade", "fbneo"),
        ("pakui", "neogeo", "fbneo"),
    ] {
        assert_eq!(folder(target, system).arcade_set, set, "{target} {system}");
    }
}

#[test]
fn handheld_folders_match_the_research_table_or_a_listed_difference() {
    let mut lines = HANDHELDS.lines().map(|l| l.split('\t').collect::<Vec<_>>());
    let targets = lines.next().unwrap();
    let mut differences = Vec::new();
    for cells in lines {
        let system = find(cells[0]).unwrap().id;
        for (target, expected) in targets.iter().zip(&cells).skip(1) {
            let ours = match *target {
                "catalogue" => set("muos").for_system(system).map(|f| f.catalogue),
                _ => set(target).for_system(system).map(|f| f.name),
            };
            let ours = ours.unwrap_or("-");
            let ours =
                ours.strip_suffix(')').and_then(|n| n.rsplit_once('(')).map_or(ours, |n| n.1);
            // The research has a row for each regional twin. Our export uses one of them.
            let twin = cells[0] != system && find(expected).is_some_and(|s| s.id == system);
            if ours != *expected && !twin {
                differences.push((*target, system, *expected, ours));
            }
        }
    }
    let listed =
        DIFFERENCES.map(|(target, system, theirs, ours, _)| (target, system, theirs, ours));
    differences.sort();
    let mut listed = listed.to_vec();
    listed.sort();
    assert_eq!(differences, listed);
}

#[test]
fn every_difference_to_the_first_list_of_names_has_a_reason_and_is_up_to_date() {
    for line in CROSSWALK.lines().skip(1) {
        let [target, _, _, system, name, reason] = line.split('\t').collect::<Vec<_>>()[..] else {
            panic!("{line}");
        };
        assert!(!reason.is_empty(), "{line}");
        if !system.is_empty() {
            assert_eq!(folder(target, system).name, name, "{line}");
        }
    }
}
