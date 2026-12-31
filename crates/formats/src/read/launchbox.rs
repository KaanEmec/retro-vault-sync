//! LaunchBox: the XML in `Data/`, the media trees beside it, and games anywhere on the
//! computer. Paths are Windows paths relative to the LaunchBox folder, or on other drives.
//! `files/retro-gaming/cards/launchbox.md` in the research notes describes the files.

mod media;
mod places;

use super::{ReadError, files_in, note, read_file};
use crate::detect::Found;
use crate::gamelist::xml;
use crate::launchbox::{self as rules, GAME_FIELDS};
use crate::model::{
    Field, Fields, Note, SourceCollection, SourceEntry, SourceLibrary, SourceMedia, SourceSystem,
};
use crate::paths::slashed;
use media::Shelf;
use places::{Place, Places};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// One record of a LaunchBox file: its element name and its children as text, in order.
struct Record {
    name: String,
    values: Vec<(String, String)>,
}

impl Record {
    fn get(&self, name: &str) -> &str {
        self.values.iter().find(|(n, _)| n == name).map_or("", |(_, v)| v.trim())
    }

    fn is(&self, name: &str) -> bool {
        self.get(name).eq_ignore_ascii_case("true")
    }
}

/// A row of `Data/Platforms.xml`.
#[derive(Default)]
struct PlatformRow {
    scrape_as: String,
    values: HashMap<String, String>,
    /// Image type and its folder, from `PlatformFolder` rows.
    image_folders: Vec<(String, String)>,
}

/// One game and the rows that belong to it.
struct Game {
    record: Record,
    platform: String,
    /// The platform file it was in.
    list: PathBuf,
    apps: Vec<Record>,
    alt_names: Vec<String>,
    custom: Vec<(String, String)>,
}

/// An emulator of `Data/Emulators.xml`.
struct Emulator {
    title: String,
    is_retroarch: bool,
}

pub fn read(found: &Found) -> Result<SourceLibrary, ReadError> {
    let root = &found.root;
    let data = root.join("Data");
    if !data.join("Platforms").is_dir() {
        let problem = "the folder Data/Platforms isn't there".to_string();
        return Err(ReadError::Unreadable { path: data, problem });
    }
    let mut library = SourceLibrary {
        product: found.product.clone(),
        version: found.version.clone(),
        ..SourceLibrary::default()
    };
    let notes = &mut library.notes;
    let platforms = platform_rows(&data.join("Platforms.xml"), notes);
    let (emulators, defaults, cores) = emulators(&data.join("Emulators.xml"), notes);
    let games = games(&data.join("Platforms"), notes);
    let places = Places::new(found);
    let started = games.iter().flat_map(|game| {
        let apps = game.apps.iter().map(|app| app.get("ApplicationPath"));
        std::iter::once(game.record.get("ApplicationPath")).chain(apps)
    });
    places.check(started, "games")?;
    let media_folders = platforms.values().flat_map(|row| {
        let folders = ["VideosFolder", "ManualsFolder"].map(|name| row.values.get(name));
        let images = row.image_folders.iter().map(|(_, folder)| folder);
        folders.into_iter().flatten().chain(images)
    });
    places.check(media_folders.map(String::as_str), "artwork")?;

    // Each platform's games with the place of their file.
    let mut by_platform: BTreeMap<&str, Vec<(&Game, Place)>> = BTreeMap::new();
    for game in &games {
        let place = places.locate(game.record.get("ApplicationPath"));
        by_platform.entry(&game.platform).or_default().push((game, place));
    }
    let mut keys: HashMap<String, String> = HashMap::new();
    let empty = PlatformRow::default();
    for (platform, games) in &by_platform {
        let row = platforms.get(&platform.to_lowercase()).unwrap_or(&empty);
        let scrape_as = Some(row.scrape_as.as_str()).filter(|s| !s.is_empty());
        let system = rules::system(platform, scrape_as).map(|system| system.id.to_string());
        let apps = games.iter().flat_map(|(game, _)| game.apps.iter().filter(|app| launched(app)));
        let apps: Vec<Place> = apps.map(|app| places.locate(app.get("ApplicationPath"))).collect();
        let places_of_games = games.iter().map(|(_, place)| place).chain(&apps);
        let files: Vec<&Path> =
            places_of_games.filter_map(Place::file).filter(|path| path.is_file()).collect();
        let folders = places::folders(&files, root);
        let systems: Vec<SourceSystem> = folders
            .iter()
            .enumerate()
            .map(|(at, path)| SourceSystem {
                folder: if at == 0 {
                    platform.to_string()
                } else {
                    format!("{platform} {}", at + 1)
                },
                path: path.clone(),
                system: system.clone(),
            })
            .collect();
        let shelf = Shelf::new(&places, platform, row);
        let default = defaults.get(&platform.to_lowercase());
        for (game, place) in games {
            let emulator = game.record.get("Emulator").to_lowercase();
            let chosen = (!emulator.is_empty() && default != Some(&emulator))
                .then(|| emulators.get(&emulator))
                .flatten();
            let core = cores.get(&(emulator.clone(), platform.to_lowercase()));
            let context = Context { places: &places, systems: &systems, shelf: &shelf };
            let added = context.add(game, place, chosen.zip(Some(core)), &mut library);
            if let Some(key) = added {
                keys.insert(game.record.get("ID").to_lowercase(), key);
            }
        }
        library.systems.extend(systems);
    }
    let shared = shared_folders(&mut library);
    library.notes.extend(shared);
    playlists(&data.join("Playlists"), &keys, &mut library);
    Ok(library)
}

