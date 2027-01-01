//! OpenEmu: a Core Data database with one row per game file, the games in `roms`, and covers in
//! `Artwork` without a file type (other-desktop.md).

use super::database::{Database, Row, below, console, here, label, number, text, time};
use super::{ReadError, files_in, folders_in, key, note, picture_type, same_files};
use crate::detect::Found;
use crate::model::{
    Field, MediaType, Note, SourceCollection, SourceEntry, SourceLibrary, SourceMedia, SourceSystem,
};
use crate::paths::file_stem;
use crate::systems;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

/// The database below the root: the home folder, OpenEmu's own or the library's.
const PLACES: [&str; 3] = [
    "Library/Application Support/OpenEmu/Game Library/Library.storedata",
    "Game Library/Library.storedata",
    "Library.storedata",
];

/// 2001-01-01, where the clock of Core Data starts.
const EPOCH: f64 = 978_307_200.0;

/// Games in the library, and the name that an answer has in [`Found::moved`].
const ROMS: &str = "roms";

pub fn database(found: &Found) -> Option<PathBuf> {
    PLACES.iter().map(|place| found.root.join(place)).find(|path| path.is_file())
}

/// What is known without the rows of the database.
pub fn read(found: &Found) -> Result<SourceLibrary, ReadError> {
    let mut library = SourceLibrary {
        product: found.product.clone(),
        version: found.version.clone(),
        ..SourceLibrary::default()
    };
    if let Some(database) = database(found) {
        roms(found, &database)?;
        // OpenEmu keeps its BIOS files beside the library.
        let bios = database.ancestors().nth(2).map(|folder| folder.join("BIOS"));
        library.system_paths.extend(bios.filter(|folder| folder.is_dir()));
        library.lists.push(database);
    }
    Ok(library)
}

/// OpenEmu makes this folder itself. Without it, the games were moved or left out of a copy.
fn roms(found: &Found, database: &Path) -> Result<PathBuf, ReadError> {
    let usual = database.with_file_name(ROMS);
    let folder = found.moved.get(ROMS).unwrap_or(&usual);
    if folder.is_dir() {
        return Ok(folder.clone());
    }
    Err(ReadError::FolderMissing {
        holds: "games",
        configured: ROMS.into(),
        suggestion: None,
        link_to: None,
        games: None,
    })
}

pub fn read_tables(found: &Found, databases: &[Database]) -> Result<SourceLibrary, ReadError> {
    let mut library = read(found)?;
    for database in databases {
        let roms = roms(found, &database.path)?;
        read_library(found, database, &roms, &mut library)?;
    }
    Ok(library)
}

