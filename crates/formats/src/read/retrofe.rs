//! RetroFE, and the CoinOPS packs that are built on it. A game is a file in the folder of its
//! collection. Text files choose among them, and the lists in `meta` add the details.

use super::card::{Art, can_be_game, child, files_below, kind, stem};
use super::es_de::Places;
use super::hyperspin::{Place, Taken, add_entries, distinct, missing_file, note_other_pictures};
use super::{ReadError, files_in, folders_in, note, read_file, system_of};
use crate::descriptors::text::Text;
use crate::detect::Found;
use crate::hyperspin::{self, Entry};
use crate::model::{
    Field, MediaType, SourceCollection, SourceEntry, SourceLibrary, SourceMedia, SourceSystem,
};
use crate::retrofe::{Collection, Settings, lines};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

#[cfg(test)]
mod tests;

const PICTURES: [(&str, MediaType); 10] = [
    ("artwork_front", MediaType::Cover),
    ("artwork_back", MediaType::BackCover),
    ("medium_front", MediaType::PhysicalMedia),
    ("medium_back", MediaType::Other),
    ("logo", MediaType::Logo),
    ("marquee", MediaType::Marquee),
    ("screenshot", MediaType::Screenshot),
    ("screentitle", MediaType::TitleScreen),
    ("bezel", MediaType::Bezel),
    ("fanart", MediaType::Fanart),
];

const VIDEOS: [&str; 3] = ["mp4", "avi", "mkv"];

pub fn read(found: &Found) -> Result<SourceLibrary, ReadError> {
    let root = &found.root;
    let Some(folder) = child(root, "collections") else {
        let problem = "there is no collections folder".to_string();
        return Err(ReadError::Unreadable { path: root.clone(), problem });
    };
    let mut library = SourceLibrary {
        product: found.product.clone(),
        version: found.version.clone(),
        ..SourceLibrary::default()
    };
    let global = settings_files(root, "settings_saved.conf");
    let global = Settings::new(global.iter().map(String::as_str));
    let folders = folders_in(&folder);
    // RetroFE skips the names with a line in front.
    let folders: Vec<_> = folders.iter().filter(|(name, _)| !name.starts_with('_')).collect();
    let texts: Vec<_> = folders.iter().map(|(_, path)| settings_files(path, "info.conf")).collect();
    let mut collections: Vec<Source> = folders
        .iter()
        .zip(&texts)
        .map(|((name, path), texts)| {
            let settings = global.collection(name, texts.iter().map(String::as_str));
            Source::new(path, settings, found)
        })
        .collect();
    let has_games = |source: &Source| !source.folders.is_empty();
    // One answer usually says where all of them are. The settings of an unused collection can
    // name any folder.
    if !collections.iter().any(has_games)
        && let Some(place) = collections.iter().find_map(|source| source.missing.clone())
    {
        return Err(Places { found, home: root }.question("games", &place));
    }
    let details = Details::read(root, &mut library);
    // Several collections can show games of one folder. It belongs to the one that it lies in, or
    // else to the one that shows most. One such as "Shooters" is no console.
    collections.sort_by_key(|source| {
        let has_own = source.folders.iter().any(|folder| folder.starts_with(&source.path));
        let is_console = console(found, source.settings.name).is_some();
        std::cmp::Reverse((has_own, is_console, source.shown()))
    });
    let mut taken = Taken::default();
    let mut known = Known::default();
    for source in &collections {
        source.read(found, &details, &mut taken, &mut known, &mut library);
    }
    collections.sort_by(|a, b| a.path.cmp(&b.path));
    for source in &collections {
        source.playlists(&known, &mut library);
    }
    counts(&folder, &known, &mut library);
    library.systems.sort_by(|a, b| a.folder.cmp(&b.folder));
    if child(root, "layouts").is_some_and(|layouts| !folders_in(&layouts).is_empty()) {
        let text = "Layouts work only in RetroFE, so they weren't read.";
        library.notes.push(note("themes-left-out", &root.join("layouts"), text));
    }
    Ok(library)
}

fn console(found: &Found, collection: &str) -> Option<String> {
    // A pack has no rules of its own.
    let rules = Found { product: "retrofe".into(), targets: Vec::new(), ..found.clone() };
    system_of(&rules, collection)
}

