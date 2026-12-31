//! Lutris: a table of games in `pga.db`, and one settings file per game that names its file
//! (other-desktop.md). Most of its games run on the computer itself. Only those that an emulator
//! plays come in.

use super::database::{Database, Row, below, console, here, label, number, text, time};
use super::{ReadError, is_personal, is_personal_by_name, key, note, read_file, same_files};
use crate::detect::Found;
use crate::model::{
    Field, MediaType, SourceCollection, SourceEntry, SourceLibrary, SourceMedia, SourceSystem,
};
use crate::names::title_key;
use crate::paths::extension;
use crate::yaml;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use yaml_rust2::Yaml;

/// The data folder and the settings folder in a home folder: Lutris, and Lutris from Flatpak.
const PLACES: [(&str, &str); 2] = [
    (".local/share/lutris", ".config/lutris"),
    (".var/app/net.lutris.Lutris/data/lutris", ".var/app/net.lutris.Lutris/config/lutris"),
];

/// Runners that start programs of the computer, stores and web pages.
const NO_EMULATOR: [&str; 5] = ["linux", "wine", "steam", "flatpak", "web"];

/// Settings of a game that name its files, best first. Cemu has its own for `.wua` files, FS-UAE
/// for discs and several disks, and Hatari for its first drive.
const FILES: [&str; 5] = ["main_file", "wua_rom", "cdrom_image", "disks", "disk-a"];

/// Those that name the other disks.
const MORE_FILES: [&str; 2] = ["disks", "disk-b"];

/// Those that name a folder: of ScummVM and of EasyRPG.
const FOLDERS: [&str; 2] = ["path", "project_path"];

pub fn databases(found: &Found) -> Vec<PathBuf> {
    // In a home folder, or the data folder itself.
    let folders = PLACES.iter().map(|(data, _)| found.root.join(data));
    let places = folders.chain([found.root.clone()]).map(|data| data.join("pga.db"));
    places.filter(|path| path.is_file()).collect()
}

/// What is known without the rows of the database.
pub fn read(found: &Found) -> Result<SourceLibrary, ReadError> {
    Ok(SourceLibrary {
        product: found.product.clone(),
        version: found.version.clone(),
        lists: databases(found),
        ..SourceLibrary::default()
    })
}

pub fn read_tables(found: &Found, databases: &[Database]) -> Result<SourceLibrary, ReadError> {
    let mut library = read(found)?;
    let mut folders = BTreeMap::new();
    let mut games = Vec::new();
    let mut listed = Listed::new();
    let mut number = 0;
    for database in databases {
        let mut read = Vec::new();
        for row in database.table("games")? {
            let game = Game::read(found, database, number, row);
            listed.extend(game.paths.iter().map(|path| (path.clone(), number)));
            read.push(game);
            number += 1;
        }
        games.push(read);
    }
    for (database, games) in databases.iter().zip(&games) {
        read_library(found, database, games, &listed, &mut folders, &mut library);
    }
    for (path, consoles) in folders {
        // A folder has a console when all its games have it.
        let system = consoles[0].clone().filter(|_| consoles.iter().all(|c| *c == consoles[0]));
        library.systems.push(SourceSystem {
            folder: label(&found.root, &path),
            path: path.clone(),
            system,
        });
        library.listed_only.push(path);
    }
    library.entries.sort_by(|a, b| a.key.cmp(&b.key));
    library.notes.extend(same_files(&library.entries));
    Ok(library)
}

/// The consoles of the games in each folder.
type Folders = BTreeMap<PathBuf, Vec<Option<String>>>;

/// What Lutris says about one game.
struct Game<'a> {
    number: usize,
    row: &'a Row,
    settings: Result<Yaml, (PathBuf, String)>,
    files: Vec<PathBuf>,
    /// The folder that Lutris made or found for it.
    folder: Option<PathBuf>,
    /// All paths that show where the game lies.
    paths: Vec<PathBuf>,
}