fn read_library(
    found: &Found,
    database: &Database,
    roms: &Path,
    library: &mut SourceLibrary,
) -> Result<(), ReadError> {
    let games = by_key(database.table("ZGAME")?);
    let images = by_key(database.table("ZIMAGE")?);
    let consoles = by_key(database.table("ZSYSTEM")?);
    let mut screenshots = screenshots(found, database, &mut library.notes);
    let mut systems = Systems::new(found, roms);
    let mut keys: HashMap<&str, Vec<String>> = HashMap::new();
    for rom in database.table("ZROM")? {
        let Some(path) = text(rom, "ZLOCATION").and_then(|location| place(found, roms, location))
        else {
            let name = text(rom, "ZFILENAME").unwrap_or("A game");
            let text = format!("{name}: OpenEmu's library doesn't say where this file is.");
            library.notes.push(note("entry-without-file", &database.path, text));
            continue;
        };
        let game = text(rom, "ZGAME").and_then(|game| games.get(game).copied());
        let system = game
            .and_then(|game| consoles.get(text(game, "ZSYSTEM")?).copied())
            .and_then(|system| console("openemu", text(system, "ZSYSTEMIDENTIFIER")?))
            .map(|system| system.id.to_string());
        let folder = systems.folder_of(&path, system.as_ref());
        let Some(key) = key(folder, &path) else { continue };
        let mut entry = SourceEntry {
            key,
            folder: folder.folder.clone(),
            path,
            system,
            ..SourceEntry::default()
        };
        describe(&mut entry, rom, game);
        let image = game.and_then(|game| images.get(text(game, "ZBOXIMAGE")?).copied());
        entry.media.extend(image.and_then(|image| cover(database, image, &mut library.notes)));
        let own = text(rom, "Z_PK").and_then(|rom| screenshots.remove(rom));
        entry.media.extend(own.into_iter().flatten());
        if let Some(game) = game.and_then(|game| text(game, "Z_PK")) {
            keys.entry(game).or_default().push(entry.key.clone());
        }
        if entry.path.exists() {
            library.entries.push(entry);
        } else {
            let text = "OpenEmu's library names a game that isn't there.";
            library.notes.push(note("entry-without-file", &entry.path, text));
            library.unfiled.push(entry);
        }
    }
    library.entries.sort_by(|a, b| a.key.cmp(&b.key));
    library.notes.extend(same_files(&library.entries));
    let left: Vec<SourceMedia> = screenshots.into_values().flatten().collect();
    if let Some(first) = left.first() {
        let text = format!(
            "Screenshots of OpenEmu that belong to no game in its library: {}. They were left out.",
            left.len()
        );
        library.notes.push(note("screenshots-left-out", &first.path, text));
    }
    let states = database.tables.get("ZSAVESTATE").map_or(0, Vec::len);
    if states > 0 {
        let text = format!(
            "OpenEmu has save states: {states}. Only the program that made one can use it, so \
             they were left out."
        );
        library.notes.push(note("save-states", &database.path, text));
    }
    systems.finish(library);
    library.collections = collections(database, &keys);
    Ok(())
}

fn by_key(rows: &[Row]) -> HashMap<&str, &Row> {
    rows.iter().filter_map(|row| Some((text(row, "Z_PK")?, row))).collect()
}

/// `location` is an address: `./Nintendo%20(NES)/Orbit.nes` in the folder of games, or
/// `file:///Volumes/Games/Orbit.nes`.
fn place(found: &Found, roms: &Path, location: &str) -> Option<PathBuf> {
    let address = location.strip_prefix("file://");
    let decoded = decode(address.unwrap_or(location))?;
    if address.is_none() && !decoded.starts_with('/') {
        return Some(on_disk(below(roms, &decoded)?));
    }
    let path = decoded.strip_prefix("localhost").unwrap_or(&decoded);
    // Anything else before the path is the name of a server.
    path.starts_with('/').then(|| here(&found.root, path))?.map(on_disk)
}

/// Takes the `%` codes out, once: `100%25.nes` is the file `100%.nes`. A `%` that starts no code
/// stays.
fn decode(address: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(address.len());
    let mut rest = address.as_bytes();
    while let [first, after @ ..] = rest {
        // Not `is_ascii`: `+5` is a number too.
        let is_code = |code: &&[u8]| code.iter().all(u8::is_ascii_hexdigit);
        let code = after.get(..2).filter(|code| *first == b'%' && is_code(code));
        let code =
            code.and_then(|code| u8::from_str_radix(std::str::from_utf8(code).ok()?, 16).ok());
        bytes.push(code.unwrap_or(*first));
        rest = if code.is_some() { &after[2..] } else { after };
    }
    String::from_utf8(bytes).ok()
}

/// The path as the drive writes it. macOS takes both ways to write `é` for the same name, and
/// addresses often have the other one.
fn on_disk(path: PathBuf) -> PathBuf {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else { return path };
    if name.is_ascii() {
        return path;
    }
    let same = |other: &String| other.nfc().eq(name.nfc());
    let folder = path.parent().unwrap_or(&path);
    let names = files_in(folder);
    if names.iter().any(|(other, _)| other == name) {
        return path;
    }
    names.into_iter().find(|(other, _)| same(other)).map_or(path, |(_, found)| found)
}

