//! Which emulator opens which file type, the core file names, and the Android
//! emulators. Unknown is an answer: nothing here promises that a game will run.

use crate::{arcade, bios, systems};
use std::collections::HashMap;
use std::sync::LazyLock;

const NAMES_OF: &str = include_str!("../../../data/emulator-names.tsv");
const PLAYERS: &str = include_str!("../../../data/players.tsv");
const ANDROID: &str = include_str!("../../../data/android-players.tsv");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    Unknown,
}

struct Row {
    emulator: &'static str,
    list: &'static str,
    systems: Vec<&'static str>,
    accepts: &'static str,
    refuses: &'static str,
}

fn rows() -> impl Iterator<Item = &'static Row> {
    static ROWS: LazyLock<Vec<Row>> = LazyLock::new(|| {
        let rows = PLAYERS.lines().skip(1).filter_map(|line| {
            let mut cells = line.split('\t');
            let mut cell = || cells.next();
            Some(Row {
                emulator: cell()?,
                list: cell()?,
                systems: cell()?.split(' ').map(system_id).collect(),
                accepts: cell()?,
                refuses: cell()?,
            })
        });
        rows.collect()
    });
    ROWS.iter()
}

fn has(list: &str, word: &str) -> bool {
    list.split(' ').any(|w| w == word)
}

/// The lists name consoles in their own way.
fn system_id(name: &'static str) -> &'static str {
    systems::find(name).map_or(name, |s| s.id)
}

impl Row {
    fn is_for(&self, system: &str) -> bool {
        self.systems.iter().any(|s| is_same(s, system))
    }
}

/// `arcade` stands for every board: the same emulators play them.
fn is_same(one: &str, other: &str) -> bool {
    one == other
        || (one == "arcade" && arcade::has_sets(other))
        || (other == "arcade" && arcade::has_sets(one))
}

/// Whether `emulator` (`libretro/<core>` or a program such as `duckstation`) on a target
/// of `product` opens a file of this type, such as `chd`.
pub fn opens(product: &str, system: &str, emulator: &str, file_type: &str) -> Answer {
    let file_type = file_type.trim_start_matches('.').to_ascii_lowercase();
    let core = emulator.starts_with("libretro/");
    let mut answer = Answer::Unknown;
    for row in rows().filter(|r| r.emulator == emulator) {
        // A core's file types are its own. A program's differ by console.
        let applies = if row.list == "any" {
            core || row.is_for(system)
        } else {
            row.list == product && row.is_for(system)
        };
        if !applies {
            continue;
        }
        if has(row.refuses, &file_type) {
            return Answer::No;
        }
        if has(row.accepts, &file_type) {
            answer = Answer::Yes;
        } else if core && row.list == "any" && row.is_for(system) {
            // RetroArch unpacks archives for many cores, and no list says for which.
            // For a console the core doesn't declare, its list of types isn't complete either.
            if !row.accepts.is_empty() && !matches!(file_type.as_str(), "zip" | "7z") {
                answer = Answer::No;
            }
        }
    }
    answer
}

/// The id of an emulator that a folder table or a launcher writes its own way, such as
/// `Beetle PSX`, `retroarch/mgba_rumble` or `DuckStation (Standalone)`. `None` when no
/// emulator known for this console has that name. `arcade` stands for every arcade board.
pub fn emulator_id(system: &str, name: &str) -> Option<&'static str> {
    let is_for = |id: &&str| plays(id, system) || is_listed(system, name);
    let known = |is_core, name: &str| names().get(&(is_core, letters(name))).copied();
    let (is_core, bare) = split(name);
    if let Some(id) = known(is_core, bare).filter(|id| *id == name).filter(is_for) {
        return Some(id);
    }
    // Some tables name a second choice after the first.
    let first = name.split(" or ").next()?.to_ascii_lowercase();
    let program = first.contains("standalone") || first.contains("-sa");
    let own_name = match first.split_once('/') {
        Some(("libretro" | "retroarch" | "retroarch32" | "retrorun" | "retrorun32", core)) => core,
        Some((program, _)) => program,
        None => first.strip_prefix("lr-").unwrap_or(&first),
    };
    // `DuckStation (Legacy) (Standalone)` and `shadPS4 [GUI] eboot.bin` say how it is started.
    let plain = own_name.split(" (").flat_map(|part| part.split(" [")).next().unwrap_or(own_name);
    let wanted = letters(&plain.replace("standalone", "")).replace("beetle", "mednafen");
    let of_kind = |is_core: bool| {
        let ends = ["rumble", "32b", "32", "current", "sa"];
        known(is_core, &wanted)
            .or_else(|| ends.iter().find_map(|end| known(is_core, wanted.strip_suffix(end)?)))
            .filter(is_for)
    };
    if program { of_kind(false) } else { of_kind(true).or_else(|| of_kind(false)) }
}