fn text(path: &Path) -> Option<String> {
    Some(Text::decode(&read_file(path).ok()?).text)
}

/// `settings.conf`, `settings1.conf` to `settings15.conf` and one more, in RetroFE's order.
fn settings_files(folder: &Path, last: &str) -> Vec<String> {
    let numbered = (1..16).map(|number| format!("settings{number}.conf"));
    let names = std::iter::once("settings.conf".to_string()).chain(numbered).chain([last.into()]);
    let there: BTreeSet<String> = files_in(folder).into_iter().map(|(name, _)| name).collect();
    names.filter(|name| there.contains(name)).filter_map(|name| text(&folder.join(name))).collect()
}

/// The key of every game, by its collection and its name in lower case.
#[derive(Default)]
struct Known(HashMap<String, BTreeMap<String, String>>);

impl Known {
    /// The games that a line of a playlist means: `Tide`, `_Other Collection:Tide`, or `*` for
    /// all of a collection. `None` when there is none.
    fn games(&self, collection: &str, line: &str) -> Option<Vec<String>> {
        let other = line.strip_prefix('_').and_then(|line| line.split_once(':'));
        let (collection, name) = other.unwrap_or((collection, line.trim_start_matches('_')));
        let games = self.0.get(&collection.to_lowercase())?;
        if name == "*" {
            return Some(games.values().cloned().collect());
        }
        let own = games.get(&line.to_lowercase()).filter(|_| other.is_none());
        own.or_else(|| games.get(&name.to_lowercase())).map(|key| vec![key.clone()])
    }
}

/// The lists in `meta/hyperlist`. A game's details come from the last list that names it.
struct Details {
    lists: HashMap<String, HashMap<String, Entry>>,
    /// RetroFE reads its details only from here.
    database: Option<PathBuf>,
}

impl Details {
    fn read(root: &Path, library: &mut SourceLibrary) -> Details {
        let meta = child(root, "meta");
        let folder = |name| meta.as_ref().and_then(|meta| child(meta, name));
        let mut lists: HashMap<String, HashMap<String, Entry>> = HashMap::new();
        let files = folder("hyperlist").map(|folder| files_in(&folder)).unwrap_or_default();
        for (name, path) in files.into_iter().filter(|(_, path)| kind(path) == "xml") {
            library.lists.push(path.clone());
            let list = read_file(&path)
                .and_then(|bytes| hyperspin::read(&bytes).map_err(|problem| problem.to_string()));
            let list = match list {
                Ok(list) => list,
                Err(problem) => {
                    library.notes.push(note("broken-list", &path, problem));
                    continue;
                }
            };
            library.notes.extend(list.notes(&path));
            let collection = name.split('.').next().unwrap_or_default().to_lowercase();
            let games = lists.entry(collection).or_default();
            games.extend(list.entries.into_iter().map(|game| (game.name.to_lowercase(), game)));
        }
        for other in ["mamelist", "emuarc"].into_iter().filter_map(folder) {
            if !files_in(&other).is_empty() {
                let text = "Only the lists in hyperlist were read for titles and details.";
                library.notes.push(note("other-list", &other, text));
            }
        }
        Details { lists, database: child(root, "meta.db") }
    }
}

/// One collection.
struct Source<'a> {
    path: PathBuf,
    settings: Collection<'a>,
    /// Where its games are, and what the settings name that isn't here.
    folders: Vec<PathBuf>,
    missing: Option<String>,
    /// The first folder of pictures that the settings name and that wasn't read.
    other_pictures: Option<String>,
    /// By the name without type in lower case: the position of the folder, and the file.
    files: BTreeMap<String, (usize, PathBuf)>,
    /// The names in `include.txt` as they are written. Empty when RetroFE shows every file.
    included: Vec<String>,
    excluded: BTreeSet<String>,
    media: Vec<(MediaType, Art)>,
    stories: Art,
}

