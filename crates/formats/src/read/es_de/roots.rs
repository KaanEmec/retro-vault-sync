//! Where ES-DE, EmuDeck and RetroDECK keep games, lists and artwork. Every one of these
//! folders can be moved, so the settings come before the usual places. Cannoli can move only
//! its games.

use super::super::{ReadError, note, read_file};
use crate::detect::Found;
use crate::gamelist::xml;
use crate::model::Note;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Roots {
    pub games: PathBuf,
    /// The folder with `collections` and `custom_systems`, if it is on this computer.
    pub app_data: Option<PathBuf>,
    pub lists: Option<PathBuf>,
    pub media: Option<PathBuf>,
    pub bios: Option<PathBuf>,
    pub saves: Option<PathBuf>,
    /// The usual games folder, when the settings name another one.
    pub unused_games: Option<PathBuf>,
    /// A list beside the games counts.
    pub lists_beside_games: bool,
}

/// The folders of ES-DE that EmuDeck uses, on Linux and on Windows.
const EMUDECK_DATA: [&str; 2] = ["ES-DE", "AppData/Roaming/EmuDeck/EmulationStation-DE/ES-DE"];
const RETRODECK: &str = ".var/app/net.retrodeck.retrodeck/config";

/// Names and values from a settings file.
type Values = BTreeMap<String, String>;

pub(super) fn find(found: &Found, notes: &mut Vec<Note>) -> Result<Roots, ReadError> {
    match found.product.as_str() {
        "emudeck" => emudeck(found, notes),
        "retrodeck" => retrodeck(found, notes),
        _ => es_de(found, notes),
    }
}

fn es_de(found: &Found, notes: &mut Vec<Note>) -> Result<Roots, ReadError> {
    let inside = ["ES-DE", ".emulationstation"].map(|name| found.root.join(name));
    let app_data = first_folder(inside).unwrap_or_else(|| found.root.clone());
    let home = app_data.parent().unwrap_or(&app_data).to_path_buf();
    let settings = es_settings(&app_data, notes);
    let places = Places { found, home: &home };
    // Without a setting it is this folder. On Android the setting is never written.
    let games = places.locate("games", settings.get("ROMDirectory").map_or("~/ROMs", |v| v))?;
    let media = match settings.get("MediaDirectory") {
        Some(folder) => places.artwork(folder)?,
        None => first_folder([app_data.join("downloaded_media")]),
    };
    Ok(Roots {
        lists: first_folder([app_data.join("gamelists")]),
        unused_games: unused(&home.join("ROMs"), &games),
        lists_beside_games: beside_games(&settings),
        games,
        media,
        app_data: Some(app_data),
        ..Roots::default()
    })
}

/// Where the settings in a home folder put a launcher's folders, by the names of the settings.
/// Empty for a launcher whose folders don't move, and for a folder without such settings.
pub fn folder_settings(home: &Path, product: &str) -> BTreeMap<String, PathBuf> {
    let mut values = match product {
        "emudeck" => emudeck_settings(home),
        "retrodeck" => retrodeck_settings(&home.join(RETRODECK).join("retrodeck")),
        "cannoli" => cannoli_settings(home),
        _ => return BTreeMap::new(),
    };
    if product == "emudeck"
        && let Some(app_data) = first_folder(EMUDECK_DATA.map(|folder| home.join(folder)))
    {
        let mut of_es_de = es_settings(&app_data, &mut Vec::new());
        values.extend(of_es_de.remove_entry("MediaDirectory"));
    }
    values.into_iter().map(|(name, value)| (name, on_this_computer(home, &value))).collect()
}

/// The same for ES-DE as well. An export doesn't follow its settings by itself. They only say
/// which folders to propose.
pub fn folders_in_use(home: &Path, product: &str) -> BTreeMap<String, PathBuf> {
    if product != "es-de" {
        return folder_settings(home, product);
    }
    let app_data = first_folder(["ES-DE", ".emulationstation"].map(|name| home.join(name)));
    let settings = app_data.map(|data| es_settings(&data, &mut Vec::new())).unwrap_or_default();
    settings.into_iter().map(|(name, value)| (name, on_this_computer(home, &value))).collect()
}

/// The settings lie in the home folder, so a `/home/deck` that isn't on this computer is it.
fn on_this_computer(home: &Path, configured: &str) -> PathBuf {
    let path = expand(home, configured);
    let device_home: PathBuf = path.components().take(3).collect();
    match path.strip_prefix(&device_home) {
        Ok(rest) if device_home.starts_with("/home") && !device_home.exists() => home.join(rest),
        _ => path,
    }
}

