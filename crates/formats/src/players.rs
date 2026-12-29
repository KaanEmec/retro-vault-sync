//! Which emulator opens which file type, the core file names, and the Android
//! emulators. Unknown is an answer: nothing here promises that a game will run.

use crate::systems;
use std::collections::HashMap;
use std::sync::LazyLock;

const PLAYERS: &str = include_str!("../../../data/players.tsv");
const ANDROID: &str = include_str!("../../../data/android-players.tsv");
/// Names that launchers show and that don't follow from the emulator's id, without spaces,
/// punctuation and capitals.
const NAMES: &str = include_str!("../../../data/emulator-names.tsv");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    Unknown,
}

struct Row {
    emulator: &'static str,
    list: &'static str,
    systems: &'static str,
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
                systems: cell()?,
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
fn has_system(list: &str, system: &str) -> bool {
    list.split(' ').any(|s| s == system || systems::find(s).is_some_and(|s| s.id == system))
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
            core || has_system(row.systems, system)
        } else {
            row.list == product && has_system(row.systems, system)
        };
        if !applies {
            continue;
        }
        if has(row.refuses, &file_type) {
            return Answer::No;
        }
        if has(row.accepts, &file_type) {
            answer = Answer::Yes;
        } else if core && row.list == "any" && !row.accepts.is_empty() {
            // RetroArch unpacks archives for many cores, and no list says for which.
            if !matches!(file_type.as_str(), "zip" | "7z") {
                answer = Answer::No;
            }
        }
    }
    answer
}

/// The id of an emulator from the name a launcher has for it, such as `Beetle PSX`,
/// `retroarch/pcsx_rearmed`, `lr-fceumm` or `PCSX2 (Standalone)`. `None` when it isn't known,
/// so that nobody guesses.
pub fn emulator(name: &str) -> Option<&'static str> {
    static CORES: LazyLock<HashMap<String, &str>> = LazyLock::new(|| {
        let ids = rows().filter_map(|row| Some((squashed(core_of(row.emulator)?), row.emulator)));
        let names = NAMES.lines().skip(1).filter_map(|line| line.split_once('\t'));
        ids.chain(names.map(|(name, id)| (name.to_string(), id))).collect()
    });
    static PROGRAMS: LazyLock<HashMap<String, &str>> = LazyLock::new(|| {
        let programs = rows().filter(|row| core_of(row.emulator).is_none());
        programs.map(|row| (squashed(row.emulator), row.emulator)).collect()
    });
    // Some launchers name several and take the first one the device has.
    let name = name.split(" or ").next().unwrap_or(name).trim();
    let lower = name.to_lowercase();
    let core = ["libretro/", "retroarch/", "retroarch32/", "lr-"]
        .iter()
        .find_map(|prefix| lower.strip_prefix(prefix));
    if let Some(core) = core {
        return CORES.get(&squashed(core)).copied();
    }
    if let Some(program) = lower.split(" (standalone").next().filter(|p| p.len() < lower.len()) {
        return PROGRAMS.get(&squashed(program)).copied();
    }
    // `dolphin` is a program in a settings file, and `Dolphin` a core in a menu.
    let (core, program) = (CORES.get(&squashed(name)), PROGRAMS.get(&squashed(name)));
    if name == lower { program.or(core) } else { core.or(program) }.copied()
}

fn core_of(emulator: &str) -> Option<&str> {
    emulator.strip_prefix("libretro/")
}

fn squashed(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Cores that declare a system, as `libretro/<core>`. Which one is the default is
/// the folder table's business.
pub fn cores(system: &str) -> Vec<&'static str> {
    rows()
        .filter(|r| {
            r.emulator.starts_with("libretro/") && r.list == "any" && has_system(r.systems, system)
        })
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

    #[test]
    fn emulators_are_known_by_the_names_that_launchers_show() {
        for (name, id) in [
            ("Beetle PSX", "libretro/mednafen_psx"),
            ("SwanStation", "libretro/swanstation"),
            ("PCSX ReARMed", "libretro/pcsx_rearmed"),
            ("retroarch32/pcsx_rearmed_rumble", "libretro/pcsx_rearmed"),
            ("retroarch/pcsx_rearmed32 or retroarch/pcsx_rearmed", "libretro/pcsx_rearmed"),
            ("lr-fceumm", "libretro/fceumm"),
            ("DuckStation (Standalone)", "duckstation"),
            ("dolphin", "dolphin"),
            ("Dolphin", "libretro/dolphin"),
        ] {
            assert_eq!(emulator(name), Some(id), "{name}");
        }
        assert_eq!(emulator("Paper Machine"), None);
        assert_eq!(emulator(""), None);
    }

    #[test]
    fn every_listed_name_leads_to_an_emulator_in_the_tables() {
        for line in NAMES.lines().skip(1) {
            let (name, id) = line.split_once('\t').unwrap();
            assert_eq!(name, squashed(name));
            assert!(rows().any(|row| row.emulator == id), "{name}: {id}");
        }
    }
}
