//! Consoles, and the folder each launcher keeps them in. The tables are built by `data/build/systems.py`.

use crate::{detect, rules};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// A console, computer or arcade system. Its id is the ES-DE name.
#[derive(Debug, PartialEq)]
pub struct System {
    pub id: &'static str,
    pub name: &'static str,
    /// Short name for the screen, such as SNES or PS1.
    pub mark: &'static str,
    /// Names of RetroArch's databases, the usual one first. Empty when RetroArch has none.
    pub libretro_db: Vec<&'static str>,
    /// Other folder names people use, without the ones that mean different consoles on different launchers.
    pub aliases: Vec<&'static str>,
}

/// Where one launcher keeps the games of one console.
#[derive(Debug)]
pub struct Folder {
    pub system: &'static str,
    /// Folder name, or a path such as `DAPHNE/roms`.
    pub name: &'static str,
    /// Other folder names the launcher reads as the same console.
    pub also: Vec<&'static str>,
    /// Accepted file types with their dot. Empty when the launcher shows every file or its list is unknown.
    pub extensions: Vec<&'static str>,
    pub default_emulator: &'static str,
    /// The arcade set the default emulator needs, such as `mame2003_plus`. Empty for other consoles or if unknown.
    pub arcade_set: &'static str,
    /// Folder name used for artwork and lists.
    pub artwork: &'static str,
    /// muOS only: folder name in its artwork catalogue.
    pub catalogue: &'static str,
    /// Why this console uses the folder of another one. Empty when the folder is its own.
    pub note: &'static str,
    /// What a person can choose for one game, by the launcher's own names: `SwanStation`, or
    /// `libretro/swanstation` for an emulator with a core. Empty when the launcher has no such list.
    pub emulators: Vec<&'static str>,
    /// Why there is no default emulator, or when it is another one. May be empty if there is a default.
    pub emulator_note: &'static str,
    /// Names of the folder in older versions, such as `gw before 8.4.1`.
    pub former: Vec<&'static str>,
    exact_case: bool,
}

/// All folders of one launcher.
#[derive(Debug)]
pub struct FolderSet {
    folders: Vec<Folder>,
    unsupported: Vec<(&'static str, &'static str)>,
}

pub fn all() -> &'static [System] {
    static SYSTEMS: LazyLock<Vec<System>> = LazyLock::new(|| {
        rows(include_str!("../../../data/systems.tsv"))
            .map(|[id, name, mark, databases, aliases]| System {
                id,
                name,
                mark,
                libretro_db: list(databases, "; "),
                aliases: list(aliases, ","),
            })
            .collect()
    });
    &SYSTEMS
}

pub fn get(id: &str) -> Option<&'static System> {
    all().iter().find(|s| s.id == id)
}

/// The console for an id, full name, RetroArch database or folder name, however it is written. None for
/// names that differ between launchers, such as `NGC`: use [`FolderSet::for_folder`] for those.
pub fn find(name: &str) -> Option<&'static System> {
    static NAMES: LazyLock<HashMap<String, &System>> = LazyLock::new(|| {
        let mut names = HashMap::new();
        let mut add = |name: &str, system| {
            names.entry(letters(name)).or_insert(system);
        };
        // An id wins over another console's alias, and an alias over a shared database.
        all().iter().for_each(|s| add(s.id, s));
        all().iter().for_each(|s| s.aliases.iter().chain([&s.name]).for_each(|n| add(n, s)));
        all().iter().for_each(|s| s.libretro_db.iter().for_each(|n| add(n, s)));
        names
    });
    NAMES.get(&letters(name)).copied()
}

/// Whether [`find`] or a launcher that the app recognises knows a console by this name, even if
/// they mean different ones.
pub fn is_known(name: &str) -> bool {
    static NAMES: LazyLock<HashSet<String>> = LazyLock::new(|| {
        let named = |s: &System| [s.id, s.name].into_iter().chain(s.aliases.clone());
        let folders = recognised_folders().flat_map(Folder::names);
        all().iter().flat_map(named).chain(folders).map(letters).collect()
    });
    NAMES.contains(&letters(name))
}