/// The rows of `Platforms.xml` by lower-case platform name.
fn platform_rows(path: &Path, notes: &mut Vec<Note>) -> HashMap<String, PlatformRow> {
    let mut rows: HashMap<String, PlatformRow> = HashMap::new();
    for record in records(path, notes) {
        match record.name.as_str() {
            "Platform" => {
                let row = rows.entry(platform_name(record.get("Name")).to_lowercase()).or_default();
                row.scrape_as = platform_name(record.get("ScrapeAs"));
                row.values.extend(record.values.into_iter().filter(|(_, v)| !v.trim().is_empty()));
            }
            "PlatformFolder" => {
                let row = rows.entry(platform_name(record.get("Platform")).to_lowercase());
                let (kind, folder) = (record.get("MediaType"), record.get("FolderPath"));
                if !kind.is_empty() && !folder.is_empty() {
                    row.or_default().image_folders.push((kind.to_string(), folder.to_string()));
                }
            }
            _ => {}
        }
    }
    rows
}

type Emulators = (
    HashMap<String, Emulator>,
    // The default emulator of each platform.
    HashMap<String, String>,
    // The RetroArch core of an emulator for a platform.
    HashMap<(String, String), String>,
);

fn emulators(path: &Path, notes: &mut Vec<Note>) -> Emulators {
    let (mut emulators, mut defaults, mut cores) = Emulators::default();
    for record in records(path, notes) {
        let id = record.get("ID").to_lowercase();
        match record.name.as_str() {
            "Emulator" => {
                let title = record.get("Title").to_string();
                let is_retroarch = [&title, record.get("ApplicationPath")]
                    .iter()
                    .any(|text| text.to_lowercase().contains("retroarch"));
                emulators.insert(id, Emulator { title, is_retroarch });
            }
            "EmulatorPlatform" => {
                let emulator = record.get("Emulator").to_lowercase();
                let platform = platform_name(record.get("Platform")).to_lowercase();
                if record.is("Default") {
                    defaults.insert(platform.clone(), emulator.clone());
                }
                if let Some(core) = core(record.get("CommandLine")) {
                    cores.insert((emulator, platform), core);
                }
            }
            _ => {}
        }
    }
    (emulators, defaults, cores)
}

/// `-L "cores\genesis_plus_gx_libretro.dll"` names the core `genesis_plus_gx`.
fn core(command: &str) -> Option<String> {
    let after = command.split_once("-L")?.1.trim_start().trim_start_matches('"');
    let file = after.split('"').next()?.rsplit(['\\', '/']).next()?;
    let core = file.split('.').next()?.trim_end_matches("_libretro");
    (!core.is_empty()).then(|| core.to_string())
}

