//! Libraries that a launcher keeps in SQLite. This crate knows no SQLite: [`databases`] names the
//! files, the caller reads a copy of each, and [`read_tables`] makes a library of the rows.

use super::{ReadError, lutris, openemu};
use crate::detect::Found;
use crate::model::SourceLibrary;
use crate::paths::resolve;
use crate::systems::{self, System};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A row of a table by the names of its columns, everything as text. Empty and binary values
/// are left out.
pub type Row = BTreeMap<String, String>;

/// One database with the rows of all its tables.
#[derive(Debug, Clone, Default)]
pub struct Database {
    pub path: PathBuf,
    pub tables: BTreeMap<String, Vec<Row>>,
}

impl Database {
    /// The rows of a table that every version of the launcher has.
    pub(super) fn table(&self, name: &str) -> Result<&[Row], ReadError> {
        self.tables.get(name).map(Vec::as_slice).ok_or_else(|| ReadError::Unreadable {
            path: self.path.clone(),
            problem: format!("the database has no table {name}"),
        })
    }
}

/// The databases that hold a library. Empty for launchers without one.
pub fn databases(found: &Found) -> Vec<PathBuf> {
    match found.product.as_str() {
        "openemu" => openemu::database(found).into_iter().collect(),
        "lutris" => lutris::databases(found),
        _ => Vec::new(),
    }
}

/// The library in the rows of [`databases`].
pub fn read_tables(found: &Found, databases: &[Database]) -> Result<SourceLibrary, ReadError> {
    match found.product.as_str() {
        "openemu" => openemu::read_tables(found, databases),
        "lutris" => lutris::read_tables(found, databases),
        _ => Err(ReadError::NotYet { name: found.name.clone() }),
    }
}

/// A value of a row that says something.
pub(super) fn text<'a>(row: &'a Row, column: &str) -> Option<&'a str> {
    row.get(column).map(|value| value.trim()).filter(|value| !value.is_empty())
}

/// A number above 0. These launchers write 0 for "never" and "unknown".
pub(super) fn number(row: &Row, column: &str) -> Option<f64> {
    text(row, column)?.parse().ok().filter(|number: &f64| number.is_finite() && *number > 0.0)
}

/// The console that a launcher means, by its own name for it. `None` when the name stands for
/// several, so that the content of the file decides.
pub(super) fn console(product: &str, name: &str) -> Option<&'static System> {
    let rows = include_str!("../../../../data/library-systems.tsv").lines().skip(1);
    let mut rows = rows.map(|line| line.split('\t').collect::<Vec<_>>());
    match rows.find(|row| row[0] == product && row[1].eq_ignore_ascii_case(name)) {
        Some(row) => systems::get(row[2]),
        None => systems::find(name),
    }
}

/// Where a file with a full path is now. The home folder of a backup, or one that is looked at
/// from another computer, is the root. Windows has neither `/roms` nor these launchers, so there
/// everything has to be below the root. `None` when a path leads nowhere.
pub(super) fn here(root: &Path, path: &str) -> Option<PathBuf> {
    let there = |inside: &str| match cfg!(windows) {
        true => below(root, inside),
        false => below(Path::new("/"), inside),
    };
    let inside = resolve("", path)?;
    for homes in ["home/", "Users/", "var/home/"] {
        let Some(path) = inside.strip_prefix(homes) else { continue };
        let (person, in_home) = path.split_once('/').unwrap_or((path, ""));
        let is_here = !cfg!(windows) && Path::new("/").join(homes).join(person).is_dir();
        let found = below(root, in_home)?;
        return if is_here && !found.exists() { there(&inside) } else { Some(found) };
    }
    there(&inside)
}

/// A path of a library as a path below a folder. A name of macOS or Linux can hold what leads
/// elsewhere on Windows: `C:`, `..\..` or `\\server\share`, which would even call that server.
pub(super) fn below(folder: &Path, path: &str) -> Option<PathBuf> {
    let inside = resolve("", path)?;
    let leads_away = cfg!(windows) && inside.contains(['\\', ':']);
    (!leads_away).then(|| folder.join(inside))
}