fn emudeck_settings(home: &Path) -> Values {
    let files = [
        ".config/EmuDeck/settings.sh",
        "emudeck/settings.sh",
        "AppData/Roaming/EmuDeck/settings.ps1",
    ];
    let settings = files.iter().find_map(|file| read_file(&home.join(file)).ok());
    settings.map(|bytes| assignments(&bytes)).unwrap_or_default()
}

fn emudeck(found: &Found, notes: &mut Vec<Note>) -> Result<Roots, ReadError> {
    let home = &found.root;
    let settings = emudeck_settings(home);
    let places = Places { found, home };
    let usual = first_folder([home.join("Emulation")]).unwrap_or_else(|| home.clone());
    let games = match settings.get("romsPath") {
        Some(folder) => places.locate("games", folder)?,
        None => {
            notes.push(assumed(&usual));
            places.locate("games", &usual.join("roms").to_string_lossy())?
        }
    };
    // A card that was moved by itself has the other folders beside the games.
    let tree = games.parent().unwrap_or(&games).to_path_buf();
    let lists = tree.join("storage/es-de/gamelists");
    // On Linux this is a link to ES-DE in the home folder, on Windows a real folder.
    let behind_link = lists.canonicalize().ok().and_then(|p| Some(p.parent()?.to_path_buf()));
    let app_data = first_folder(EMUDECK_DATA.map(|folder| home.join(folder)))
        .or(behind_link.filter(|folder| folder.join("settings").is_dir()));
    if app_data.is_none() && !lists.is_dir() {
        let text = "EmuDeck keeps its game lists in the home folder of the device, which isn't \
                    here. Titles and other details stay behind. Choose the home folder to get them.";
        notes.push(note("lists-elsewhere", &lists, text));
    }
    let es_settings = app_data.as_deref().map(|data| es_settings(data, notes)).unwrap_or_default();
    // EmuDeck's own settings name the wrong artwork folder on Windows.
    let media = match es_settings.get("MediaDirectory") {
        Some(folder) => places.artwork(folder)?,
        None => first_folder(["tools", "storage"].map(|f| tree.join(f).join("downloaded_media"))),
    };
    let or_usual = |key: &str, name: &str| {
        let folder = settings.get(key).and_then(|folder| places.known(folder));
        folder.or_else(|| first_folder([tree.join(name)]))
    };
    Ok(Roots {
        lists: first_folder(app_data.iter().map(|d| d.join("gamelists")).chain([lists])),
        bios: or_usual("biosPath", "bios"),
        saves: or_usual("savesPath", "saves"),
        unused_games: unused(&usual.join("roms"), &games),
        lists_beside_games: beside_games(&es_settings),
        games,
        media,
        app_data,
    })
}

fn retrodeck(found: &Found, notes: &mut Vec<Note>) -> Result<Roots, ReadError> {
    let home = &found.root;
    let config = home.join(RETRODECK);
    let settings = retrodeck_settings(&config.join("retrodeck"));
    let places = Places { found, home };
    let usual = first_folder([home.join("retrodeck")]).unwrap_or_else(|| home.clone());
    // Asked first, because the answer often leads to the other folders too.
    let games = match settings.get("roms_path") {
        Some(folder) => places.locate("games", folder)?,
        None => {
            notes.push(assumed(&usual));
            places.locate("games", &usual.join("roms").to_string_lossy())?
        }
    };
    let own = settings.get("rd_home_path").and_then(|folder| places.known(folder)).unwrap_or(usual);
    let app_data = own.join("ES-DE");
    let media = match settings.get("downloaded_media_path") {
        Some(folder) => places.artwork(folder)?,
        // Before 0.8.1 the folders of ES-DE lay beside the games.
        None => first_folder([app_data.join("downloaded_media"), own.join("downloaded_media")]),
    };
    let bios = settings.get("bios_path").and_then(|folder| places.known(folder));
    Ok(Roots {
        // The link in the settings leads to the folder in use when an old one was left behind.
        lists: first_folder([
            config.join("ES-DE/gamelists"),
            app_data.join("gamelists"),
            own.join("gamelists"),
        ]),
        bios: bios.or_else(|| first_folder([own.join("bios")])),
        unused_games: unused(&own.join("roms"), &games),
        lists_beside_games: beside_games(&es_settings(&config.join("ES-DE"), notes)),
        app_data: first_folder([app_data]),
        games,
        media,
        saves: None,
    })
}