/// The games of every platform file, with their own rows joined to them.
fn games(folder: &Path, notes: &mut Vec<Note>) -> Vec<Game> {
    let mut games = Vec::new();
    for (name, path) in files_in(folder) {
        if !name.to_lowercase().ends_with(".xml") {
            continue;
        }
        let records = records(&path, notes);
        let is_game = |r: &&Record| r.name == "Game";
        // The offline games database has the same root, with `Name` for the title.
        if records
            .iter()
            .filter(is_game)
            .any(|r| r.get("Title").is_empty() && !r.get("Name").is_empty())
        {
            let text = "This is LaunchBox's games database, not a list of the person's games.";
            notes.push(note("not-a-library", &path, text));
            continue;
        }
        let stem = name[..name.len() - 4].to_string();
        let mut by_id: HashMap<String, usize> = HashMap::new();
        let mut rows = Vec::new();
        for record in records {
            if record.name == "Game" {
                let platform = platform_name(record.get("Platform"));
                let platform = if platform.is_empty() { stem.clone() } else { platform };
                by_id.insert(record.get("ID").to_lowercase(), games.len());
                games.push(Game {
                    record,
                    platform,
                    list: path.clone(),
                    apps: Vec::new(),
                    alt_names: Vec::new(),
                    custom: Vec::new(),
                });
            } else {
                rows.push(record);
            }
        }
        for record in rows {
            let Some(&at) = by_id.get(&record.get("GameID").to_lowercase()) else { continue };
            let game = &mut games[at];
            match record.name.as_str() {
                "AdditionalApplication" => game.apps.push(record),
                "AlternateName" => game.alt_names.push(record.get("Name").to_string()),
                "CustomField" => {
                    game.custom.push((record.get("Name").to_string(), record.get("Value").into()))
                }
                _ => {}
            }
        }
    }
    games
}

/// The records of a LaunchBox file. A broken file becomes a note.
fn records(path: &Path, notes: &mut Vec<Note>) -> Vec<Record> {
    if !path.is_file() {
        return Vec::new();
    }
    let parsed = read_file(path).and_then(|bytes| {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let top = xml::elements(&text).map_err(|e| e.to_string())?;
        Ok(top
            .into_iter()
            .filter(|element| element.name == "LaunchBox")
            .flat_map(|element| element.children)
            .map(|record| Record {
                values: record
                    .children
                    .iter()
                    .map(|child| (child.name.clone(), xml::decode(&text[child.inner.clone()])))
                    .collect(),
                name: record.name,
            })
            .collect())
    });
    parsed.unwrap_or_else(|problem| {
        notes.push(note("broken-list", path, problem));
        Vec::new()
    })
}

/// Some files escape `&` twice in platform names.
fn platform_name(name: &str) -> String {
    name.trim().replace("&amp;", "&")
}

struct Context<'a> {
    places: &'a Places<'a>,
    systems: &'a [SourceSystem],
    shelf: &'a Shelf,
}