impl Game<'_> {
    fn read<'a>(found: &Found, database: &Database, number: usize, row: &'a Row) -> Game<'a> {
        let data = database.path.parent().unwrap_or(&found.root);
        let settings = settings(data, row);
        let game = settings.as_ref().map_or(&Yaml::BadValue, |settings| &settings["game"]);
        let folder = text(row, "directory");
        let locate = |value: &Yaml| {
            let written = value.as_str().filter(|path| !path.trim().is_empty())?;
            if written.starts_with(['/', '~']) {
                return locate(found, data, written);
            }
            locate(found, data, &format!("{}/{written}", folder?))
        };
        let named = |name: &&str| match &game[*name] {
            Yaml::Array(values) => values.iter().filter_map(locate).collect(),
            value => locate(value).into_iter().collect::<Vec<_>>(),
        };
        let mut files = FILES.iter().map(named).find(|files| !files.is_empty()).unwrap_or_default();
        // The first disk is the main file, and the list has all of them.
        for disk in MORE_FILES.iter().flat_map(named) {
            if !files.contains(&disk) {
                files.push(disk);
            }
        }
        let folder = folder.and_then(|folder| self::locate(found, data, folder));
        // Programs for Windows are left out, but they show whose folder it is.
        let others = FOLDERS.iter().chain(&["exe"]).flat_map(named);
        let paths = files.iter().cloned().chain(folder.clone()).chain(others).collect();
        Game { number, row, settings, files, folder, paths }
    }

    /// The folder that ScummVM and EasyRPG start.
    fn started_folder(&self) -> Option<&str> {
        let settings = self.settings.as_ref().ok()?;
        FOLDERS.iter().find_map(|name| settings["game"][*name].as_str())
    }
}

/// Where the games lie, with a number for each game.
type Listed = BTreeSet<(PathBuf, usize)>;

fn read_library(
    found: &Found,
    database: &Database,
    games: &[Game],
    listed: &Listed,
    folders: &mut Folders,
    library: &mut SourceLibrary,
) {
    let data = database.path.parent().unwrap_or(&found.root);
    let categories = categories(database);
    let mut collections: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let (mut others, mut absent) = (0, 0);
    for game in games {
        let row = game.row;
        let runner = text(row, "runner").unwrap_or_default();
        let has_settings = text(row, "configpath").is_some();
        if runner.is_empty() || (text(row, "installed") == Some("0") && !has_settings) {
            absent += 1;
            continue;
        }
        if NO_EMULATOR.contains(&runner) {
            others += 1;
            continue;
        }
        let name = text(row, "name").unwrap_or("A game");
        let settings = match &game.settings {
            Ok(settings) => settings,
            Err((path, problem)) => {
                let text = format!("{name}: its settings can't be read: {problem}");
                library.notes.push(note("broken-list", path, text));
                continue;
            }
        };
        if game.files.is_empty() {
            let text = match game.started_folder() {
                Some(folder) => format!(
                    "{name}: Lutris starts the folder {folder}, not a file. It was left out. To \
                     bring this game in, import the folder by itself."
                ),
                None => format!("{name}: Lutris names no game file for it."),
            };
            library.notes.push(note("entry-without-file", &database.path, text));
        }
        for file in &game.files {
            if !file.exists() {
                let text = format!("{name}: the game file that Lutris names isn't there.");
                library.notes.push(note("entry-without-file", file, text));
                continue;
            }
            let whole = game_folders(game, runner, file)
                .into_iter()
                .find(|folder| is_own(data, listed, game, folder));
            if whole.is_none() && file.is_dir() {
                let text = format!(
                    "{name}: Lutris names a folder that can hold more than this game. It was \
                     left out. To bring this game in, import the folder by itself."
                );
                library.notes.push(note("entry-without-file", file, text));
                continue;
            }
            if whole.is_none() && only_starts(runner, file) {
                let text = format!(
                    "{name}: only this file came in, because its folder can hold more than this \
                     game. If it needs the files beside it, import its folder by itself."
                );
                library.notes.push(note("missing-part", file, text));
            }
            let is_program = runner == "dosbox" && !file.is_dir();
            if let Some(folder) = whole.filter(|folder| game.folder.as_deref() != Some(folder))
                && is_program
            {
                let text = format!(
                    "{name} comes in with all files of {}, because this DOS game \
                     may need them.",
                    folder.display()
                );
                library.notes.push(note("root-folder", file, text));
            }
            let path = whole.unwrap_or(file);
            let Some(folder) = path.parent().map(Path::to_path_buf) else { continue };
            let system = text(row, "platform").and_then(|name| console("lutris", name));
            let system = system.map(|system| system.id.to_string());
            let place = SourceSystem {
                folder: label(&found.root, &folder),
                path: folder.clone(),
                system: None,
            };
            let Some(key) = key(&place, path) else { continue };
            let path = path.to_path_buf();
            let mut entry =
                SourceEntry { key, folder: place.folder, path, system, ..SourceEntry::default() };
            describe(&mut entry, row, settings["game"]["core"].as_str());
            entry.media = media(data, row);
            if game.files.len() > 1 && file == &game.files[0] && whole.is_none() {
                entry.discs = (1..).zip(game.files.iter().cloned()).collect();
            }
            for &category in text(row, "id").and_then(|id| categories.get(id)).into_iter().flatten()
            {
                match category {
                    "favorite" => entry.fields.insert(Field::Favorite, "true".into()),
                    ".hidden" => entry.fields.insert(Field::Hidden, "true".into()),
                    _ => {
                        collections.entry(category).or_default().push(entry.key.clone());
                        None
                    }
                };
            }
            folders.entry(folder).or_default().push(entry.system.clone());
            library.entries.push(entry);
        }
    }
    if others > 0 {
        let text = format!(
            "{others} entries start no emulator, such as games from Steam and for Windows. \
             They were left out."
        );
        library.notes.push(note("no-emulator", &database.path, text));
    }
    if absent > 0 {
        let text = format!("{absent} entries are games that aren't installed. They were left out.");
        library.notes.push(note("not-installed", &database.path, text));
    }
    library.collections.extend(collections.into_iter().map(|(name, entries)| SourceCollection {
        name: name.to_string(),
        entries,
        missing: Vec::new(),
    }));
}