/// Every emulator about which the data says something.
fn ids() -> impl Iterator<Item = &'static str> {
    rows().map(|row| row.emulator).chain(bios::emulators())
}

/// Whether an id is a core, and its name.
fn split(id: &str) -> (bool, &str) {
    id.strip_prefix("libretro/").map_or((false, id), |core| (true, core))
}

/// Emulators by whether they are cores, and the letters of each of their names.
fn names() -> &'static HashMap<(bool, String), &'static str> {
    static NAMES: LazyLock<HashMap<(bool, String), &'static str>> = LazyLock::new(|| {
        let others = NAMES_OF.lines().skip(1).filter_map(|line| line.split_once('\t'));
        let others = others.flat_map(|(id, names)| names.split(" | ").map(move |name| (id, name)));
        // Batocera leaves out the first part of `mednafen_pce_fast`.
        let short = ids().filter_map(|id| Some((id, split(id).1.strip_prefix("mednafen_")?)));
        // The exact ids first: there is a `beetle_saturn` beside `mednafen_saturn`.
        let mut found = HashMap::new();
        for id in ids() {
            found.entry((split(id).0, letters(split(id).1))).or_insert(id);
        }
        for (id, name) in others.chain(short) {
            let name = letters(name).replace("beetle", "mednafen");
            found.entry((split(id).0, name)).or_insert(id);
        }
        found
    });
    &NAMES
}

fn plays(emulator: &str, system: &str) -> bool {
    rows().any(|row| row.emulator == emulator && row.is_for(system))
}

/// Whether a launcher offers the emulator for the console under exactly this name.
fn is_listed(system: &str, name: &str) -> bool {
    !name.is_empty()
        && systems::every_folder()
            .filter(|folder| is_same(folder.system, system))
            .any(|folder| folder.default_emulator == name || folder.emulators.contains(&name))
}

fn letters(name: &str) -> String {
    name.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase()
}

/// Cores that declare a system, as `libretro/<core>`. Which one is the default is
/// the folder table's business.
pub fn cores(system: &str) -> Vec<&'static str> {
    rows()
        .filter(|r| r.emulator.starts_with("libretro/") && r.list == "any" && r.is_for(system))
        .map(|r| r.emulator)
        .collect()
}

/// File name of a core on `windows`, `linux`, `macos` or `android`.
pub fn core_file(core: &str, host: &str) -> Option<String> {
    let core = core.strip_prefix("libretro/").unwrap_or(core);
    let end = match host {
        "windows" => "_libretro.dll",
        "linux" => "_libretro.so",
        "macos" => "_libretro.dylib",
        "android" => "_libretro_android.so",
        _ => return None,
    };
    Some(format!("{core}{end}"))
}

/// What has to happen inside the emulator before games, updates or add-ons of a
/// console work. Copying files is not enough.
pub fn install_step(system: &str) -> Option<&'static str> {
    Some(match system {
        "ps3" => "Updates, add-ons and downloaded games are installed from PKG files in RPCS3.",
        "psvita" => "Every title must be installed in Vita3K before it can be started.",
        "ps4" => "Packages must be unpacked first. shadPS4 does not install them.",
        "wiiu" => "Updates and add-ons are installed in Cemu.",
        "n3ds" => "CIA files, updates and add-ons are installed in the emulator.",
        "switch" => "Updates and add-ons are added in the emulator.",
        "xbox360" => "Title updates and add-ons are installed in Xenia.",
        _ => return None,
    })
}

