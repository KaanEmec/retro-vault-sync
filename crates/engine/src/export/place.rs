//! Whether a folder can take an export, and what to know about the card in it.

use super::Request;
use super::destination::{
    self, Drive, Identity, Space, check_apart, check_closed, drive_of, identity,
};
use super::file_names::{self, FileSystem, Planned};
use super::manifest::Manifest;
use super::{Blocker, destination::usual_block};
use crate::catalog::sources::SourcePlace;
use crate::vault::Vault;
use crate::{Error, Result};
use formats::detect::{Found, detect};
use formats::model::{ExportGame, Moved};
use formats::read::handheld::console_folders;
use formats::rules::{self, Target};
use formats::write::place;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Why nothing can be written to a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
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
                "The launcher left {files} unsaved edits. They go into its list with this export."
            ),
        }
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
    for source in vault.catalog.source_places()? {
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
        true => destination::drives()?.into_iter().find(|other| {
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

/// What the card's own settings say about a console.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Settings {
    pub moved: Moved,
    pub no_titles: bool,
    pub own_pictures: bool,
}

/// Where the card's settings look for the games and pictures of a console. `listed` is any game
/// of it, and `rules` are the names that the card can hold.
pub(super) fn settings(
    root: &Path,
    target: &Target,
    listed: &ExportGame,
    rules: &[FileSystem],
    notices: &mut Vec<Notice>,
) -> Settings {
    let folder = listed.folder.clone();
    let settings = match console_folders(root, target, &folder) {
        None => return Settings::default(),
        Some(Ok(settings)) => settings,
        Some(Err(problem)) => {
            notices.push(Notice::ConsoleSettings { folder, problem });
            return Settings::default();
        }
    };
    let paths = [Some(&settings.games), settings.pictures.as_ref()].into_iter().flatten();
    let planned: Vec<_> = paths.map(|path| Planned { path: path.clone(), locked: true }).collect();
    if let Some((index, _)) = file_names::plan(&planned, rules).refused.first() {
        let problem = format!("the card can't have a folder {}", planned[*index].path);
        notices.push(Notice::ConsoleSettings { folder, problem });
        return Settings::default();
    }
    let no_titles = !target.lists.is_empty() && settings.list.is_none();
    let moved = Moved { games: Some(settings.games), pictures: settings.pictures };
    let game = ExportGame { moved: moved.clone(), ..listed.clone() };
    let lists: Vec<_> = target.lists.iter().map(|list| place(target, list, &game)).collect();
    let is_ours = |list: &String| lists.iter().any(|ours| ours.eq_ignore_ascii_case(list));
    if let Some(list) = settings.list.filter(|list| !lists.is_empty() && !is_ours(list)) {
        notices.push(Notice::MovedList { folder, list });
    }
    Settings { moved, no_titles, own_pictures: settings.own_pictures }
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

    /// Where the games and pictures of a console go, and what the person hears about it.
    fn followed(target: &str, config: &str) -> (Settings, Vec<Notice>) {
        let target = rules::get(target).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = target.options["console-config"].replace("{folder}", "PS");
        fixtures::write(dir.path(), &path, config.as_bytes());
        let game = ExportGame { system: "psx".into(), folder: "PS".into(), ..Default::default() };
        let mut notices = Vec::new();
        let found = settings(dir.path(), target, &game, &[FileSystem::Fat32], &mut notices);
        (found, notices)
    }

    #[test]
    fn settings_on_the_card_move_the_games_and_pictures() {
        let config = r#"{"rompath":"../../Games/PSX","imgpath":"/mnt/SDCARD/Art/PSX",}"#;
        let moved = Moved { games: Some("Games/PSX".into()), pictures: Some("Art/PSX".into()) };
        for (target, no_titles) in [("trimui", false), ("onion", true)] {
            let expected = Settings { moved: moved.clone(), no_titles, own_pictures: false };
            assert_eq!(followed(target, config), (expected, vec![]));
        }
    }

    #[test]
    fn settings_that_lead_nowhere_are_noticed_and_the_usual_folder_stays() {
        for config in [
            "",
            "{",
            "{}",
            r#"{"rompath":"../../../elsewhere"}"#,
            r#"{"rompath":"../.."}"#,
            r#"{"rompath":"../../Roms/A:B"}"#,
            r#"{"rompath":"../../Roms/PS","imgpath":"../../Roms/CON"}"#,
        ] {
            let (found, notices) = followed("onion", config);
            assert_eq!(found, Settings::default(), "{config}");
            let [Notice::ConsoleSettings { folder, .. }] = &notices[..] else {
                panic!("{config}: {notices:?}")
            };
            assert_eq!(folder, "PS");
            assert!(notices[0].text().contains("settings for PS can't be followed"));
        }
    }

    #[test]
    fn titles_that_the_device_takes_from_another_file_are_noticed() {
        let config = |list: &str| {
            format!(r#"{{"rompath":"../../Roms/PSX","gamelist":"../../Roms/{list}"}}"#)
        };
        assert_eq!(followed("onion", &config("PSX/miyoogamelist.xml")).1, []);
        let list = "Roms/PS/miyoogamelist.xml".into();
        let notice = Notice::MovedList { folder: "PS".into(), list };
        assert_eq!(followed("onion", &config("PS/miyoogamelist.xml")).1, [notice]);
        assert_eq!(followed("trimui", &config("PS/miyoogamelist.xml")).1, []);
    }

    #[test]
    fn carts_that_are_their_own_pictures_get_no_cover_beside_them() {
        let config = r#"{"rompath":"../../Roms/PICO","imgpath":"../../Roms/PICO"}"#;
        let found = followed("onion", config).0;
        assert_eq!((found.moved.pictures, found.own_pictures), (None, true));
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