/// The names of the categories of each game. Favourites and hidden games are categories too.
fn categories(database: &Database) -> HashMap<&str, Vec<&str>> {
    let rows = |table: &str| database.tables.get(table).into_iter().flatten();
    let names: HashMap<&str, &str> =
        rows("categories").filter_map(|row| Some((text(row, "id")?, text(row, "name")?))).collect();
    let mut found: HashMap<&str, Vec<&str>> = HashMap::new();
    for row in rows("games_categories") {
        let name = text(row, "category_id").and_then(|id| names.get(id));
        if let (Some(game), Some(name)) = (text(row, "game_id"), name) {
            found.entry(game).or_default().push(name);
        }
    }
    found
}

/// The home folder that holds a data folder, and the settings folder in it.
fn home(data: &Path) -> Option<(&Path, PathBuf)> {
    let (place, config) = PLACES.iter().find(|(place, _)| data.ends_with(place))?;
    let home = data.ancestors().nth(Path::new(place).components().count())?;
    Some((home, home.join(config)))
}

/// Where a path of the settings or the table leads to.
fn locate(found: &Found, data: &Path, written: &str) -> Option<PathBuf> {
    match (written.strip_prefix("~/"), home(data)) {
        (Some(inside), Some((home, _))) => below(home, inside),
        _ => here(&found.root, written),
    }
}

/// The file with the settings of a game. Older installs keep it in the data folder.
fn settings(data: &Path, game: &Row) -> Result<Yaml, (PathBuf, String)> {
    let name = text(game, "configpath").filter(|name| !name.contains(['/', '\\']));
    let Some(name) = name else { return Ok(Yaml::BadValue) };
    let file = format!("games/{name}.yml");
    let usual = data.join(&file);
    let path = home(data).map(|(_, config)| config.join(&file)).filter(|path| path.is_file());
    let path = path.unwrap_or(usual);
    let bytes = read_file(&path).map_err(|problem| (path.clone(), problem))?;
    yaml::load(&String::from_utf8_lossy(&bytes)).map_err(|problem| (path, problem))
}

/// The end of a path in lower case, the file for 0 and the folder of the file for 1.
fn name_above(file: &Path, levels: usize) -> String {
    let path = file.ancestors().nth(levels).and_then(Path::file_name).unwrap_or_default();
    path.to_string_lossy().to_lowercase()
}

/// Whether a game has more files than this one.
fn only_starts(runner: &str, file: &Path) -> bool {
    let name = name_above(file, 0);
    matches!(name.as_str(), "eboot.bin" | "default.xex" | "default.xbe")
        || (runner == "dosbox" && ["exe", "com", "bat", "conf"].contains(&&*extension(&name)))
}