/// The folder with Cannoli's games, which its advanced settings can move.
pub(in crate::read) fn cannoli_games(
    found: &Found,
    notes: &mut Vec<Note>,
) -> Result<Option<PathBuf>, ReadError> {
    let home = &found.root;
    if let Some((configured, folder)) = taken_by_name(home, &found.product) {
        let text = format!(
            "The settings keep the games in {configured}. This folder was read for it, because \
             the folders have the same name. Check that these are the right games."
        );
        notes.push(note("assumed-folders", &folder, text));
    }
    let settings = cannoli_settings(home);
    let places = Places { found, home };
    settings.get("rom_directory").map(|folder| places.locate("games", folder)).transpose()
}

fn cannoli_settings(home: &Path) -> Values {
    let by_name = taken_by_name(home, "cannoli").map(|(_, folder)| folder.display().to_string());
    let folder = by_name.or_else(|| rom_directory(home));
    folder.map(|folder| ("rom_directory".into(), folder)).into_iter().collect()
}

fn rom_directory(home: &Path) -> Option<String> {
    let json = read_file(&home.join("Config/settings.json")).ok()?;
    let json: serde_json::Value = serde_json::from_slice(&json).ok()?;
    let folder = json["rom_directory"].as_str()?.trim();
    (!folder.is_empty()).then(|| folder.into())
}

/// `/storage/1A2B-3C4D/Cannoli/Games` in Cannoli's settings, and the `Games` below a chosen folder
/// `Cannoli` that is taken for it. Nothing here can tell whether it is on another storage of the
/// device, so the person has to hear about it.
pub fn taken_by_name(home: &Path, product: &str) -> Option<(String, PathBuf)> {
    let configured = rom_directory(home).filter(|_| product == "cannoli")?;
    let name = home.file_name()?.to_string_lossy();
    let (_, inside) = configured.split_once(&format!("/{name}/"))?;
    let folder = home.join(inside.split('/').collect::<PathBuf>());
    let is_guess = folder.is_dir() && !Path::new(&configured).is_dir();
    is_guess.then_some((configured, folder))
}

/// Finds folders that the settings of another computer may name.
pub(in crate::read) struct Places<'a> {
    pub found: &'a Found,
    /// What `~` stands for.
    pub home: &'a Path,
}

impl Places<'_> {
    pub fn locate(&self, holds: &'static str, configured: &str) -> Result<PathBuf, ReadError> {
        self.known(configured).ok_or_else(|| self.question(holds, configured))
    }

    /// Artwork can be left out: an empty path is the answer for that.
    fn artwork(&self, configured: &str) -> Result<Option<PathBuf>, ReadError> {
        if self.found.moved.get(configured).is_some_and(|path| path.as_os_str().is_empty()) {
            return Ok(None);
        }
        self.locate("artwork", configured).map(Some)
    }

    pub fn known(&self, configured: &str) -> Option<PathBuf> {
        first_folder(self.found.moved.get(configured).cloned())
            .or_else(|| first_folder([expand(self.home, configured)]))
            .or_else(|| self.answered(configured))
    }

    /// Where the person's answers lead, without a look at the configured folder itself.
    pub fn answered(&self, configured: &str) -> Option<PathBuf> {
        let moved = &self.found.moved;
        let carried = moved.iter().filter_map(|(old, new)| carry(old, new, configured));
        first_folder(moved.get(configured).cloned().into_iter().chain(carried))
    }

    pub fn question(&self, holds: &'static str, configured: &str) -> ReadError {
        ReadError::FolderMissing {
            holds,
            configured: configured.into(),
            suggestion: self.suggestion(configured),
            link_to: None,
            games: None,
        }
    }

    /// The longest end of the path that leads to a folder near the library.
    fn suggestion(&self, configured: &str) -> Option<PathBuf> {
        let parts = parts(configured);
        let bases = [Some(self.home), self.home.parent()];
        (0..parts.len()).find_map(|start| {
            let end: PathBuf = parts[start..].iter().collect();
            first_folder(bases.into_iter().flatten().map(|base| base.join(&end)))
        })
    }
}

fn expand(home: &Path, configured: &str) -> PathBuf {
    // `%ESPATH%` is the program's folder, which holds the data folder in a portable setup.
    let start = ["~", "$HOME", "%ESPATH%"].iter().find_map(|s| configured.strip_prefix(s));
    match start {
        Some(rest) => home.join(rest.replace('\\', "/").trim_start_matches('/')),
        None => PathBuf::from(configured),
    }
}