fn describe(entry: &mut SourceEntry, rom: &Row, game: Option<&Row>) {
    let file = entry.path.file_name().unwrap_or_default().to_string_lossy();
    let of_game = |column| game.and_then(|game| text(game, column));
    // A new game is named after its file. `name` is something else once a person changed it, and
    // that counts more than the title that OpenEmu looked up.
    let is_file_name = |name: &&str| {
        [Some(&*file), text(rom, "ZFILENAME")].into_iter().flatten().any(|f| file_stem(f) == *name)
    };
    let (name, looked_up) = (of_game("ZNAME"), of_game("ZGAMETITLE"));
    let own = name.filter(|name| !is_file_name(name));
    let mut set = |field, value: Option<String>| entry.fields.extend(value.map(|v| (field, v)));
    set(Field::Title, own.or(looked_up).or(name).map(str::to_string));
    set(Field::Description, of_game("ZGAMEDESCRIPTION").map(str::to_string));
    let stars = game.and_then(|game| number(game, "ZRATING")).filter(|stars| *stars <= 5.0);
    set(Field::Rating, stars.map(|stars| (stars / 5.0).to_string()));
    set(Field::Favorite, number(rom, "ZFAVORITE").map(|_| "true".into()));
    set(Field::PlayCount, number(rom, "ZPLAYCOUNT").map(|count| count.to_string()));
    let seconds = number(rom, "ZPLAYTIME").map(f64::round).filter(|seconds| *seconds > 0.0);
    set(Field::PlayTime, seconds.map(|seconds| seconds.to_string()));
    set(Field::LastPlayed, number(rom, "ZLASTPLAYED").and_then(|at| time(EPOCH + at)));
    entry.raw.extend(stars.map(|stars| (Field::Rating, stars.to_string())));
    let mut add = |name: &str, value: Option<&str>| {
        entry.extra.extend(value.map(|value| (name.to_string(), value.to_string())));
    };
    add("gameTitle", looked_up.filter(|_| own.is_some()));
    add("md5", text(rom, "ZMD5"));
    add("crc32", text(rom, "ZCRC32"));
    add("serial", text(rom, "ZSERIAL"));
    add(
        "importDate",
        of_game("ZIMPORTDATE").and_then(|at| time(EPOCH + at.parse::<f64>().ok()?)).as_deref(),
    );
}

/// The one picture of a game, the front of its box. Its name is a random id.
fn cover(database: &Database, image: &Row, notes: &mut Vec<Note>) -> Option<SourceMedia> {
    let path = below(&database.path.with_file_name("Artwork"), text(image, "ZRELATIVEPATH")?)?;
    if !path.is_file() {
        return None;
    }
    if picture_type(&path).is_none() {
        notes.push(note("unknown-picture", &path, "The app doesn't know this type of picture."));
        return None;
    }
    Some(SourceMedia {
        kind: MediaType::Cover,
        path,
        guessed: false,
        smaller: false,
        provided: None,
        region: None,
    })
}

/// The screenshots by the row of their game file. OpenEmu keeps them beside its library, with an
/// address like that of a game.
fn screenshots<'a>(
    found: &Found,
    database: &'a Database,
    notes: &mut Vec<Note>,
) -> BTreeMap<&'a str, Vec<SourceMedia>> {
    let folder = database.path.ancestors().nth(2).unwrap_or(&found.root).join("Screenshots");
    let mut known: BTreeMap<&str, Vec<SourceMedia>> = BTreeMap::new();
    let mut missing = 0;
    for row in database.tables.get("ZSCREENSHOT").into_iter().flatten() {
        let path = text(row, "ZLOCATION").and_then(|location| place(found, &folder, location));
        match path.filter(|path| picture_type(path).is_some()) {
            Some(path) => {
                let rom = text(row, "ZROM").unwrap_or_default();
                let kind = MediaType::Screenshot;
                known.entry(rom).or_default().push(SourceMedia {
                    kind,
                    path,
                    guessed: false,
                    smaller: false,
                    provided: None,
                    region: None,
                });
            }
            None => missing += 1,
        }
    }
    if missing > 0 {
        let text = format!("Screenshots that OpenEmu lists, but that aren't there: {missing}.");
        notes.push(note("media-missing", &folder, text));
    }
    known
}

