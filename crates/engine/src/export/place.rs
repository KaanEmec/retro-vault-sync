//! Whether a folder can take an export, and what to know about the card in it.

use super::manifest::Manifest;
use super::{Blocker, Request};
use crate::catalog::sources::SourcePlace;
use crate::drive::{
    self, Drive, Identity, Space, check_apart, check_closed, drive_of, identity, usual_block,
};
use crate::file_names::FileSystem;
use crate::vault::Vault;
use crate::{Error, Result};
use formats::detect::{Found, detect};
use formats::model::ExportGame;
use formats::rules::{self, Target};
use formats::write::place;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Why nothing can be written to a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Offline,
    InVault,
    InSource,
    ReadOnly,
}

/// Something the person should know. It doesn't stop the export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "code")]
pub enum Notice {
    /// The card has none of the target's files, as if its handheld never started with it.
    NotPrepared,
    /// The device can't read a card in this format.
    FileSystem { found: String, wanted: String },
    /// Another connected card belongs to the same system, and devices often use only one.
    SecondCard { name: String },
    /// The rules were taken from another version.
    OtherVersion { found: String, rules: String },
    /// The card's settings for a console can't be followed, so its games go to the usual folder.
    ConsoleSettings { folder: String, problem: String },
    /// The device takes a console's titles from another file than the one that is written.
    MovedList { folder: String, list: String },
    /// The device takes titles from a file that the settings name, and they name none.
    NoTitles { folder: String },
    /// The games of a console are their own pictures, as with PICO-8 carts.
    OwnPictures { folder: String },
    /// Edits the launcher hadn't saved into its list. The export puts them in.
    UnsavedEdits { files: usize },
    /// A part of the library is outside the chosen folder, so the export doesn't change it.
    Elsewhere {
        what: Part,
        /// The consoles concerned. Empty for all of them.
        folders: Vec<String>,
        place: String,
        /// The folder to choose instead, when there is one.
        choose: Option<String>,
    },
    /// The launcher uses a new list beside the games from now on, and not the one that is outside
    /// the chosen folder.
    HiddenLists { folders: Vec<String>, place: String },
    /// The launcher doesn't look so deep into folders, so these games lie higher up.
    Flattened { games: usize, depth: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Games,
    Pictures,
    Lists,
    SystemFiles,
}

impl Notice {
    pub fn text(&self) -> String {
        match self {
            Notice::NotPrepared => "This card has no files of the chosen system. Start the \
                 handheld with it once, or check that this is the right card."
                .into(),
            Notice::FileSystem { found, wanted } => {
                format!("The card is formatted as {found}. The device reads {wanted}.")
            }
            Notice::SecondCard { name } => format!(
                "{name} is a card of the same system. If the handheld takes its games from \
                 that card, export to it."
            ),
            Notice::OtherVersion { found, rules } => {
                format!("The card has version {found}. The app knows version {rules}.")
            }
            Notice::ConsoleSettings { folder, problem } => format!(
                "The card's settings for {folder} can't be followed: {problem}. The games go to \
                 the usual folder, and the device may look in another one."
            ),
            Notice::MovedList { folder, list } => format!(
                "The card's settings take the titles for {folder} from {list}. The export \
                 doesn't change that file, so the device may show other titles."
            ),
            Notice::NoTitles { folder } => format!(
                "The card's settings for {folder} name no file for titles, so its games show \
                 their file names."
            ),
            Notice::OwnPictures { folder } => format!(
                "The games in {folder} are their own pictures on this card, so their covers \
                 aren't copied."
            ),
            Notice::UnsavedEdits { files } => format!(
                "The launcher left {files} unsaved edits. They go into its list with this \
                 export."
            ),
            Notice::Elsewhere { what, folders, place, choose } => {
                elsewhere(*what, folders, place, choose.as_deref())
            }
            Notice::HiddenLists { folders, place } => format!(
                "The launcher takes the games of {} from a new list beside them from now on. It \
                 has everything from the old one, which stays in {place} and isn't used any more.",
                folders.join(", ")
            ),
            Notice::Flattened { games, depth } => {
                let folders = if *depth == 1 { "folder" } else { "folders" };
                let moved = match games {
                    1 => "1 game from a deeper folder goes".into(),
                    _ => format!("{games} games from deeper folders go"),
                };
                format!("The device finds games only {depth} {folders} deep. {moved} higher up.")
            }
        }
    }
}

fn elsewhere(what: Part, folders: &[String], place: &str, choose: Option<&str>) -> String {
    let (name, result) = match what {
        Part::Games => ("games", "so they are left out"),
        Part::Pictures => ("pictures and videos", "so none are copied"),
        Part::Lists => {
            ("game lists", "so the lists stay as they are and new games show file names")
        }
        Part::SystemFiles => ("system files", "so none are copied"),
    };
    let of =
        if folders.is_empty() { String::new() } else { format!(" for {}", folders.join(", ")) };
    let text = format!("The {name}{of} are kept in {place}, outside the chosen folder, {result}.");
    match choose {
        Some(folder) => format!("{text} To export them too, choose {folder} instead."),
        None => text,
    }
}

pub(super) struct Look {
    pub identity: Identity,
    pub file_system: String,
    pub space: Space,
    /// Rules that names have to follow.
    pub rules: Vec<FileSystem>,
    pub launcher_version: Option<String>,
    pub notices: Vec<Notice>,
    pub blockers: Vec<Blocker>,
}

/// Looks for a reason not to write to `root`, before anything is chosen or planned.
pub fn problem(vault: &Vault, root: &Path) -> Result<Option<Problem>> {
    match drive_of(root) {
        Err(Error::DestinationOffline(_)) => return Ok(Some(Problem::Offline)),
        Err(e) => return Err(e),
        Ok(_) => {}
    }
    let refused = |checked: Result<()>| match checked {
        Err(Error::Refused(_)) => Ok(true),
        other => other.map(|()| false),
    };
    if refused(check_apart(root, &[vault.root().to_path_buf()]))? {
        return Ok(Some(Problem::InVault));
    }
    if refused(check_apart(root, &source_folders(vault, root)?))? {
        return Ok(Some(Problem::InSource));
    }
    Ok((!is_writable(root)).then_some(Problem::ReadOnly))
}

/// The folders with the games, pictures and lists of every source that is still there. An
/// export changes lists without a question, so they matter as much as the games.
fn source_folders(vault: &Vault, destination: &Path) -> Result<Vec<PathBuf>> {
    let written = Manifest::load(destination, &[])?;
    // Another card can have the path of a source that isn't connected any more. After an export
    // it has the same files as well, and those are the app's own copies.
    let is_original = |file: &PathBuf| file.exists() && !written.has(file);
    let mut folders = Vec::new();
    for source in vault.catalog.source_places(&drive::volume(destination)?)? {
        let beside = [lists(&source), source.media].concat();
        if source.files.iter().chain(&beside).any(is_original) {
            folders.extend(source.games.into_values());
            folders.extend(beside.iter().filter_map(|file| file.parent()).map(Path::to_path_buf));
        }
    }
    folders.retain(|folder| folder.is_dir());
    folders.sort();
    folders.dedup();
    Ok(folders)
}

/// Where a library of this product keeps its lists.
fn lists(source: &SourcePlace) -> Vec<PathBuf> {
    let mut lists = Vec::new();
    for target in rules::all().iter().filter(|target| target.product == source.product) {
        for folder in source.games.keys() {
            let game = ExportGame { folder: folder.clone(), ..Default::default() };
            let of_folder = target.lists.iter().map(|list| place(target, list, &game));
            lists.extend(of_folder.map(|list| source.root.join(list)));
        }
    }
    lists
}

/// Fails with the same words for every caller that goes on to write.
pub(super) fn check(vault: &Vault, root: &Path) -> Result<()> {
    let why = match problem(vault, root)? {
        None => return Ok(()),
        Some(Problem::Offline) => return Err(Error::DestinationOffline(root.to_path_buf())),
        Some(Problem::InVault) => "it overlaps the vault",
        Some(Problem::InSource) => "games were imported from there, and that folder stays as it is",
        Some(Problem::ReadOnly) => "it is read-only",
    };
    Err(Error::Refused(format!("{} can't take an export: {why}", root.display())))
}

pub(super) fn look(vault: &Vault, request: &Request, target: &Target) -> Result<Look> {
    check(vault, &request.root)?;
    let drive = drive_of(&request.root)?;
    let here = recognise(&request.root, target);
    let runs_on_card = target.runs_on.iter().all(|system| system == "card");
    let is_card = runs_on_card && same_place(&drive.mount, &request.root);
    let second = match is_card {
        false => None,
        true => drive::drives()?.into_iter().find(|other| {
            let connected = other.removable && other.space.is_some() && other.mount != drive.mount;
            connected && recognise(&other.mount, target).is_some()
        }),
    };
    let recognised = here.is_some();
    let launcher_version = here.and_then(|found| found.version);
    let mut blockers = Vec::new();
    for name in &target.close {
        match check_closed(std::slice::from_ref(name)) {
            Err(Error::Refused(_)) => blockers.push(Blocker::ProgramOpen { name: name.clone() }),
            other => other?,
        }
    }
    let unknown = Space { total: 0, free: u64::MAX, block: usual_block(&drive.file_system, 0) };
    if let Some(file) = &target.start_partition
        && request.root.join(file).is_file()
    {
        let text = format!(
            "This is the partition that the device starts from. The games are on another one. If \
             this computer doesn't show it, it has a format that only Linux reads. Then export to \
             the device over the network, with {} running.",
            target.name
        );
        blockers.push(Blocker::OtherFolder { text });
    }
    let mut notices = notices(target, is_card, recognised, launcher_version.as_deref(), second);
    notices.extend(wrong_format(target, &drive.file_system).filter(|_| is_card));
    Ok(Look {
        identity: identity(&request.root)?,
        rules: name_rules(&drive.file_system, target),
        notices,
        space: drive.space.unwrap_or(unknown),
        file_system: drive.file_system,
        launcher_version,
        blockers,
    })
}

/// The target's own files in this folder, also inside another product such as EmuDeck.
fn recognise(root: &Path, target: &Target) -> Option<Found> {
    let mut found = detect(root);
    while let Some(this) = found.pop() {
        if this.product == target.product
            && this.targets.contains(&target.id)
            && same_place(&this.root, root)
        {
            return Some(this);
        }
        found.extend(this.inside.map(|inside| *inside));
    }
    None
}

fn notices(
    target: &Target,
    is_card: bool,
    recognised: bool,
    version: Option<&str>,
    second: Option<Drive>,
) -> Vec<Notice> {
    let mut notices = Vec::new();
    if is_card && !recognised && !target.detect.is_empty() {
        notices.push(Notice::NotPrepared);
    }
    notices.extend(second.map(|drive| Notice::SecondCard { name: drive.name }));
    if let Some(found) = version.filter(|found| !target.version.contains(found)) {
        let rules = target.version.clone();
        notices.push(Notice::OtherVersion { found: found.into(), rules });
    }
    notices
}

fn wrong_format(target: &Target, file_system: &str) -> Option<Notice> {
    let found = FileSystem::parse(file_system)?;
    let reads = |name: &String| FileSystem::parse(name) == Some(found);
    let wanted = &target.file_systems;
    (!wanted.is_empty() && !wanted.iter().any(reads))
        .then(|| Notice::FileSystem { found: file_system.into(), wanted: wanted.join(" or ") })
}

/// The drive's own rules, and those of the system that will read it.
pub(super) fn name_rules(file_system: &str, target: &Target) -> Vec<FileSystem> {
    let mut rules = vec![FileSystem::parse(file_system).unwrap_or(FileSystem::ExFat)];
    for (system, rule) in [("windows", FileSystem::Ntfs), ("android", FileSystem::Android)] {
        if target.runs_on.iter().any(|runs_on| runs_on == system) && !rules.contains(&rule) {
            rules.push(rule);
        }
    }
    rules
}

fn same_place(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// A card's lock and a read-only mount show up here, without writing anything.
#[cfg(unix)]
fn is_writable(folder: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(folder.as_os_str().as_bytes()) else { return false };
    // SAFETY: `path` is a C string that lives through the call.
    unsafe { libc::access(path.as_ptr(), libc::W_OK) == 0 }
}

/// Windows has no such question. The first write finds out.
#[cfg(not(unix))]
fn is_writable(_folder: &Path) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::vault;
    use formats::rules;
    use std::fs;

    fn drive(name: &str) -> Drive {
        Drive {
            name: name.into(),
            mount: format!("/Volumes/{name}").into(),
            file_system: "msdos".into(),
            source: "disk9".into(),
            removable: true,
            network: false,
            space: None,
        }
    }

    #[test]
    fn a_card_its_handheld_never_set_up_is_noticed() {
        let onion = rules::get("onion").unwrap();
        assert_eq!(notices(onion, true, false, None, None), [Notice::NotPrepared]);
        assert_eq!(notices(onion, true, true, None, None), []);
        // A folder on the computer that is copied to a card later.
        assert_eq!(notices(onion, false, false, None, None), []);
    }

    #[test]
    fn a_second_card_and_another_version_are_noticed() {
        let onion = rules::get("onion").unwrap();
        let found = notices(onion, true, true, Some("9.9"), Some(drive("GAMES2")));
        assert_eq!(found.len(), 2);
        assert!(found[0].text().contains("GAMES2"));
        assert!(found[1].text().contains("9.9") && found[1].text().contains("4.3.1-1"));
        assert_eq!(notices(onion, true, true, Some("4.3.1-1"), None), []);
    }

    #[test]
    fn a_format_that_the_device_cannot_read_is_noticed() {
        let onion = rules::get("onion").unwrap();
        assert_eq!(wrong_format(onion, "msdos"), None);
        let text = wrong_format(onion, "exfat").unwrap().text();
        assert_eq!(text, "The card is formatted as exfat. The device reads FAT32.");
    }

    #[test]
    fn a_card_is_recognised_with_its_version() {
        let onion = rules::get("onion").unwrap();
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(recognise(dir.path(), onion), None);
        fixtures::write(dir.path(), ".tmp_update/onionVersion/version.txt", b"4.2.0");
        let found = recognise(dir.path(), onion).unwrap();
        assert_eq!(found.version.as_deref(), Some("4.2.0"));
    }

    #[test]
    fn the_vault_and_a_read_only_folder_cannot_take_an_export() {
        let (dir, vault) = vault();
        let inside = vault.root().join("roms");
        assert_eq!(problem(&vault, &inside).unwrap(), Some(Problem::InVault));
        assert_eq!(problem(&vault, dir.path()).unwrap(), Some(Problem::InVault));

        let free = dir.path().join("card");
        fs::create_dir(&free).unwrap();
        assert_eq!(problem(&vault, &free).unwrap(), None);
        assert_eq!(problem(&vault, &dir.path().join("gone")).unwrap(), Some(Problem::Offline));
    }

    #[test]
    fn an_imported_card_is_recognised_wherever_it_appears() {
        let (dir, vault) = vault();
        let card = dir.path().join("card");
        fixtures::write(&card, "ROMs/gb/Orbit.gb", b"orbit");
        fixtures::write(&card, "ES-DE/gamelists/gb/gamelist.xml", b"<gameList />");
        // The drive of the test appeared at another path when the card was imported.
        let now = drive::volume(&card).unwrap();
        let then = drive::Volume { mount: "/Volumes/OLD NAME".into(), ..now.clone() };
        let place = |path: &Path| {
            // A Mac shows its data drive at `/` as well.
            let below = path.strip_prefix(&now.mount).or_else(|_| path.strip_prefix("/"));
            then.mount.join(below.unwrap())
        };
        let real = card.canonicalize().unwrap();
        let entry = formats::model::SourceEntry {
            key: "gb/Orbit.gb".into(),
            folder: "gb".into(),
            path: place(&real.join("ROMs/gb/Orbit.gb")),
            ..Default::default()
        };
        let root = place(&real);
        let root = root.to_string_lossy();
        let source = vault.catalog.add_source_on(&then, "es-de", None, &root).unwrap();
        vault.catalog.keep_record(source, None, &entry).unwrap();
        assert_eq!(problem(&vault, &card).unwrap(), Some(Problem::InSource));
        // Only the list is left of it.
        fs::remove_dir_all(card.join("ROMs")).unwrap();
        assert_eq!(problem(&vault, &card).unwrap(), Some(Problem::InSource));
    }

    #[test]
    fn an_imported_library_is_never_an_export_destination() {
        let (dir, vault) = vault();
        let games = dir.path().join("old/ROMs/psx/Sea");
        fixtures::write(&games, "Voyage.chd", b"voyage");
        fs::create_dir(dir.path().join("old/out")).unwrap();
        let entry = formats::model::SourceEntry {
            key: "psx/Sea/Voyage.chd".into(),
            folder: "psx".into(),
            path: games.join("Voyage.chd"),
            ..Default::default()
        };
        let source = vault.catalog.add_source("es-de", None, "/old").unwrap();
        vault.catalog.keep_record(source, None, &entry).unwrap();
        let old = dir.path().join("old");
        assert_eq!(problem(&vault, &old).unwrap(), Some(Problem::InSource));
        assert_eq!(problem(&vault, &games).unwrap(), Some(Problem::InSource));
        assert_eq!(problem(&vault, &old.join("out")).unwrap(), None);
        // Another card with the same path, after the old one is gone.
        fs::remove_dir_all(old.join("ROMs")).unwrap();
        assert_eq!(problem(&vault, &old).unwrap(), None);
    }
}