impl<'a> Source<'a> {
    fn new(path: &Path, settings: Collection<'a>, found: &Found) -> Source<'a> {
        let places = Places { found, home: &found.root };
        let at = |written: &str| Place { written: written.trim().into(), base: found.root.clone() };
        let place = |written: &str| at(written).find(&places);
        let other_pictures = Cell::new(None);
        let (mut folders, mut missing) = (Vec::new(), None);
        match settings.games() {
            None => folders.extend(child(path, "roms")),
            Some(written) => {
                for written in written.split(';').filter(|written| !written.trim().is_empty()) {
                    match place(written) {
                        Some(folder) => folders.push(folder),
                        None => missing = missing.or(Some(written.trim().to_string())),
                    }
                }
            }
        }
        let folders = distinct(folders);
        let artwork = |name: &str| match settings.artwork(name) {
            Some(written) => {
                let folder = place(&written);
                if folder.is_none() && at(&written).is_absolute() {
                    other_pictures.set(other_pictures.take().or(Some(written)));
                }
                folder
            }
            None => child(&child(path, "medium_artwork")?, name),
        };
        let mut media = Vec::new();
        for (name, kind) in PICTURES {
            let mut art = Art::default();
            artwork(name).inspect(|folder| art.pictures(folder));
            media.push((kind, art));
        }
        let mut videos = Art::default();
        artwork("video").inspect(|folder| videos.add(folder, &VIDEOS));
        media.push((MediaType::Video, videos));
        let mut stories = Art::default();
        artwork("story").inspect(|folder| stories.add(folder, &["txt"]));
        let names = |file: &str| -> Vec<String> {
            let text = child(path, file).and_then(|file| text(&file)).unwrap_or_default();
            lines(&text).map(str::to_string).collect()
        };
        let included = names("include.txt");
        Source {
            path: path.into(),
            files: files(&found.root, &folders, &settings, &included),
            included,
            excluded: names("exclude.txt").iter().map(|name| name.to_lowercase()).collect(),
            settings,
            folders,
            missing,
            other_pictures: other_pictures.take(),
            media,
            stories,
        }
    }

    /// How many games it shows.
    fn shown(&self) -> usize {
        match self.included.len() {
            0 => self.files.len(),
            listed => listed.min(self.files.len()),
        }
    }

    fn read(
        &self,
        found: &Found,
        details: &Details,
        taken: &mut Taken,
        known: &mut Known,
        library: &mut SourceLibrary,
    ) {
        let name = self.settings.name;
        if let Some(written) = self.other_pictures.as_ref().filter(|_| !self.files.is_empty()) {
            library.notes.push(note_other_pictures(written, &self.path));
        }
        if self.folders.is_empty() {
            if let Some(missing) = &self.missing {
                let text =
                    format!("The games of this collection are in {missing}, which isn't here.");
                library.notes.push(note("list-without-folder", &self.path, text));
            }
            if self.included.is_empty() {
                return;
            }
        }
        let system = console(found, name);
        let (mut systems, mut shares) =
            taken.systems(&found.root, name, system.clone(), &self.folders, library);
        if systems.is_empty() {
            let (folder, path) = (name.to_string(), self.path.join("roms"));
            let system = SourceSystem { folder, path, system };
            library.systems.push(system.clone());
            systems.push(system);
        }

        let list = details.lists.get(&self.settings.details().to_lowercase());
        if list.is_none()
            && !self.files.is_empty()
            && let Some(database) = &details.database
        {
            let text = format!(
                "The titles and details of {name} are only in RetroFE's own database, which isn't \
                 read."
            );
            library.notes.push(note("details-in-database", database, text));
        }
        let included: BTreeSet<String> =
            self.included.iter().map(|name| name.to_lowercase()).collect();
        let mut collection = SourceCollection { name: name.into(), ..Default::default() };
        let mut entries = Vec::new();
        let mut left_out = 0;
        for (game, (at, path)) in &self.files {
            let system = &systems[*at];
            // Another collection can have written the same folder in another way.
            let inside = path.strip_prefix(&self.folders[*at]).unwrap_or(path);
            let path = system.path.join(inside);
            shares |= taken.has(&path);
            let Some(key) = taken.key(system, &path) else { continue };
            let mut entry = self.entry(game, list);
            if self.excluded.contains(game) {
                entry.fields.insert(Field::Hidden, "true".into());
            } else if !included.is_empty() && !included.contains(game) {
                left_out += 1;
            } else {
                collection.entries.push(key.clone());
            }
            known.0.entry(name.to_lowercase()).or_default().insert(game.clone(), key.clone());
            (entry.key, entry.folder, entry.path) = (key, system.folder.clone(), path);
            entries.push(entry);
        }
        if left_out > 0 {
            let text = format!(
                "RetroFE doesn't show {left_out} games here, because include.txt doesn't name \
                 them. They came in as well."
            );
            library.notes.push(note("not-in-list", &self.path.join("include.txt"), text));
        }
        for game in &self.included {
            if self.files.contains_key(&game.to_lowercase()) {
                continue;
            }
            collection.missing.push(game.clone());
            let system = &systems[0];
            let mut entry = self.entry(&game.to_lowercase(), list);
            entry.key = format!("{}/{game}", system.folder);
            (entry.folder, entry.path) = (system.folder.clone(), missing_file(&system.path, game));
            let text = "The list names a game that isn't there.";
            library.notes.push(note("entry-without-file", &entry.path, text));
            library.unfiled.push(entry);
        }
        self.note_unused(&included, library);
        add_entries(library, entries, shares.then_some(collection), &self.path);
    }

    /// What is known about a game, by its name in lower case.
    fn entry(&self, game: &str, list: Option<&HashMap<String, Entry>>) -> SourceEntry {
        let mut entry = SourceEntry::default();
        if let Some(listed) = list.and_then(|list| list.get(game)) {
            entry.fields = listed.fields.clone();
            // RetroFE shows a game that HyperSpin has switched off.
            entry.fields.remove(&Field::Hidden);
            (entry.raw, entry.extra) = (listed.raw.clone(), listed.extra.clone());
        }
        let story = self.stories.get(game).and_then(text).map(|text| text.trim().to_string());
        if let Some(story) = story.filter(|story| !story.is_empty()) {
            entry.fields.insert(Field::Description, story);
        }
        let media = self.media.iter().filter_map(|(kind, art)| {
            let path = art.get(game)?.to_path_buf();
            Some(SourceMedia {
                kind: *kind,
                path,
                guessed: false,
                smaller: false,
                provided: None,
                region: None,
            })
        });
        entry.media = media.collect();
        entry
    }

    fn note_unused(&self, included: &BTreeSet<String>, library: &mut SourceLibrary) {
        let all = self.media.iter().flat_map(|(_, art)| art.keys());
        let is_used = |name: &String| self.files.contains_key(name) || included.contains(name);
        let count = all.filter(|name| !is_used(name)).count();
        let folder = self.path.join("medium_artwork");
        if count > 0 {
            let text = format!("{count} pictures or videos fit no game of this collection.");
            library.notes.push(note("artwork-without-game", &folder, text));
        }
        let is_read = |name: &str| {
            let name = name.to_lowercase();
            name == "video" || name == "story" || PICTURES.iter().any(|(known, _)| *known == name)
        };
        let others = folders_in(&folder).into_iter().filter(|(name, _)| !is_read(name));
        let others: Vec<String> = others.map(|(name, _)| name).collect();
        if !others.is_empty() {
            let text =
                format!("Artwork that the app has no kind for stayed: {}.", others.join(", "));
            library.notes.push(note("artwork-left-out", &folder, text));
        }
    }

    /// The favourites, the other playlists, and the games of other collections that this one
    /// shows.
    fn playlists(&self, known: &Known, library: &mut SourceLibrary) {
        let name = self.settings.name;
        let index: HashMap<String, usize> =
            library.entries.iter().enumerate().map(|(at, entry)| (entry.key.clone(), at)).collect();
        let files = child(&self.path, "playlists").map(|folder| files_in(&folder));
        for (_, path) in files.unwrap_or_default().iter().filter(|(_, path)| kind(path) == "txt") {
            let playlist = stem(path);
            let text = text(path).unwrap_or_default();
            // RetroFE sorts all games by a detail for the playlists with a star.
            let lines: Vec<&str> = lines(&text).filter(|line| *line != "*").collect();
            if lines.is_empty() || playlist.eq_ignore_ascii_case("lastplayed") {
                continue;
            }
            let (keys, missing) = resolve(known, name, &lines);
            if playlist.eq_ignore_ascii_case("favorites") {
                for key in keys {
                    if let Some(at) = index.get(&key) {
                        library.entries[*at].fields.insert(Field::Favorite, "true".into());
                    }
                }
            } else {
                add_collection(library, &playlist, keys, missing);
            }
        }
        let subs = files_in(&self.path).into_iter().filter(|(_, path)| kind(path) == "sub");
        for (_, path) in subs {
            let text = text(&path).unwrap_or_default();
            let mut lines: Vec<&str> = lines(&text).collect();
            if lines.is_empty() {
                lines.push("*");
            }
            let (keys, missing) = resolve(known, &stem(&path), &lines);
            add_collection(library, name, keys, missing);
        }
    }
}

fn resolve(known: &Known, collection: &str, lines: &[&str]) -> (Vec<String>, Vec<String>) {
    let (mut keys, mut missing) = (Vec::new(), Vec::new());
    for line in lines {
        match known.games(collection, line) {
            Some(found) => keys.extend(found),
            None => missing.push(line.to_string()),
        }
    }
    (keys, missing)
}

/// Playlists of several collections with one name are one list.
fn add_collection(
    library: &mut SourceLibrary,
    name: &str,
    entries: Vec<String>,
    missing: Vec<String>,
) {
    let at = library.collections.iter().position(|collection| collection.name == name);
    let at = at.unwrap_or_else(|| {
        library.collections.push(SourceCollection { name: name.into(), ..Default::default() });
        library.collections.len() - 1
    });
    let collection = &mut library.collections[at];
    for key in entries {
        if !collection.entries.contains(&key) {
            collection.entries.push(key);
        }
    }
    collection.missing.extend(missing);
}

/// The files that RetroFE lists. Without its file types it lists nothing, but the games are there.
/// In a folder that isn't part of RetroFE, only the games of `include.txt` come in when it names
/// some, and without file types nothing else says what is a game.
fn files(
    root: &Path,
    folders: &[PathBuf],
    settings: &Collection,
    included: &[String],
) -> BTreeMap<String, (usize, PathBuf)> {
    let included: BTreeSet<String> = included.iter().map(|name| name.to_lowercase()).collect();
    let types: Vec<String> = settings.types().iter().map(|kind| kind.to_lowercase()).collect();
    let all_below = settings.is_on("list.romHierarchy");
    let mut found: Vec<(String, usize, usize, PathBuf)> = Vec::new();
    for (index, folder) in folders.iter().enumerate() {
        let files = match all_below {
            true => files_below(folder, |_| false),
            false => files_in(folder).into_iter().map(|(_, path)| path).collect(),
        };
        let is_own = folder.starts_with(root);
        for path in files {
            let is_included = included.contains(&stem(&path).to_lowercase());
            if !(is_own || is_included || included.is_empty() && !types.is_empty()) {
                continue;
            }
            let rank = match types.is_empty() {
                true => {
                    let is_known =
                        folder.starts_with(root) || included.contains(&stem(&path).to_lowercase());
                    (is_known && can_be_game(&path, None)).then_some(0)
                }
                false => types.iter().position(|other| *other == kind(&path)),
            };
            found.extend(rank.map(|rank| (stem(&path).to_lowercase(), rank, index, path)));
        }
    }
    found.sort();
    let mut files = BTreeMap::new();
    for (name, _, index, path) in found {
        files.entry(name).or_insert((index, path));
    }
    files
}

/// How often and how long each game was played: `_Collection:name;3;1798000000` and
/// `_Collection:name;512.5`.
fn counts(collections: &Path, known: &Known, library: &mut SourceLibrary) {
    let mut found: HashMap<String, Vec<(Field, String)>> = HashMap::new();
    for (file, field) in [("playCount.txt", Field::PlayCount), ("timeSpent.txt", Field::PlayTime)] {
        let text = child(collections, file).and_then(|path| text(&path)).unwrap_or_default();
        for line in lines(&text) {
            let mut parts = line.split(';');
            let game = parts.next().and_then(|game| known.games("", game));
            let number = parts.next().and_then(|number| number.trim().parse::<f64>().ok());
            if let (Some([key]), Some(number)) = (game.as_deref(), number)
                && number >= 1.0
            {
                found
                    .entry(key.clone())
                    .or_default()
                    .push((field, format!("{:.0}", number.trunc())));
            }
        }
    }
    for entry in &mut library.entries {
        entry.fields.extend(found.remove(&entry.key).unwrap_or_default());
    }
}