/// The folders of games with the consoles that OpenEmu gives the games in them.
struct Systems<'a> {
    found: &'a Found,
    roms: &'a Path,
    known: BTreeMap<PathBuf, (SourceSystem, Vec<Option<String>>)>,
}

impl<'a> Systems<'a> {
    fn new(found: &'a Found, roms: &'a Path) -> Systems<'a> {
        Systems { found, roms, known: BTreeMap::new() }
    }

    /// OpenEmu sorts `roms` by console. Games elsewhere lie wherever the person had them.
    fn folder_of(&mut self, path: &Path, system: Option<&String>) -> &SourceSystem {
        let folder = path.parent().unwrap_or(path);
        let (path, name) = match folder.strip_prefix(self.roms) {
            Ok(inside) => match inside.components().next() {
                Some(first) => (self.roms.join(first), first.as_os_str().to_string_lossy().into()),
                None => (self.roms.to_path_buf(), ROMS.to_string()),
            },
            Err(_) => {
                let name = label(&self.found.root, folder);
                // `~/Game Boy` isn't the `Game Boy` of the library.
                let is_taken = name == ROMS || self.roms.join(&name).is_dir();
                let whole = || folder.to_string_lossy().replace('\\', "/");
                (folder.to_path_buf(), if is_taken { whole() } else { name })
            }
        };
        let new = SourceSystem { folder: name, path: path.clone(), system: None };
        let (folder, consoles) = self.known.entry(path).or_insert((new, Vec::new()));
        consoles.push(system.cloned());
        folder
    }

    /// A folder has a console when all its games have it. In `roms`, files that OpenEmu no
    /// longer lists come in as well.
    fn finish(self, library: &mut SourceLibrary) {
        let mut folders = folders_in(self.roms);
        if !files_in(self.roms).is_empty() {
            folders.push((ROMS.into(), self.roms.to_path_buf()));
        }
        let mut known = self.known;
        for (folder, path) in folders {
            let system = systems::find(&folder).map(|system| system.id.to_string());
            let new = SourceSystem { folder, path: path.clone(), system: None };
            known.entry(path).or_insert((new, vec![system]));
        }
        for (path, (mut folder, consoles)) in known {
            if !path.is_dir() {
                continue;
            }
            let first = consoles.first().cloned().flatten();
            folder.system = first.filter(|_| consoles.iter().all(|system| *system == consoles[0]));
            if !path.starts_with(self.roms) {
                library.listed_only.push(path);
            }
            library.systems.push(folder);
        }
    }
}

/// Core Data numbers its entities, and the table that joins games and collections is named after
/// the numbers: `Z_1GAMES` with the columns `Z_1COLLECTIONS` and `Z_4GAMES`.
fn collections(database: &Database, keys: &HashMap<&str, Vec<String>>) -> Vec<SourceCollection> {
    let named = |row: &Row, end: &str| {
        let is_link = |column: &&String| {
            let name = column.strip_prefix("Z_").map(|name| name.trim_matches(char::is_numeric));
            name == Some(end)
        };
        row.keys().find(is_link).and_then(|column| row.get(column)).cloned()
    };
    let rows = database.tables.iter().filter(|(name, _)| name.starts_with("Z_"));
    let links: Vec<(String, String)> = rows
        .flat_map(|(_, rows)| rows)
        .filter_map(|row| Some((named(row, "COLLECTIONS")?, named(row, "GAMES")?)))
        .collect();
    let collections = database.tables.get("ZABSTRACTCOLLECTION").into_iter().flatten();
    let found = collections.filter_map(|row| {
        let id = text(row, "Z_PK")?;
        let games = links.iter().filter(|(collection, _)| collection == id);
        let entries = games.filter_map(|(_, game)| keys.get(game.as_str())).flatten().cloned();
        let name = text(row, "ZNAME")?.to_string();
        Some(SourceCollection { name, entries: entries.collect(), missing: Vec::new() })
    });
    found.filter(|collection| !collection.entries.is_empty()).collect()
}