/// If `/home/deck/ROMs` is now `/Volumes/Card/ROMs`, then `/home/deck` is `/Volumes/Card`,
/// and that also says where `/home/deck/media` is.
fn carry(old: &str, new: &Path, configured: &str) -> Option<PathBuf> {
    let (mut old, mut new) = (parts(old), new.to_path_buf());
    while let (Some(last), Some(name)) = (old.last(), new.file_name())
        && *last == name.to_string_lossy()
    {
        old.pop();
        new.pop();
    }
    let configured = parts(configured);
    let rest = configured.strip_prefix(old.as_slice()).filter(|_| !old.is_empty())?;
    Some(new.join(rest.iter().collect::<PathBuf>()))
}

fn parts(path: &str) -> Vec<&str> {
    path.split(['/', '\\']).filter(|part| !part.is_empty()).collect()
}

/// Never a relative path, because that would depend on where the app was started.
fn first_folder(folders: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    folders.into_iter().find(|folder| folder.is_absolute() && folder.is_dir())
}

fn unused(usual: &Path, games: &Path) -> Option<PathBuf> {
    let real = usual.canonicalize().ok()?;
    (real != games.canonicalize().ok()?).then(|| usual.to_path_buf())
}

fn assumed(folder: &Path) -> Note {
    let text = "The settings that name the folders aren't here, so the usual ones were read. \
                Check that no games are missing.";
    note("assumed-folders", folder, text)
}

/// The three values this app needs. The file also holds the scraper's password, so nothing
/// else ever leaves this function.
fn es_settings(app_data: &Path, notes: &mut Vec<Note>) -> Values {
    let path = app_data.join("settings/es_settings.xml");
    let mut values = Values::new();
    let Ok(bytes) = read_file(&path) else { return values };
    let Ok(elements) = xml::elements(&String::from_utf8_lossy(&bytes)) else {
        let text = "The settings can't be read, so the usual folders are used.";
        notes.push(note("broken-config", &path, text));
        return values;
    };
    for element in elements {
        let attribute = |name: &str| {
            element.attributes.iter().find(|(n, _)| n == name).map(|(_, value)| value.clone())
        };
        let (Some(name), Some(value)) = (attribute("name"), attribute("value")) else { continue };
        let wanted = ["ROMDirectory", "MediaDirectory", "LegacyGamelistFileLocation"];
        if wanted.contains(&name.as_str()) && !value.is_empty() {
            values.insert(name, value);
        }
    }
    values
}

fn beside_games(settings: &Values) -> bool {
    settings.get("LegacyGamelistFileLocation").is_some_and(|value| value == "true")
}

/// `romsPath="/home/deck/Emulation/roms"` in a shell or PowerShell file, which is never run.
fn assignments(bytes: &[u8]) -> Values {
    let text = String::from_utf8_lossy(bytes);
    let lines = text.lines().filter_map(|line| line.split_once('='));
    let wanted = ["emulationPath", "romsPath", "biosPath", "savesPath", "toolsPath", "storagePath"];
    lines
        .map(|(name, value)| {
            let name = name.trim().trim_start_matches("export ").trim_start_matches('$').trim();
            (name.to_string(), value.trim().trim_matches(['"', '\'']).to_string())
        })
        .filter(|(name, value)| wanted.contains(&name.as_str()) && !value.is_empty())
        .collect()
}

/// The paths by their names in `retrodeck.json`. Before 0.10 it was `retrodeck.cfg`.
fn retrodeck_settings(folder: &Path) -> Values {
    let wanted = [
        ("rd_home_path", "rdhome"),
        ("roms_path", "roms_folder"),
        ("bios_path", "bios_folder"),
        ("saves_path", "saves_folder"),
        ("states_path", "states_folder"),
        ("downloaded_media_path", "media_folder"),
    ];
    let mut values = Values::new();
    let json = fs::read(folder.join("retrodeck.json")).ok();
    let json = json.and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
    let cfg = fs::read_to_string(folder.join("retrodeck.cfg")).unwrap_or_default();
    for (name, old_name) in wanted {
        let value = match &json {
            Some(json) => json["paths"][name].as_str(),
            None => cfg.lines().find_map(|line| line.strip_prefix(old_name)?.strip_prefix('=')),
        };
        if let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) {
            values.insert(name.into(), value.into());
        }
    }
    values
}