/// How an Android emulator is handed a game, which decides what the person must do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// A plain path. The app needs access to all files.
    AllFiles,
    /// The person grants each system folder inside the emulator.
    FolderGrant,
    /// Permission for one file per start, so games with several files cannot work.
    OneFile,
    /// The game file is a small text file whose content is passed on.
    Contents,
    /// The app is opened without a game.
    AppOnly,
}

impl Access {
    /// Whether a `.cue` with tracks or an `.m3u` with discs can work.
    pub fn opens_several_files(self) -> bool {
        matches!(self, Access::AllFiles | Access::FolderGrant)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AndroidPlayer {
    pub label: &'static str,
    pub package: &'static str,
    pub activity: &'static str,
    pub access: Access,
}

/// The Android emulators ES-DE knows for a system, in its order. Whether one can be
/// installed on a device is not known.
pub fn android_players(system: &str) -> Vec<AndroidPlayer> {
    let players = ANDROID.lines().skip(1).filter_map(|line| {
        let mut cells = line.split('\t');
        if cells.next()? != system {
            return None;
        }
        let mut cell = || cells.next();
        Some(AndroidPlayer {
            label: cell()?,
            package: cell()?,
            activity: cell()?,
            access: match cell()? {
                "all-files" => Access::AllFiles,
                "folder-grant" => Access::FolderGrant,
                "one-file" => Access::OneFile,
                "contents" => Access::Contents,
                _ => Access::AppOnly,
            },
        })
    });
    players.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_retrobat_playstation_chd_suits_duckstation_and_not_mednafen() {
        assert_eq!(opens("retrobat", "psx", "duckstation", "chd"), Answer::Yes);
        assert_eq!(opens("retrobat", "psx", "mednafen", "chd"), Answer::No);
        assert_eq!(opens("es-de", "psx", "mednafen", "chd"), Answer::Unknown);
    }

    #[test]
    fn emulator_names_of_launchers_lead_to_one_id() {
        for (system, name, id) in [
            ("psx", "Beetle PSX", "libretro/mednafen_psx"),
            ("psx", "PCSX ReARMed", "libretro/pcsx_rearmed"),
            ("psx", "retroarch32/pcsx_rearmed_rumble", "libretro/pcsx_rearmed"),
            ("psx", "libretro/mednafen_psx_hw", "libretro/mednafen_psx_hw"),
            ("psx", "duckstation", "duckstation"),
            ("snes", "Snes9x - Current", "libretro/snes9x"),
            ("wonderswan", "Beetle Cygne", "libretro/mednafen_wswan"),
            ("psp", "PPSSPP (Standalone)", "ppsspp"),
            ("pcenginecd", "libretro/pce_fast", "libretro/mednafen_pce_fast"),
            ("vsmile", "libretro/mame", "libretro/mame"),
            ("amiga1200", "libretro/puae", "libretro/puae"),
            ("arcade", "MAME 2003-Plus", "libretro/mame2003_plus"),
            ("arcade", "libretro/mame078plus", "libretro/mame2003_plus"),
            ("naomi", "Flycast (Standalone)", "flycast"),
            ("snes", "lr-snes9x or lr-snes9x2010 or lr-snes9x2002", "libretro/snes9x"),
            ("ps3", "RPCS3 Directory (Standalone)", "rpcs3"),
            ("coco", "XRoar CoCo 2 NTSC (Standalone)", "xroar"),
        ] {
            assert_eq!(emulator_id(system, name), Some(id), "{system} {name}");
        }
        assert_eq!(emulator_id("psx", "Snes9x"), None);
        assert_eq!(emulator_id("psx", ""), None);
    }

    #[test]
    fn every_core_a_launcher_starts_by_default_is_known_except_forks_without_an_info_file() {
        let forks = [
            "coolcv",
            "feather",
            "flycast32_rumble",
            "gp32emu",
            "karashi",
            "km_daphne_xtreme",
            "lcd",
            "libgametank",
            "librexroar",
            "mupen64plus",
            "picante8",
            "yabadabadoo",
        ];
        for folder in systems::every_folder() {
            let name = folder.default_emulator.split(" or ").next().unwrap();
            let core = match name.split_once('/') {
                Some(("libretro" | "retroarch" | "retroarch32", core)) => core,
                _ => match name.strip_prefix("lr-") {
                    Some(core) => core,
                    None => continue,
                },
            };
            let is_known = emulator_id(folder.system, folder.default_emulator).is_some();
            assert!(is_known || forks.contains(&core), "{} {name}", folder.system);
        }
        for id in ids() {
            let system = rows().find(|row| row.emulator == id).map_or("", |row| row.systems[0]);
            if !system.is_empty() {
                assert_eq!(emulator_id(system, id), Some(id));
            }
        }
    }

    #[test]
    fn a_core_is_not_said_to_refuse_a_type_on_a_console_it_does_not_declare() {
        assert_eq!(opens("batocera", "vsmile", "libretro/mame", "bin"), Answer::Unknown);
        assert_eq!(opens("batocera", "cps1", "libretro/fbneo", "chd"), Answer::No);
    }

    #[test]
    fn an_unknown_combination_is_never_said_to_work() {
        let cases = [
            ("es-de", "psx", "nosuch", "chd"),
            ("es-de", "psx", "libretro/nosuch", "chd"),
            ("es-de", "saturn", "duckstation", "chd"),
            ("es-de", "psx", "duckstation", "xyz"),
            ("es-de", "switch", "eden", "nsz"),
            ("es-de", "nes", "libretro/fceumm", "zip"),
        ];
        for (product, system, emulator, kind) in cases {
            assert_eq!(
                opens(product, system, emulator, kind),
                Answer::Unknown,
                "{emulator} {kind}"
            );
        }
    }

    #[test]
    fn container_support_follows_the_research_table() {
        let cases = [
            ("psx", "duckstation", "m3u", Answer::Yes),
            ("psx", "duckstation", "cso", Answer::No),
            ("ps2", "pcsx2", "cue", Answer::No),
            ("ps2", "pcsx2", ".CHD", Answer::Yes),
            ("psp", "ppsspp", "cso", Answer::Yes),
            ("dreamcast", "flycast", "gdi", Answer::Yes),
            ("dreamcast", "flycast", "iso", Answer::No),
            ("gc", "dolphin", "rvz", Answer::Yes),
            ("gc", "dolphin", "zip", Answer::No),
            ("switch", "ryujinx", "xcz", Answer::No),
        ];
        for (system, emulator, kind, expected) in cases {
            assert_eq!(opens("es-de", system, emulator, kind), expected, "{emulator} {kind}");
        }
    }

    #[test]
    fn a_core_opens_what_it_declares_and_playlists_only_when_listed() {
        assert_eq!(opens("retroarch", "psx", "libretro/swanstation", "m3u"), Answer::Yes);
        assert_eq!(opens("retroarch", "psp", "libretro/ppsspp", "m3u"), Answer::No);
        assert_eq!(opens("retrobat", "nds", "libretro/melondsds", "bin"), Answer::No);
    }

    #[test]
    fn a_core_has_its_file_name_on_each_host() {
        let files = ["windows", "linux", "macos", "android"]
            .map(|host| core_file("libretro/swanstation", host).unwrap());
        assert_eq!(
            files,
            [
                "swanstation_libretro.dll",
                "swanstation_libretro.so",
                "swanstation_libretro.dylib",
                "swanstation_libretro_android.so",
            ]
        );
        assert_eq!(core_file("swanstation", "ios"), None);
        assert!(cores("psx").contains(&"libretro/swanstation"));
    }

    #[test]
    fn android_emulators_say_how_they_get_the_game() {
        let players = android_players("psx");
        let of = |package| players.iter().find(|p| p.package == package).unwrap().access;
        assert_eq!(of("com.github.stenzek.duckstation"), Access::FolderGrant);
        assert!(of("com.github.stenzek.duckstation").opens_several_files());
        assert!(!of("com.emulator.fpse").opens_several_files());
    }

    #[test]
    fn consoles_that_need_installing_are_named() {
        for system in ["ps3", "psvita", "wiiu", "n3ds", "switch", "xbox360", "ps4"] {
            assert!(install_step(system).is_some(), "{system}");
        }
        assert_eq!(install_step("snes"), None);
    }
}
