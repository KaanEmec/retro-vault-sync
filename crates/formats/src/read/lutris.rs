//! Lutris: a table of games in `pga.db`, and one settings file per game that names its file
//! (other-desktop.md). Most of its games run on the computer itself. Only those that an emulator
//! plays come in.

use super::database::{Database, Row, console, here, label, number, text, time};
use super::{ReadError, key, note, read_file};
use crate::detect::Found;
use crate::model::{
    Field, MediaType, Note, SourceCollection, SourceEntry, SourceLibrary, SourceMedia, SourceSystem,
};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use yaml_rust2::{Yaml, YamlLoader};

/// The data folder below the root and the settings folder beside it: Lutris in a home folder,
/// from Flatpak, or the data folder itself.
const PLACES: [(&str, &str); 3] = [
    (".local/share/lutris", ".config/lutris"),
    (".var/app/net.lutris.Lutris/data/lutris", ".var/app/net.lutris.Lutris/config/lutris"),
    ("", ""),
];

/// Runners that start programs of the computer, stores and web pages.
const NO_EMULATOR: [&str; 5] = ["linux", "wine", "steam", "flatpak", "web"];

/// Settings of a game that name its files, best first. Cemu has its own for `.wua` files, FS-UAE
/// for discs and several disks, and Hatari for its first disk.
const FILES: [&str; 5] = ["main_file", "wua_rom", "cdrom_image", "disks", "disk-a"];

