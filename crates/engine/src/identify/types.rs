//! What a file type says by itself. This is the weakest evidence.

use formats::paths::{extension, file_name};
use formats::systems;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

/// Types of cartridge games. Launchers also accept most of them for related consoles, so
/// their lists can't tell which console a type belongs to.
#[rustfmt::skip]
const CARTRIDGES: &[(&str, &str)] = &[
    ("nes", "nes"), ("unf", "nes"), ("unif", "nes"), ("fds", "fds"),
    ("sfc", "snes"), ("smc", "snes"), ("fig", "snes"), ("swc", "snes"), ("bs", "satellaview"),
    ("n64", "n64"), ("z64", "n64"), ("v64", "n64"), ("ndd", "n64dd"),
    ("gb", "gb"), ("sgb", "sgb"), ("gbc", "gbc"), ("gba", "gba"), ("nds", "nds"),
    ("3ds", "n3ds"), ("cci", "n3ds"), ("vb", "virtualboy"), ("min", "pokemini"),
    ("sg", "sg-1000"), ("sms", "mastersystem"), ("gg", "gamegear"), ("32x", "sega32x"),
    ("md", "megadrive"), ("gen", "megadrive"), ("smd", "megadrive"),
    ("pce", "pcengine"), ("sgx", "supergrafx"), ("ngp", "ngp"), ("ngc", "ngpc"), ("ngpc", "ngpc"),
    ("ws", "wonderswan"), ("wsc", "wonderswancolor"), ("neo", "neogeo"),
    ("a26", "atari2600"), ("a52", "atari5200"), ("a78", "atari7800"), ("lnx", "atarilynx"),
    ("j64", "atarijaguar"), ("jag", "atarijaguar"), ("int", "intellivision"), ("vec", "vectrex"),
];

/// Types that some launcher accepts, but that are hardly ever a game when they lie about.
const RARELY_GAMES: &[&str] = &[
    "1", "2", "bit", "cfg", "conf", "dat", "flac", "info", "ini", "json", "ld", "lst", "mod",
    "msi", "ogv", "png", "py", "raw", "spc", "sta", "sub", "svg", "txt", "wav", "yaml",
];

/// Consoles by file type, those that most launchers agree on first.
static ACCEPTED: LazyLock<HashMap<String, Vec<&'static str>>> = LazyLock::new(|| {
    let mut counts: HashMap<String, BTreeMap<&'static str, usize>> = HashMap::new();
    for folder in systems::recognised_folders() {
        let types: BTreeSet<String> =
            folder.extensions.iter().map(|e| e.trim_start_matches('.').to_lowercase()).collect();
        for file_type in types {
            *counts.entry(file_type).or_default().entry(folder.system).or_default() += 1;
        }
    }
    let ranked = |consoles: BTreeMap<&'static str, usize>| {
        let mut consoles: Vec<_> = consoles.into_iter().collect();
        consoles.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        consoles.into_iter().map(|(console, _)| console).collect()
    };
    counts.into_iter().map(|(file_type, consoles)| (file_type, ranked(consoles))).collect()
});

/// The type of a file, `p8.png` for the picture cartridges of PICO-8.
pub fn type_of(path: &str) -> String {
    match file_name(path).to_lowercase().ends_with(".p8.png") {
        true => "p8.png".into(),
        false => extension(path),
    }
}

/// The consoles that use a type, the likeliest first.
pub fn consoles(file_type: &str) -> Vec<&'static str> {
    if let Some((_, console)) = CARTRIDGES.iter().find(|(cartridge, _)| *cartridge == file_type) {
        return vec![console];
    }
    match file_type {
        "p8.png" => vec!["pico8"],
        _ if RARELY_GAMES.contains(&file_type) => Vec::new(),
        _ => ACCEPTED.get(file_type).cloned().unwrap_or_default(),
    }
}

/// Whether a launcher shows files of this type for the console.
pub fn accepts(console: &str, file_type: &str) -> bool {
    ACCEPTED.get(file_type).is_some_and(|consoles| consoles.contains(&console))
}

pub fn is_game(file_type: &str) -> bool {
    !consoles(file_type).is_empty()
}

/// Cartridges come alone: a number in the name is part of a series, not a disc.
pub fn is_cartridge(file_type: &str) -> bool {
    CARTRIDGES.iter().any(|(cartridge, _)| *cartridge == file_type)
}