/// The folders that can hold all files of a game, best first.
fn game_folders<'a>(game: &'a Game, runner: &str, file: &'a Path) -> Vec<&'a Path> {
    let above = |levels: usize| file.ancestors().nth(levels);
    let named = game.folder.as_deref().filter(|folder| file.starts_with(folder));
    let folders = match name_above(file, 0).as_str() {
        _ if file.is_dir() => [Some(file), None],
        "eboot.bin" if name_above(file, 1) == "usrdir" => {
            // `Orbit/PS3_GAME/USRDIR` on a disc, `NPEB00000/USRDIR` for an installed game.
            [above(if name_above(file, 2) == "ps3_game" { 3 } else { 2 }), None]
        }
        "eboot.bin" | "default.xex" | "default.xbe" => {
            // Anybody's downloads can have a file with this name.
            let is_like = |folder: &&Path| has_title(game, folder) || has_console_files(folder);
            [above(1).filter(is_like), named]
        }
        // A DOS program needs the files beside it. Settings can lie away from their game.
        name if only_starts(runner, file) => {
            [named, above(1).filter(|_| extension(name) != "conf")]
        }
        _ => [None, None],
    };
    folders.into_iter().flatten().collect()
}

fn has_title(game: &Game, folder: &Path) -> bool {
    let title = text(game.row, "name").map(title_key);
    title == Some(title_key(&name_above(folder, 0)))
}

/// Whether a folder has something that only games of a PlayStation or an Xbox have, besides the
/// file that starts them.
fn has_console_files(folder: &Path) -> bool {
    let names = ["ps3_game", "sce_sys", "sce_module", "param.sfo", "nxeart", "$systemupdate"];
    std::fs::read_dir(folder).into_iter().flatten().flatten().any(|child| {
        let name = child.file_name().to_string_lossy().to_lowercase();
        let is_part = ["xex", "xbe", "xzp"].contains(&&*extension(&name));
        names.contains(&&*name) || (is_part && !name.starts_with("default."))
    })
}

/// Whether nothing else is known to lie in a folder, and it isn't that of Lutris, a drive or a
/// person's own files.
fn is_own(data: &Path, listed: &Listed, game: &Game, folder: &Path) -> bool {
    let is_personal = match has_title(game, folder) {
        true => is_personal_by_name(folder),
        false => is_personal(folder),
    };
    // Also the home folder of somebody else.
    let is_home = ["home", "users"].contains(&&*name_above(folder, 1));
    if is_personal || is_home || data.starts_with(folder) || folder.parent().is_none() {
        return false;
    }
    let below = listed.range((folder.to_path_buf(), 0)..);
    let mut below = below.take_while(|(path, _)| path.starts_with(folder));
    // One game can be there twice.
    below.all(|(path, number)| *number == game.number || game.files.contains(path))
}

fn describe(entry: &mut SourceEntry, game: &Row, core: Option<&str>) {
    let mut set = |field, value: Option<String>| entry.fields.extend(value.map(|v| (field, v)));
    set(Field::Title, text(game, "name").map(str::to_string));
    set(Field::SortTitle, text(game, "sortname").map(str::to_string));
    set(Field::ReleaseDate, number(game, "year").map(|year| format!("{year:04}")));
    set(Field::LastPlayed, number(game, "lastplayed").and_then(time));
    // In hours, with a fraction.
    let hours = number(game, "playtime");
    let seconds = hours.map(|hours| (hours * 3600.0).round()).filter(|seconds| *seconds > 0.0);
    set(Field::PlayTime, seconds.map(|seconds| seconds.to_string()));
    entry.raw.extend(hours.map(|hours| (Field::PlayTime, hours.to_string())));
    let extra = [
        ("runner", text(game, "runner")),
        ("core", core),
        ("platform", text(game, "platform")),
        ("notes", text(game, "notes")),
    ];
    let extra = extra.into_iter().filter_map(|(name, value)| Some((name.into(), value?.into())));
    entry.extra.extend(extra);
}

/// Lutris finds its pictures by the slug of a game, such as `star-otter`.
fn media(data: &Path, game: &Row) -> Vec<SourceMedia> {
    let slug = text(game, "slug").filter(|slug| !slug.contains(['/', '\\', ':']));
    let Some(slug) = slug else { return Vec::new() };
    let icons = data.with_file_name("icons").join("hicolor/128x128/apps");
    let places = [
        (MediaType::Cover, data.join("coverart"), slug.to_string()),
        (MediaType::Other, data.join("banners"), slug.to_string()),
        (MediaType::Other, icons, format!("lutris_{slug}")),
    ];
    let found = places.into_iter().filter_map(|(kind, folder, name)| {
        let files = ["jpg", "png"].map(|file_type| folder.join(format!("{name}.{file_type}")));
        let path = files.into_iter().find(|path| path.is_file())?;
        Some(SourceMedia {
            kind,
            path,
            guessed: false,
            smaller: false,
            provided: None,
            region: None,
        })
    });
    found.collect()
}