pub fn databases(found: &Found) -> Vec<PathBuf> {
    let places = PLACES.iter().map(|(data, _)| found.root.join(data).join("pga.db"));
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
    for database in databases {
        read_library(found, database, &mut folders, &mut library)?;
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
    Ok(library)
}

/// The consoles of the games in each folder.
type Folders = BTreeMap<PathBuf, Vec<Option<String>>>;

fn read_library(
    found: &Found,
    database: &Database,
    folders: &mut Folders,
    library: &mut SourceLibrary,
) -> Result<(), ReadError> {
    let data = database.path.parent().unwrap_or(&found.root);
    let categories = categories(database);
    let mut collections: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut others = 0;
    let games = database.table("games")?;
    for game in games {
        let runner = text(game, "runner").unwrap_or_default();
        if runner.is_empty() || NO_EMULATOR.contains(&runner) {
            others += 1;
            continue;
        }
        let name = text(game, "name").unwrap_or("A game");
        let settings = match settings(found, data, game) {
            Ok(settings) => settings,
            Err((path, problem)) => {
                let text = format!("{name}: its settings can't be read: {problem}");
                library.notes.push(note("broken-list", &path, text));
                continue;
            }
        };
        let files = files(found, game, &settings["game"]);
        if files.is_empty() {
            let text = format!("{name}: Lutris names no game file for it.");
            library.notes.push(note("entry-without-file", &database.path, text));
        }
        for file in files {
            if !file.exists() {
                let text = format!("{name}: the game file that Lutris names isn't there.");
                library.notes.push(note("entry-without-file", &file, text));
                continue;
            }
            // A folder that several games share, such as `Games`, is none of them.
            let own = text(game, "directory").filter(|folder| {
                games.iter().filter(|game| text(game, "directory") == Some(folder)).count() == 1
            });
            let path = whole_game(own, runner, file, &mut library.notes);
            let Some(folder) = path.parent().map(Path::to_path_buf) else { continue };
            let system = text(game, "platform").and_then(|name| console("lutris", name));
            let system = system.map(|system| system.id.to_string());
            let place = SourceSystem {
                folder: label(&found.root, &folder),
                path: folder.clone(),
                system: None,
            };
            let Some(key) = key(&place, &path) else { continue };
            let mut entry =
                SourceEntry { key, folder: place.folder, path, system, ..SourceEntry::default() };
            describe(&mut entry, game, settings["game"]["core"].as_str());
            entry.media = media(data, game);
            for &category in
                text(game, "id").and_then(|id| categories.get(id)).into_iter().flatten()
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
    library.collections.extend(collections.into_iter().map(|(name, entries)| SourceCollection {
        name: name.to_string(),
        entries,
        missing: Vec::new(),
    }));
    Ok(())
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

/// The file with the settings of a game. Older installs keep it in the data folder.
fn settings(found: &Found, data: &Path, game: &Row) -> Result<Yaml, (PathBuf, String)> {
    let Some(name) = text(game, "configpath") else { return Ok(Yaml::BadValue) };
    let place = PLACES.iter().find(|(place, _)| found.root.join(place) == data);
    let config = place.map_or_else(|| data.to_path_buf(), |(_, config)| found.root.join(config));
    let file = format!("games/{name}.yml");
    let usual = data.join(&file);
    let path = Some(config.join(&file)).filter(|path| path.is_file()).unwrap_or(usual);
    let bytes = read_file(&path).map_err(|problem| (path.clone(), problem))?;
    let documents = YamlLoader::load_from_str(&String::from_utf8_lossy(&bytes))
        .map_err(|problem| (path, problem.to_string()))?;
    Ok(documents.into_iter().next().unwrap_or(Yaml::BadValue))
}

fn files(found: &Found, game: &Row, settings: &Yaml) -> Vec<PathBuf> {
    let one = |value: &Yaml| {
        let written = value.as_str().filter(|path| !path.trim().is_empty())?;
        if written.starts_with('/') || Path::new(written).is_absolute() {
            return Some(here(&found.root, written));
        }
        Some(here(&found.root, text(game, "directory")?).join(written))
    };
    let named = FILES.iter().map(|name| &settings[*name]).find_map(|value| {
        let files: Vec<PathBuf> = match value {
            Yaml::Array(values) => values.iter().filter_map(one).collect(),
            value => one(value).into_iter().collect(),
        };
        (!files.is_empty()).then_some(files)
    });
    let mut files = named.unwrap_or_default();
    // The first disk is the main file, and the list has all of them.
    if let Yaml::Array(disks) = &settings["disks"] {
        for disk in disks.iter().filter_map(one) {
            if !files.contains(&disk) {
                files.push(disk);
            }
        }
    }
    files
}

/// The folder of a game that is more than the file which starts it. Otherwise the file.
fn whole_game(
    own_folder: Option<&str>,
    runner: &str,
    file: PathBuf,
    notes: &mut Vec<Note>,
) -> PathBuf {
    let name = |path: &Path| path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let above = |levels: usize| file.ancestors().nth(levels).map(Path::to_path_buf);
    let whole = match name(&file).as_str() {
        "eboot.bin" if above(1).is_some_and(|folder| name(&folder) == "usrdir") => {
            // `Orbit/PS3_GAME/USRDIR` on a disc, `NPEB00000/USRDIR` for an installed game.
            let is_disc = above(2).is_some_and(|folder| name(&folder) == "ps3_game");
            above(if is_disc { 3 } else { 2 })
        }
        "eboot.bin" | "default.xex" | "default.xbe" => above(1),
        _ if runner == "dosbox" && file.extension().is_some_and(is_program) => {
            let folder = own_folder.and_then(|folder| {
                let name = Path::new(folder).file_name()?;
                file.ancestors().skip(1).find(|above| above.file_name() == Some(name))
            });
            if folder.is_none() {
                let text = "Only this file of the DOS game came in. If it needs the files beside \
                            it, import the folder of the game by itself.";
                notes.push(note("missing-part", &file, text));
            }
            folder.map(Path::to_path_buf)
        }
        _ => None,
    };
    whole.unwrap_or(file)
}

fn is_program(file_type: &std::ffi::OsStr) -> bool {
    let types = ["exe", "com", "bat", "conf"];
    types.iter().any(|program| file_type.eq_ignore_ascii_case(program))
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
    let slug = text(game, "slug").filter(|slug| !slug.contains(['/', '\\']));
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
        Some(SourceMedia { kind, path, guessed: false })
    });
    found.collect()
}