/// The folders of a target, by the name in its rule file. None if there is no such table.
pub fn folders(set: &str) -> Option<&'static FolderSet> {
    static SETS: LazyLock<HashMap<&str, FolderSet>> = LazyLock::new(|| {
        TABLES
            .iter()
            .map(|&(name, exact_case, table)| (name, FolderSet::parse(table, exact_case)))
            .collect()
    });
    SETS.get(set)
}

/// The folders of all launchers.
pub fn every_folder() -> impl Iterator<Item = &'static Folder> {
    TABLES.iter().filter_map(|(name, ..)| folders(name)).flat_map(FolderSet::iter)
}

/// The folders of the launchers that the app recognises, for asking what a name or a file type
/// means in an import. The app never knows that it reads a library of one without any sign, so
/// the table of that launcher serves only the export to it.
pub fn recognised_folders() -> impl Iterator<Item = &'static Folder> {
    static SETS: LazyLock<Vec<&FolderSet>> = LazyLock::new(|| {
        let is_recognised = |set: &str| {
            let mut targets = rules::all().iter().filter(|target| target.folders == set);
            targets.any(|target| detect::recognises(&target.product))
        };
        let sets = TABLES.iter().filter(|(set, ..)| is_recognised(set));
        sets.filter_map(|(set, ..)| folders(set)).collect()
    });
    SETS.iter().flat_map(|set| set.iter())
}

/// The file types that start games of a console, for any launcher that the app recognises.
pub(crate) fn game_types(system: &str) -> HashSet<&'static str> {
    let folders = recognised_folders().filter(|folder| folder.system == system);
    let types = folders.flat_map(|folder| &folder.extensions);
    types.map(|kind| kind.trim_start_matches('.')).collect()
}

impl FolderSet {
    /// None means that the launcher doesn't support the console.
    pub fn for_system(&self, id: &str) -> Option<&Folder> {
        self.folders.iter().find(|f| f.system == id)
    }

    /// The consoles kept in a folder, the folder's own console first. With several, ask the person.
    pub fn for_folder(&self, name: &str) -> Vec<&'static System> {
        let name = letters(name);
        let mut found: Vec<&Folder> =
            self.folders.iter().filter(|f| f.names().any(|n| letters(n) == name)).collect();
        found.sort_by_key(|f| !f.note.is_empty());
        found.iter().filter_map(|f| get(f.system)).collect()
    }

    /// Why the launcher starts no game of a console that its own list holds.
    pub fn unsupported(&self, id: &str) -> Option<&'static str> {
        self.unsupported.iter().find(|(system, _)| *system == id).map(|(_, why)| *why)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Folder> {
        self.folders.iter()
    }

    fn parse(table: &'static str, exact_case: bool) -> FolderSet {
        let folder = |[
            system,
            name,
            also,
            extensions,
            default_emulator,
            arcade_set,
            artwork,
            catalogue,
            note,
            emulators,
            emulator_note,
            former,
        ]: [&'static str; 12]| Folder {
            system,
            name,
            also: list(also, ","),
            extensions: list(extensions, " "),
            default_emulator,
            arcade_set,
            artwork: if artwork.is_empty() { name } else { artwork },
            catalogue,
            note,
            emulators: list(emulators, " | "),
            emulator_note,
            former: list(former, ","),
            exact_case,
        };
        let (folders, others): (Vec<_>, Vec<_>) =
            rows(table).map(folder).partition(|folder| !folder.name.is_empty());
        FolderSet { folders, unsupported: others.iter().map(|f| (f.system, f.note)).collect() }
    }
}