/// A folder outside the library as the source shows it: below the root, or its whole path, which
/// starts with `/` or a drive. So two folders never have the same name.
pub(super) fn label(root: &Path, folder: &Path) -> String {
    let inside = folder.strip_prefix(root).ok().filter(|inside| !inside.as_os_str().is_empty());
    inside.unwrap_or(folder).to_string_lossy().replace('\\', "/")
}

/// Seconds since 1970 as `2026-12-31T18:05:00`, in UTC.
pub(super) fn time(seconds: f64) -> Option<String> {
    // Up to the year 9999.
    let seconds = Some(seconds.floor()).filter(|s| (0.0..253_402_300_800.0).contains(s))? as i64;
    let (days, second) = (seconds / 86_400, seconds % 86_400);
    // Years start in March here, so that a leap day is the last day of its year. The 400 years
    // of an era all have the same 146,097 days.
    let days = days + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = era * 400 + year + i64::from(month <= 2);
    let (hour, minute, second) = (second / 3_600, second / 60 % 60, second % 60);
    Some(format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_become_a_date() {
        for (seconds, date) in [
            (0.0, "1970-01-01T00:00:00"),
            (951_782_400.9, "2000-02-29T00:00:00"),
            (978_307_200.0, "2001-01-01T00:00:00"),
            (1_798_740_300.0, "2026-12-31T18:05:00"),
        ] {
            assert_eq!(time(seconds).as_deref(), Some(date));
        }
        assert_eq!(time(-1.0), None);
        assert_eq!(time(1e18), None);
    }

    #[test]
    fn paths_of_another_computer_count_below_the_chosen_folder() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        fixtures::write(root, "Games/Orbit.nes", b"x");
        let nobody = "/home/nobody-has-this-name";
        let there = |path: &str| here(root, path);
        for path in ["Games/Orbit.nes", "Games/Gone.nes", "Music/../Games/Orbit.nes"] {
            let real = root.join(path.replace("Music/../", ""));
            assert_eq!(there(&format!("{nobody}/{path}")), Some(real));
        }
        assert_eq!(there(nobody), Some(root.to_path_buf()));
        // `..` can't lead out of the root unseen: this is `/Secret`, as if it was written so.
        let secret = if cfg!(windows) { root.join("Secret") } else { "/Secret".into() };
        assert_eq!(there(&format!("{nobody}/../../Secret")), Some(secret.clone()));
        assert_eq!(there("/Secret"), Some(secret));
        assert_eq!(there("/home/../../Secret"), None);
    }

    /// Asking for a file on a share would call its server.
    #[test]
    fn nothing_is_looked_up_on_this_computer_or_a_server_on_windows() {
        let root = tempfile::tempdir().unwrap();
        for path in [
            "//server/share/Orbit.nes",
            r"\\server\share\Orbit.nes",
            r"/\\server\share\Orbit.nes",
            r"/home/ada/\\server\share\Orbit.nes",
            r"/home/ada/..\..\Orbit.nes",
            r"\Windows\win.ini",
            "/Windows/win.ini",
            "/C:/Windows/win.ini",
            "C:/Windows/win.ini",
            "/home/ada/C:/Windows/win.ini",
        ] {
            if let Some(found) = here(root.path(), path).filter(|_| cfg!(windows)) {
                let inside = found.strip_prefix(root.path()).unwrap().to_str().unwrap();
                assert!(
                    !inside.contains([':', '\\']) && !inside.contains(".."),
                    "{path}: {inside}"
                );
            }
        }
    }

    #[test]
    fn two_folders_never_have_one_label() {
        let root = Path::new("/home/ada");
        assert_eq!(label(root, Path::new("/home/ada/roms")), "roms");
        assert_eq!(label(root, Path::new("/roms")), "/roms");
        assert_eq!(label(root, root), "/home/ada");
    }

    #[test]
    fn every_name_in_the_table_is_known_or_open() {
        let table = include_str!("../../../../data/library-systems.tsv");
        for line in table.lines().skip(1) {
            let [product, name, system, note] = line.split('\t').collect::<Vec<_>>()[..] else {
                panic!("{line:?} has not four cells");
            };
            assert!(super::super::can_read(product), "{product}");
            match system {
                "" => assert!(!note.is_empty(), "{name} needs a reason"),
                id => assert_eq!(console(product, name).map(|system| system.id), Some(id)),
            }
        }
    }
}