impl Context<'_> {
    /// Adds the entries of one game. Returns the key of its first one.
    fn add(
        &self,
        game: &Game,
        place: &Place,
        emulator: Option<(&Emulator, Option<&String>)>,
        library: &mut SourceLibrary,
    ) -> Option<String> {
        let record = &game.record;
        let written = record.get("ApplicationPath");
        let path = match place {
            Place::Here(path) => path.as_path(),
            Place::Away(volume) => {
                let text = format!("{written} is on {volume}, which was left out.");
                library.notes.push(note("left-out", &game.list, text));
                return None;
            }
            Place::NotAFile => {
                let text = format!("LaunchBox starts this game with {written}, which is no file.");
                library.notes.push(note("not-a-file", &game.list, text));
                return None;
            }
        };
        let (mut fields, raw, mut extra) = details(record);
        if !game.alt_names.is_empty() {
            fields.insert(Field::AltTitles, game.alt_names.join("; "));
        }
        extra.extend(
            game.custom.iter().map(|(name, value)| (format!("CustomField {name}"), value.clone())),
        );
        if let Some((emulator, core)) = emulator {
            match (emulator.is_retroarch, core) {
                (true, Some(core)) => {
                    fields.insert(Field::Emulator, "libretro".into());
                    fields.insert(Field::Core, core.clone());
                }
                (true, None) => {
                    fields.insert(Field::Emulator, "libretro".into());
                }
                (false, _) => {
                    fields.insert(Field::Emulator, emulator.title.clone());
                }
            }
        }
        let mut pictures = self.media(game, path);
        let mut entries = Vec::new();
        let main =
            SourceEntry { path: path.to_path_buf(), fields, raw, extra, ..SourceEntry::default() };
        entries.push(main);
        for app in &game.apps {
            match app.get("Section").to_lowercase().as_str() {
                "document" => {
                    if let Some(file) = self.places.locate(app.get("ApplicationPath")).file() {
                        pictures.push(media::listed(file, crate::model::MediaType::Manual));
                    }
                    continue;
                }
                "link" => continue,
                _ => {}
            }
            if !launched(app) {
                continue;
            }
            let is_disc = is_disc(app);
            let Some(file) =
                self.places.locate(app.get("ApplicationPath")).file().map(Path::to_path_buf)
            else {
                continue;
            };
            if same_file(&file, path) {
                continue;
            }
            let mut fields = Fields::new();
            if !is_disc {
                // Another version of the game, such as another region.
                fields.extend(
                    entries[0].fields.get(&Field::Title).map(|t| (Field::Title, t.clone())),
                );
                let regions = regions(app.get("Region"));
                fields.extend((!regions.is_empty()).then_some((Field::Region, regions)));
            }
            entries.push(SourceEntry { path: file, fields, ..SourceEntry::default() });
        }
        entries[0].media = pictures;
        let mut first = None;
        for mut entry in entries {
            let Some((system, key)) = self.key(&entry.path) else {
                let text = "LaunchBox starts this game from a folder that holds more than games, \
                            such as the LaunchBox folder itself. It is left out.";
                library.notes.push(note("entry-outside", &entry.path, text));
                continue;
            };
            entry.key = key;
            entry.folder = system.folder.clone();
            first.get_or_insert(entry.key.clone());
            if entry.path.exists() {
                library.entries.push(entry);
            } else {
                let text = "LaunchBox names a game that isn't there.";
                library.notes.push(note("entry-without-file", &entry.path, text));
                library.unfiled.push(entry);
            }
        }
        first
    }

    /// The deepest system folder that holds a file, and the key of the file in it.
    fn key(&self, path: &Path) -> Option<(&SourceSystem, String)> {
        let holding = self.systems.iter().filter(|system| path.starts_with(&system.path));
        let system = holding.max_by_key(|system| system.path.components().count())?;
        let inside = slashed(path.strip_prefix(&system.path).ok()?)?;
        Some((system, format!("{}/{inside}", system.folder)))
    }

    fn media(&self, game: &Game, path: &Path) -> Vec<SourceMedia> {
        use crate::model::MediaType::{Manual, Video};
        let record = &game.record;
        // A path in the game wins when its file is there.
        let own = [("ManualPath", Manual), ("VideoPath", Video), ("ThemeVideoPath", Video)];
        let own = own.into_iter().filter_map(|(name, kind)| {
            let place = self.places.locate(record.get(name));
            place.file().filter(|file| file.is_file()).map(|file| media::listed(file, kind))
        });
        let rom = path.file_name().map(|name| name.to_string_lossy().into_owned());
        let found = self.shelf.find(record.get("ID"), record.get("Title"), rom.as_deref());
        let mut all: Vec<SourceMedia> = own.collect();
        for picture in found {
            if !all.iter().any(|known| known.path == picture.path) {
                all.push(picture);
            }
        }
        all
    }
}

/// The details of a game in the vault's form, the source's text of converted ones, and every
/// other element as it is.
fn details(record: &Record) -> (Fields, Fields, Vec<(String, String)>) {
    let (mut fields, mut raw, mut extra) = (Fields::new(), Fields::new(), Vec::new());
    let skipped = ["ApplicationPath", "Platform", "Emulator"];
    for (name, value) in &record.values {
        let text = value.trim();
        let field = GAME_FIELDS.iter().find(|(element, ..)| element == name).map(|(_, f, _)| *f);
        let Some(field) = field else {
            if !text.is_empty() && !skipped.contains(&name.as_str()) {
                extra.push((name.clone(), value.clone()));
            }
            continue;
        };
        if text.is_empty() || field == Field::Emulator {
            continue;
        }
        let converted = match field {
            Field::Genre => Some(list(text, ';')),
            Field::Region => Some(regions(text)).filter(|regions| !regions.is_empty()),
            Field::Players => players(text),
            Field::ReleaseDate => text.get(..10).filter(|date| is_date(date)).map(str::to_string),
            Field::LastPlayed => {
                text.get(..19).filter(|time| is_date(&time[..10])).map(str::to_string)
            }
            Field::Rating if name == "StarRating" && fields.contains_key(&Field::Rating) => {
                continue;
            }
            Field::Rating => rating(text),
            Field::PlayCount | Field::PlayTime => Some(text.to_string()).filter(|n| n != "0"),
            Field::Favorite | Field::Hidden | Field::Broken | Field::Completed => {
                Some(text.to_lowercase())
            }
            _ => Some(value.clone()),
        };
        let Some(converted) = converted else { continue };
        if converted != *value {
            raw.insert(field, value.clone());
        }
        fields.insert(field, converted);
    }
    (fields, raw, extra)
}

