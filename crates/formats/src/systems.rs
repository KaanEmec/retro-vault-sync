//! Consoles, and the folder each launcher keeps them in. The tables are built by `data/build/systems.py`.

use std::{collections::HashMap, sync::LazyLock};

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
    exact_case: bool,
}

/// All folders of one launcher.
#[derive(Debug)]
pub struct FolderSet(Vec<Folder>);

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

/// The console for an id, full name or folder name in any case. None for names that differ between
/// launchers, such as `NGC`: use [`FolderSet::for_folder`] for those.
pub fn find(name: &str) -> Option<&'static System> {
    // An import asks this for every folder of a source.
    static NAMES: LazyLock<[HashMap<String, &System>; 2]> = LazyLock::new(|| {
        [lower, letters].map(|key| {
            let mut names = HashMap::new();
            for system in all() {
                for name in [system.id, system.name].iter().chain(&system.aliases) {
                    names.entry(key(name)).or_insert(system);
                }
            }
            names
        })
    });
    NAMES[0].get(&lower(name)).or_else(|| NAMES[1].get(&letters(name))).copied()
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

/// The folders of all launchers, for asking which consoles use a file type.
pub fn every_folder() -> impl Iterator<Item = &'static Folder> {
    TABLES.iter().filter_map(|(name, ..)| folders(name)).flat_map(FolderSet::iter)
}

impl FolderSet {
    /// None means that the launcher doesn't support the console.
    pub fn for_system(&self, id: &str) -> Option<&Folder> {
        self.0.iter().find(|f| f.system == id)
    }

    /// The consoles kept in a folder, the folder's own console first. With several, ask the person.
    pub fn for_folder(&self, name: &str) -> Vec<&'static System> {
        let matching = |same: fn(&str, &str) -> bool| {
            let mut found: Vec<&Folder> =
                self.0.iter().filter(|f| f.names().any(|n| same(n, name))).collect();
            found.sort_by_key(|f| !f.note.is_empty());
            found
        };
        let mut found = matching(same_name);
        if found.is_empty() {
            found = matching(same_letters);
        }
        found.iter().filter_map(|f| get(f.system)).collect()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Folder> {
        self.0.iter()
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
        ]: [&'static str; 9]| Folder {
            system,
            name,
            also: list(also, ","),
            extensions: list(extensions, " "),
            default_emulator,
            arcade_set,
            artwork: if artwork.is_empty() { name } else { artwork },
            catalogue,
            note,
            exact_case,
        };
        FolderSet(rows(table).map(folder).collect())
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

    fn names(&self) -> impl Iterator<Item = &'static str> {
        let top = self.name.split('/').next();
        [self.name].into_iter().chain(top).chain(self.also.iter().copied())
    }
}

/// MinUI reads only the tag at the end, so `Super Nintendo (SFC)` is `SFC`.
fn tag(name: &str) -> &str {
    name.strip_suffix(')').and_then(|n| n.rsplit_once('(')).map_or(name, |(_, tag)| tag)
}

fn lower(name: &str) -> String {
    tag(name).to_lowercase()
}

fn same_name(a: &str, b: &str) -> bool {
    lower(a) == lower(b)
}

/// muOS ignores spaces and dashes in folder names. People add them too.
fn letters(name: &str) -> String {
    lower(name).replace([' ', '-', '_', '+'], "")
}

fn same_letters(a: &str, b: &str) -> bool {
    letters(a) == letters(b)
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
static TABLES: [(&str, bool, &str); 31] = tables![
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
    "arkos" true,
    "darkos" true,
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
    "spruceos" false,
    "allium" false,
    "koriki" false,
    "anbernic-stock" false,
    "garlicos" false,
    "muos" false,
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