impl Folder {
    /// Whether the launcher shows files of this type. The dot is optional.
    pub fn accepts(&self, extension: &str) -> bool {
        let extension = extension.trim_start_matches('.');
        self.extensions.is_empty()
            || self.extensions.iter().map(|e| e.trim_start_matches('.')).any(|e| {
                match self.exact_case {
                    true => e == extension,
                    false => e.eq_ignore_ascii_case(extension),
                }
            })
    }

    /// The names in older versions, without the versions, and those that people use.
    pub fn former_names(&self) -> impl Iterator<Item = &'static str> {
        self.former.iter().filter_map(|name| name.split(" before ").next())
    }

    /// The name that a version of the launcher uses, such as `8.3.0`.
    pub fn name_in(&self, version: &str) -> &'static str {
        let version = numbers(version);
        let former = self.former.iter().filter_map(|former| former.split_once(" before "));
        let mut known = former.filter(|(_, newer)| !version.is_empty() && version < numbers(newer));
        known.next().map_or(self.name, |(name, _)| name)
    }

    /// Every name of the folder: its own, its top folder, the others it goes by and former ones.
    pub fn names(&self) -> impl Iterator<Item = &'static str> {
        let top = self.name.split('/').next();
        let names = [self.name].into_iter().chain(top).chain(self.also.iter().copied());
        names.chain(self.former_names())
    }
}

/// `8.4.1-stable` as 8, 4, 1.
pub(crate) fn numbers(version: &str) -> Vec<u32> {
    let end = version.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(version.len());
    version[..end].split('.').map_while(|number| number.parse().ok()).collect()
}

/// What counts in a folder name. MinUI reads only the tag at the end, so `Super Nintendo (SFC)` is `SFC`.
/// muOS ignores spaces and dashes, and people add them.
fn letters(name: &str) -> String {
    let tag = name.strip_suffix(')').and_then(|n| n.rsplit_once('(')).map_or(name, |(_, tag)| tag);
    tag.to_lowercase().replace([' ', '-', '_', '+'], "")
}

fn rows<const N: usize>(table: &'static str) -> impl Iterator<Item = [&'static str; N]> {
    table.lines().skip(1).map(|line| {
        let mut cells = line.split('\t');
        std::array::from_fn(|_| cells.next().unwrap_or_default())
    })
}

fn list(cell: &'static str, separator: &str) -> Vec<&'static str> {
    cell.split(separator).filter(|item| !item.is_empty()).collect()
}

/// Name, whether file types must match in upper and lower case, and the table.
macro_rules! tables {
    ($($name:literal $exact_case:literal),* $(,)?) => {
        [$(($name, $exact_case, include_str!(concat!("../../../data/folders/", $name, ".tsv")))),*]
    };
}
static TABLES: [(&str, bool, &str); 42] = tables![
    "vault" false,
    "es-de-windows" true,
    "es-de-macos" true,
    "es-de-linux" true,
    "es-de-android" true,
    "emudeck" true,
    "emudeck-windows" true,
    "retrodeck" true,
    "batocera" false,
    "knulli" false,
    "retrobat" false,
    "retropie" true,
    "recalbox" false,
    "arkos" true,
    "darkos" true,
    "darkosre" true,
    "rocknix" false,
    "amberelec" false,
    "emuelec" false,
    "onion" false,
    "miyoo-stock" false,
    "trimui" false,
    "crossmix" false,
    "minui" false,
    "nextui" false,
    "myminui" false,
    "pakui" false,
    "cannoli" false,
    "spruceos" false,
    "allium" false,
    "koriki" false,
    "anbernic-stock" false,
    "garlicos" false,
    "muos" false,
    "hyperspin" false,
    "retrofe" false,
    "launchbox" false,
    "openemu" false,
    "lemuroid" false,
    "neostation" false,
    "console-launcher" false,
    "romm" false,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_folders_value_of_the_rule_files_has_a_table() {
        for target in crate::rules::all() {
            assert!(
                folders(&target.folders).is_some(),
                "{}: no table {}",
                target.id,
                target.folders
            );
        }
    }
}