fn list(text: &str, separator: char) -> String {
    let items = text.split(separator).map(str::trim).filter(|item| !item.is_empty());
    items.collect::<Vec<_>>().join("; ")
}

/// `North America, Japan` as `USA; Japan`.
fn regions(text: &str) -> String {
    let names = text.split(',').map(str::trim).filter(|name| !name.is_empty());
    let regions = names.map(|name| rules::region(name).map_or(name, |region| region));
    regions.collect::<Vec<_>>().join("; ")
}

fn players(text: &str) -> Option<String> {
    match text.parse::<u32>().ok()? {
        0 => None,
        1 => Some("1".into()),
        most => Some(format!("1-{most}")),
    }
}

/// A user's rating of 0 to 5. 0 means unrated.
fn rating(text: &str) -> Option<String> {
    let stars: f64 = text.parse().ok().filter(|stars: &f64| *stars > 0.0 && *stars <= 5.0)?;
    let rating = format!("{:.2}", stars / 5.0);
    Some(rating.trim_end_matches('0').trim_end_matches('.').to_string())
}

fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes
            .iter()
            .enumerate()
            .all(|(at, b)| if at == 4 || at == 7 { *b == b'-' } else { b.is_ascii_digit() })
}

/// Whether an additional application is a disc of its game or another version of it, rather
/// than a document, a link, a helper or a tool.
fn launched(app: &Record) -> bool {
    let section = app.get("Section").to_lowercase();
    let helper = app.is("AutoRunBefore") || app.is("AutoRunAfter");
    section != "document" && section != "link" && !helper && (is_disc(app) || app.is("UseEmulator"))
}

fn is_disc(app: &Record) -> bool {
    ["Disc", "SideA", "SideB"].iter().any(|name| !app.get(name).is_empty())
}

fn same_file(a: &Path, b: &Path) -> bool {
    a == b || a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
}

/// Two platforms whose games lie in the same folder can't be told apart by it.
fn shared_folders(library: &mut SourceLibrary) -> Vec<Note> {
    let mut seen: HashMap<PathBuf, usize> = HashMap::new();
    let mut shared = HashSet::new();
    for (at, system) in library.systems.iter().enumerate() {
        if let Some(&first) = seen.get(&system.path) {
            shared.extend([first, at]);
        } else {
            seen.insert(system.path.clone(), at);
        }
    }
    let mut notes = Vec::new();
    for &at in &shared {
        let system = &mut library.systems[at];
        system.system = None;
        let text = "Games of several LaunchBox platforms lie in this folder.";
        notes.push(note("shared-folder", &system.path, text));
    }
    notes.sort_by(|a, b| a.path.cmp(&b.path));
    notes.dedup_by(|a, b| a.path == b.path);
    notes
}

/// `Data/Playlists/*.xml` as collections, in LaunchBox's order.
fn playlists(folder: &Path, keys: &HashMap<String, String>, library: &mut SourceLibrary) {
    for (name, path) in files_in(folder) {
        if !name.to_lowercase().ends_with(".xml") {
            continue;
        }
        let records = records(&path, &mut library.notes);
        let Some(playlist) = records.iter().find(|r| r.name == "Playlist") else { continue };
        let mut members: Vec<&Record> =
            records.iter().filter(|r| r.name == "PlaylistGame").collect();
        if playlist.is("AutoPopulate") && members.is_empty() {
            let text =
                "LaunchBox fills this playlist by its own rules, which the vault can't keep.";
            library.notes.push(note("rules-playlist", &path, text));
            continue;
        }
        members.sort_by_key(|r| r.get("ManualOrder").parse::<i64>().unwrap_or(i64::MAX));
        let mut collection = SourceCollection {
            name: playlist.get("Name").to_string(),
            ..SourceCollection::default()
        };
        for member in members {
            match keys.get(&member.get("GameId").to_lowercase()) {
                Some(key) => collection.entries.push(key.clone()),
                None => collection.missing.push(member.get("GameTitle").to_string()),
            }
        }
        library.collections.push(collection);
    }
}

#[cfg(test)]
mod launchbox_read;
