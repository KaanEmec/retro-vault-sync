//! Pegasus: the metadata files in its game folders, the artwork beside them, and the folders and
//! favourites in its settings.

#[cfg(test)]
mod tests;

use super::card::{can_be_game, files_below, kind, relative, stem, without_tracks};
use super::emulationstation::files::Files;
use super::{ReadError, files_in, folders_in, holds_games, key, note, read_file, system_of};
use crate::detect::Found;
use crate::model::{
    Field, MediaType, SourceCollection, SourceEntry, SourceLibrary, SourceMedia, SourceSystem,
};
use crate::pegasus::{self, Entry, Game, KEYS, Metadata};
use crate::rules;
use crate::systems;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

/// How far below the chosen folder metadata files are looked for, such as in `roms/snes`.
const MAX_DEPTH: usize = 2;

/// Folders of Pegasus's own artwork.
const MEDIA: [&str; 2] = ["media", ".media"];

pub fn read(found: &Found) -> Result<SourceLibrary, ReadError> {
    if let Err(e) = found.root.read_dir() {
        return Err(ReadError::Unreadable { path: found.root.clone(), problem: e.to_string() });
    }
    let mut reader = Reader::new(found);
    let settings = settings_folder(&found.root);
    let mut folders = settings.iter().flat_map(|s| reader.listed_folders(s)).collect::<Vec<_>>();
    if folders.is_empty() {
        folders = game_folders(&found.root);
    }
    reader.allow(&folders);
    for folder in &folders {
        reader.folder(folder);
    }
    if let Some(settings) = &settings {
        reader.favourites(settings);
        let stats = settings.join("stats.db");
        if stats.is_file() {
            let text = "Pegasus keeps play counts and times in this file. They aren't read.";
            reader.library.notes.push(note("play-times-not-read", &stats, text));
        }
    }
    reader.library.entries = reader.entries.into_values().collect();
    Ok(reader.library)
}

/// The folder with Pegasus's settings: the chosen one, or where it lies in a home folder, on a
/// device's storage or beside a portable version.
fn settings_folder(root: &Path) -> Option<PathBuf> {
    let targets = rules::all().iter().filter(|target| target.product == "pegasus");
    let usual = targets.flat_map(|target| &target.folder_lists).map(|list| root.join(list));
    let lists = [root.join("game_dirs.txt")].into_iter().chain(usual);
    lists.into_iter().find(|list| list.is_file())?.parent().map(Path::to_path_buf)
}

fn metadata_files(folder: &Path) -> Vec<PathBuf> {
    let mut files = files_in(folder);
    files.retain(|(name, _)| pegasus::is_metadata_file(name));
    files.into_iter().map(|(_, path)| path).collect()
}

/// The folders with metadata files, and the console folders beside them that have none.
fn game_folders(root: &Path) -> Vec<PathBuf> {
    fn walk(folder: &Path, depth: usize, out: &mut BTreeSet<PathBuf>) {
        if !metadata_files(folder).is_empty() {
            out.insert(folder.to_path_buf());
        }
        for (name, path) in folders_in(folder) {
            if depth < MAX_DEPTH && !MEDIA.contains(&name.as_str()) && !path.is_symlink() {
                walk(&path, depth + 1, out);
            }
        }
    }
    let mut found = BTreeSet::new();
    walk(root, 0, &mut found);
    let above: BTreeSet<PathBuf> = found
        .iter()
        .filter(|folder| *folder != root)
        .filter_map(|folder| folder.parent().map(Path::to_path_buf))
        .collect();
    for (name, path) in above.iter().flat_map(|above| folders_in(above)) {
        if systems::is_known(&name) && holds_games(&path) {
            found.insert(path);
        }
    }
    found.into_iter().collect()
}

struct Reader<'a> {
    found: &'a Found,
    /// The chosen folder and the game folders. A list is text from anywhere, so nothing that it
    /// names is followed out of them.
    bases: Vec<PathBuf>,
    files: Files,
    library: SourceLibrary,
    /// By key, so that each game is there once.
    entries: BTreeMap<String, SourceEntry>,
    /// Genres that were already asked about.
    genres: HashSet<String>,
}

/// One metadata file.
struct File {
    path: PathBuf,
    metadata: Metadata,
    /// The console of each collection in it, when its short or full name tells.
    consoles: Vec<Option<String>>,
}

impl File {
    fn name(&self, collection: usize) -> &str {
        let block = self.metadata.collections().nth(collection);
        block.and_then(|entries| entries[0].values.first()).map_or("", String::as_str)
    }
}

impl<'a> Reader<'a> {
    fn new(found: &'a Found) -> Reader<'a> {
        let library = SourceLibrary {
            product: found.product.clone(),
            version: found.version.clone(),
            ..SourceLibrary::default()
        };
        Reader {
            found,
            bases: vec![found.root.clone()],
            files: Files::new(&[&found.root]),
            library,
            entries: BTreeMap::new(),
            genres: HashSet::new(),
        }
    }

    /// The person's own settings can name folders outside the chosen one.
    fn allow(&mut self, folders: &[PathBuf]) {
        self.bases.extend_from_slice(folders);
        self.files = Files::new(&self.bases.iter().map(PathBuf::as_path).collect::<Vec<_>>());
    }

    /// The folders that `game_dirs.txt` names.
    fn listed_folders(&mut self, settings: &Path) -> Vec<PathBuf> {
        let list = settings.join("game_dirs.txt");
        let bytes = match read_file(&list) {
            Ok(bytes) => bytes,
            Err(problem) => {
                self.library.notes.push(note("broken-list", &list, problem));
                return Vec::new();
            }
        };
        let mut folders = Vec::new();
        for line in lines(&bytes) {
            if super::is_on_foreign_server(self.found, Path::new(&line)) {
                let text = format!(
                    "It names the folder {line} on a server, which wasn't read. To bring in its \
                     games, import that folder."
                );
                self.library.notes.push(note("folder-missing", &list, text));
                continue;
            }
            // The games can lie outside the chosen folder, also beside a portable Pegasus.
            let there = plain(&settings.join(&line)).filter(|there| there.is_dir());
            let folder = match pegasus::is_whole(&line) {
                true => there.or_else(|| self.here(settings, &line)),
                false => self.here(settings, &line).or(there),
            };
            match folder.filter(|folder| folder.is_dir()) {
                Some(folder) if folders.contains(&folder) => {}
                Some(folder) => folders.push(folder),
                None => {
                    let text = format!("It names the folder {line}, which isn't on this computer.");
                    self.library.notes.push(note("folder-missing", &list, text));
                }
            }
        }
        folders
    }

    /// A path from the settings. A portable Pegasus writes it as seen from their folder. A whole
    /// one of another computer leads to the longest end of it that is below the chosen folder.
    fn here(&mut self, settings: &Path, written: &str) -> Option<PathBuf> {
        if !pegasus::is_whole(written) {
            return self.inside(&plain(&settings.join(written.replace('\\', "/")))?);
        }
        let own = self.inside(Path::new(written));
        own.or_else(|| self.files.find_device(&self.found.root, written))
    }

    /// A file or folder in one of the `bases`, spelled as on the disk. Nothing else is looked for
    /// on the disk, because asking about a path on a server contacts that server.
    fn inside(&mut self, path: &Path) -> Option<PathBuf> {
        let lower = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
        let wanted = lower(path);
        self.bases.iter().filter(|base| wanted.starts_with(lower(base))).find_map(|base| {
            let below: PathBuf = path.components().skip(base.components().count()).collect();
            self.files.find(base, below.to_str()?)
        })
    }

    fn folder(&mut self, folder: &Path) {
        let mut files = Vec::new();
        for path in metadata_files(folder) {
            match read_file(&path) {
                Ok(bytes) => {
                    let metadata = pegasus::parse(&String::from_utf8_lossy(&bytes));
                    let consoles = metadata.collections().map(|c| self.console(c)).collect();
                    self.note_skipped(&path, &metadata);
                    self.library.lists.push(path.clone());
                    files.push(File { path, metadata, consoles });
                }
                Err(problem) => self.library.notes.push(note("broken-list", &path, problem)),
            }
        }
        let searched = self.add_systems(folder, &files);
        let mut artwork = Artwork::of(&searched);
        files.iter().for_each(|file| self.collections(folder, file));
        let games =
            files.iter().flat_map(|file| file.metadata.games().map(move |game| (file, game)));
        // A file belongs to the entry that leads to it. The others only look like it, such as a
        // whole path on another drive.
        let leads_there = |(_, game): &(&File, Game)| {
            let mut paths = game.files().filter_map(|written| plain(&folder.join(written)));
            paths.any(|path| self.inside(&path).is_some() && path.exists())
        };
        let (sure, guesses): (Vec<_>, Vec<_>) = games.partition(leads_there);
        for (file, game) in sure.into_iter().chain(guesses) {
            self.game(folder, file, game, &mut artwork);
        }
        self.games_with_only_artwork(&mut artwork);
        self.library.notes.append(&mut artwork.notes);
    }

    fn console(&self, collection: &[Entry]) -> Option<String> {
        let names = ["shortname", "collection"];
        names.iter().find_map(|key| {
            let name = collection.iter().find(|entry| entry.key == *key)?.values.first()?;
            system_of(self.found, name)
        })
    }

    fn note_skipped(&mut self, path: &Path, metadata: &Metadata) {
        let next = |(a, _): &(usize, String), (b, _): &(usize, String)| a + 1 == *b;
        for lines in metadata.skipped.chunk_by(next) {
            let text: Vec<&str> = lines.iter().map(|(_, text)| text.as_str()).collect();
            let text = format!(
                "Pegasus doesn't read line {} and neither does the import, often because of an \
                 empty line above it: {}",
                lines[0].0 + 1,
                text.join(" ")
            );
            self.library.notes.push(note("skipped-lines", path, text));
        }
    }

    /// The console folders that these files are about, and every folder that Pegasus searches
    /// for them.
    fn add_systems(&mut self, folder: &Path, files: &[File]) -> Vec<PathBuf> {
        let name = file_name(folder);
        let own = system_of(self.found, &name);
        let named: BTreeSet<&String> = files.iter().flat_map(|f| &f.consoles).flatten().collect();
        let lost: BTreeSet<&str> =
            files.iter().flat_map(|f| f.metadata.above()).map(|entry| entry.key.as_str()).collect();
        if !lost.is_empty() {
            let text = format!(
                "Pegasus doesn't use lines above the first collection or game, and neither does \
                 the import: {}.",
                Vec::from_iter(lost).join(", ")
            );
            self.library.notes.push(note("skipped-lines", folder, text));
        }
        if own.is_none() && named.len() > 1 {
            self.add_consoles_below(folder, files);
        } else {
            let only = named.first().map(|console| console.to_string());
            self.add_system(folder, own.or(only));
        }
        let mut searched = vec![folder.to_path_buf()];
        for file in files {
            for (collection, console) in file.metadata.collections().zip(&file.consoles) {
                let is_folder = |e: &&Entry| matches!(&*e.key, "directory" | "directories");
                for written in collection.iter().filter(is_folder).flat_map(|e| &e.values) {
                    let Some(more) = self.file(folder, written).filter(|path| path.is_dir()) else {
                        let text =
                            format!("It names the folder {written}, which isn't in this library.");
                        self.library.notes.push(note("folder-missing", &file.path, text));
                        continue;
                    };
                    if !more.starts_with(folder) {
                        self.add_system(&more, console.clone());
                    }
                    searched.push(more);
                }
            }
        }
        searched
    }

    /// One metadata file for several consoles, in the folder above theirs.
    fn add_consoles_below(&mut self, folder: &Path, files: &[File]) {
        // The consoles of the collections whose games are in a folder.
        let mut below: BTreeMap<PathBuf, BTreeSet<Option<&String>>> = BTreeMap::new();
        let mut has_loose = files_in(folder)
            .iter()
            .any(|(_, path)| can_be_game(path, None) && !metadata_files(folder).contains(path));
        for file in files {
            for game in file.metadata.games() {
                // The collection right above it. It is also in all earlier ones.
                let last = game.collections.checked_sub(1);
                let console = last.and_then(|last| file.consoles[last].as_ref());
                for path in game.files().filter_map(|written| self.file(folder, written)) {
                    let Ok(inside) = path.strip_prefix(folder) else { continue };
                    let mut parts = inside.components();
                    match (parts.next(), parts.next()) {
                        (Some(first), Some(_)) => {
                            below.entry(folder.join(first)).or_default().insert(console);
                        }
                        _ => has_loose = true,
                    }
                }
            }
        }
        for (name, path) in folders_in(folder) {
            if systems::is_known(&name) && holds_games(&path) {
                below.entry(path).or_default();
            }
        }
        if has_loose {
            self.add_system(folder, None);
        }
        for (path, consoles) in below {
            let by_name = system_of(self.found, &file_name(&path));
            let only = consoles.first().copied().flatten().filter(|_| consoles.len() == 1);
            self.add_system(&path, by_name.or(only.cloned()));
        }
    }

    fn add_system(&mut self, path: &Path, system: Option<String>) {
        let known = &self.library.systems;
        if known.iter().any(|known| known.path == path) {
            return;
        }
        // Two folders called `snes` need two names.
        let mut above = path.ancestors().map(file_name).filter(|name| !name.is_empty());
        let mut folder = above.next().unwrap_or_else(|| "Games".into());
        while known.iter().any(|known| known.folder == folder) {
            folder = match above.next() {
                Some(name) => format!("{name}/{folder}"),
                None => format!("{folder} 2"),
            };
        }
        self.library.systems.push(SourceSystem { folder, path: path.into(), system });
    }

    /// What a metadata file names, spelled as on the disk.
    fn file(&mut self, folder: &Path, written: &str) -> Option<PathBuf> {
        let seen = pegasus::seen_from(&file_name(folder), written);
        let mut ways = std::iter::once(written.to_string()).chain(seen);
        ways.find_map(|file| self.inside(&plain(&folder.join(file))?))
    }

    /// The entry for a file in one of the console folders.
    fn entry(&self, path: &Path) -> Option<SourceEntry> {
        let systems = self.library.systems.iter().filter(|system| path.starts_with(&system.path));
        let system = systems.max_by_key(|system| system.path.as_os_str().len())?;
        Some(SourceEntry {
            key: key(system, path)?,
            folder: system.folder.clone(),
            path: path.into(),
            ..SourceEntry::default()
        })
    }

    fn game(&mut self, folder: &Path, file: &File, game: Game, artwork: &mut Artwork) {
        let title = game.title();
        let mut notes = Vec::new();
        let mut say = |code: &str, text: String| notes.push(note(code, &file.path, text));
        let (mut there, mut missing) = (Vec::new(), Vec::new());
        for written in game.files() {
            let path = self.file(folder, written);
            match path {
                Some(path) => there.push((path, written)),
                None if pegasus::is_address(written) => {
                    let text = format!("{title} starts {written}, which is no file.");
                    say("entry-without-file", text);
                }
                None => {
                    let text = format!("{title} names {written}, which isn't in this library.");
                    say("entry-without-file", text);
                    let file = pegasus::seen_from(&file_name(folder), written).into_iter().next();
                    let path = file.and_then(|file| plain(&folder.join(file)));
                    missing.extend(path.map(|path| (path, written)));
                }
            }
        }
        if there.is_empty() && missing.is_empty() && game.files().next().is_none() {
            say("entry-without-file", format!("{title} names no file."));
        }
        if there.len() > 1 {
            let text = format!(
                "{title} has {} files to choose from. Discs of one game stay together, and other \
                 files become games of their own with the same details.",
                there.len()
            );
            say("several-files", text);
        }
        self.library.notes.append(&mut notes);
        let is_unfiled = there.is_empty();
        // Without any of its files, one entry can still bring its details to a game of the vault.
        let paths = if is_unfiled { missing.into_iter().take(1).collect() } else { there };
        for (path, written) in paths {
            let Some(mut entry) = self.entry(&path) else {
                if !is_unfiled {
                    let text = "The list names a game outside its console folder.";
                    self.library.notes.push(note("entry-outside", &path, text));
                }
                continue;
            };
            if self.entries.contains_key(&entry.key) {
                let text =
                    format!("{title} names a file that another game has, so it is left out.");
                self.library.notes.push(note("entry-twice", &path, text));
                continue;
            }
            self.details(folder, game, &mut entry);
            artwork.add(&path, title, &mut entry.media);
            // Pegasus takes the name from the list, whose capitals can differ from the disk's.
            for file in pegasus::seen_from(&file_name(folder), written) {
                let as_written = plain(&folder.join(file)).filter(|other| is_same(other, &path));
                as_written.iter().for_each(|file| artwork.add(file, "", &mut entry.media));
            }
            match is_unfiled {
                true => self.library.unfiled.push(entry),
                false => {
                    self.entries.insert(entry.key.clone(), entry);
                }
            }
        }
    }

    /// Everything but the files of a game.
    fn details(&mut self, folder: &Path, game: Game, to: &mut SourceEntry) {
        if !game.title().is_empty() {
            to.fields.insert(Field::Title, game.title().into());
        }
        let mut left: Vec<&Entry> = game.entries[1..].iter().collect();
        for (field, keys) in KEYS {
            let is_it = |entry: &&Entry| keys.contains(&entry.key.as_str());
            let mut entries: Vec<Entry> = left.iter().copied().filter(is_it).cloned().collect();
            if field == Field::Description && entries.is_empty() {
                entries = left.iter().filter(|e| e.key == "summary").copied().cloned().collect();
            }
            let Some(value) = pegasus::value(field, &entries) else { continue };
            if let Field::Rating | Field::ReleaseDate | Field::Players = field {
                let raw = entries.last().map(|entry| entry.values[0].clone());
                to.raw.extend(raw.filter(|raw| *raw != value).map(|raw| (field, raw)));
            }
            to.fields.insert(field, value);
            left.retain(|entry| !entries.iter().any(|used| used.lines == entry.lines));
        }
        for entry in left {
            match entry.key.as_str() {
                "file" | "files" => {}
                name => match picture_key(name) {
                    Some(kind) => self.pictures(folder, entry, kind, to),
                    None => to.extra.push((name.into(), extra(entry))),
                },
            }
        }
        for genre in game.entries.iter().filter(|e| matches!(&*e.key, "genre" | "genres")) {
            for genre in genre.values.iter().filter(|genre| genre.contains(',')) {
                if self.genres.insert(genre.clone()) {
                    let text = format!(
                        "{genre:?} is one genre for Pegasus, which takes one on each line. Split \
                         it in the vault if it means several."
                    );
                    self.library.notes.push(note("genre-with-comma", &to.path, text));
                }
            }
        }
    }

    /// The files of an `assets.` line.
    fn pictures(&mut self, folder: &Path, entry: &Entry, kind: MediaType, to: &mut SourceEntry) {
        for written in entry.values.iter().filter(|written| !written.is_empty()) {
            let path = self.file(folder, written).filter(|path| path.is_file());
            if let Some(path) = path {
                to.media.push(SourceMedia {
                    kind,
                    path,
                    guessed: false,
                    smaller: false,
                    provided: None,
                    region: None,
                });
                continue;
            }
            let text = if pegasus::is_address(written) {
                to.extra.push((entry.key.clone(), written.clone()));
                format!("{written} is on the web, so it isn't imported.")
            } else {
                format!("The list names {written:?}, which isn't in this library.")
            };
            self.library.notes.push(note("media-without-file", &to.path, text));
        }
    }

    /// Pegasus also shows files that no list names, with the artwork in their folder.
    fn games_with_only_artwork(&mut self, artwork: &mut Artwork) {
        for (folder, stem_there) in artwork.left_over() {
            let mut files: Vec<PathBuf> = files_in(&folder).into_iter().map(|(_, f)| f).collect();
            files.retain(|path| stem(path) == stem_there && can_be_game(path, None));
            for path in without_tracks(files) {
                let Some(mut entry) = self.entry(&path) else { continue };
                if !self.entries.contains_key(&entry.key) {
                    artwork.add(&path, "", &mut entry.media);
                    self.entries.insert(entry.key.clone(), entry);
                }
            }
        }
    }

    /// Lists that aren't a console, and what the vault has no place for.
    fn collections(&mut self, folder: &Path, file: &File) {
        const READ: [&str; 10] = [
            "collection",
            "shortname",
            "extension",
            "extensions",
            "file",
            "files",
            "directory",
            "directories",
            "sort-by",
            "regex",
        ];
        for (index, entries) in file.metadata.collections().enumerate() {
            let name = file.name(index);
            let lost: BTreeSet<&str> = entries.iter().map(|entry| entry.key.as_str()).collect();
            let lost: Vec<&str> = lost.into_iter().filter(|key| !READ.contains(key)).collect();
            if !lost.is_empty() {
                let text = format!(
                    "The vault has no place for these lines of the collection {name}: {}.",
                    lost.join(", ")
                );
                self.library.notes.push(note("collection-lines", &file.path, text));
            }
            let is_console = file.consoles[index].is_some() || file.consoles.len() < 2;
            if is_console {
                continue;
            }
            // Games join every collection above them, and a collection can name files itself.
            let own = entries.iter().filter(|e| matches!(&*e.key, "file" | "files"));
            let own = own.flat_map(|entry| &entry.values).map(String::as_str);
            let games = file.metadata.games().filter(|game| game.collections > index);
            let listed: Vec<&str> =
                own.chain(games.flat_map(|game| game.files().collect::<Vec<_>>())).collect();
            let mut list = SourceCollection { name: name.into(), ..SourceCollection::default() };
            for written in listed {
                match self.file(folder, written).and_then(|path| self.entry(&path)) {
                    Some(entry) if list.entries.contains(&entry.key) => {}
                    Some(entry) => list.entries.push(entry.key),
                    None => list.missing.push(written.into()),
                }
            }
            match self.library.collections.iter_mut().find(|known| known.name == list.name) {
                Some(known) => {
                    known.entries.append(&mut list.entries);
                    known.missing.append(&mut list.missing);
                }
                None => self.library.collections.push(list),
            }
        }
    }

    /// One game file on each line.
    fn favourites(&mut self, settings: &Path) {
        let list = settings.join("favorites.txt");
        let Ok(bytes) = read_file(&list) else { return };
        for line in lines(&bytes) {
            let Some(entry) = self.here(settings, &line).and_then(|path| self.entry(&path)) else {
                let text = format!("It names {line}, which isn't one of the games here.");
                self.library.notes.push(note("favourite-without-file", &list, text));
                continue;
            };
            let entry = self.entries.entry(entry.key.clone()).or_insert(entry);
            entry.fields.insert(Field::Favorite, "true".into());
        }
    }
}

/// The lines of a file with settings, without its comments.
fn lines(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let lines = text.strip_prefix('\u{feff}').unwrap_or(&text).lines().map(str::trim);
    lines.filter(|line| !line.is_empty() && !line.starts_with('#')).map(Into::into).collect()
}

/// Whether two paths differ only in capitals.
fn is_same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// The artwork of a key such as `assets.boxfront`. Pegasus has no names for manuals and 3D boxes,
/// so people keep them in keys of their own.
fn picture_key(key: &str) -> Option<MediaType> {
    match key {
        "x-manual" => Some(MediaType::Manual),
        "x-box3d" => Some(MediaType::Box3d),
        _ => pegasus::asset_key(key).and_then(pegasus::asset).map(|(_, kind)| kind),
    }
}

fn extra(entry: &Entry) -> String {
    match entry.key.as_str() {
        "launch" | "command" | "summary" => pegasus::joined(&entry.values),
        _ => pegasus::list(std::slice::from_ref(entry)).join("; "),
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Without `.` and `..` in it.
fn plain(path: &Path) -> Option<PathBuf> {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                plain.pop().then_some(())?;
            }
            part => plain.push(part),
        }
    }
    Some(plain)
}

/// The files of `media/<path of the game without its type>/`, by the path that they belong to.
struct Artwork {
    files: HashMap<PathBuf, Vec<SourceMedia>>,
    /// Paths that no game had yet.
    free: BTreeSet<PathBuf>,
    /// Folders that Pegasus searches for games.
    searched: Vec<PathBuf>,
    notes: Vec<crate::model::Note>,
}

impl Artwork {
    fn of(searched: &[PathBuf]) -> Artwork {
        let mut artwork = Artwork {
            files: HashMap::new(),
            free: BTreeSet::new(),
            searched: searched.to_vec(),
            notes: Vec::new(),
        };
        for folder in searched {
            for media in MEDIA.map(|name| folder.join(name)) {
                for path in files_below(&media, |_| false) {
                    let Some(above) = path.parent().filter(|above| *above != media) else {
                        continue;
                    };
                    artwork.found(folder.join(relative(&media, above)), path);
                }
            }
        }
        artwork
    }

    /// Pegasus takes these types only, and only in lower case.
    fn found(&mut self, game: PathBuf, path: PathBuf) {
        let Some((_, kind_there)) = pegasus::asset(&stem(&path)) else { return };
        let types: &[&str] = match kind_there {
            MediaType::Video => &["webm", "mp4", "avi"],
            _ => &["png", "jpg", "webp", "apng"],
        };
        if !types.contains(&kind(&path).as_str()) {
            return;
        }
        let ending = path.extension().unwrap_or_default().to_string_lossy().into_owned();
        if ending != ending.to_lowercase() {
            let text = "Pegasus doesn't find this file, because its type is in capitals.";
            self.notes.push(note("media-in-capitals", &path, text));
            return;
        }
        self.free.insert(game.clone());
        let media = SourceMedia {
            kind: kind_there,
            path,
            guessed: false,
            smaller: false,
            provided: None,
            region: None,
        };
        self.files.entry(game).or_default().push(media);
    }

    /// Adds what lies under the name of the game's file, or under its title.
    fn add(&mut self, game: &Path, title: &str, to: &mut Vec<SourceMedia>) {
        let folder = game.parent().unwrap_or(game);
        let mut places = vec![folder.join(stem(game))];
        let is_name = !title.is_empty() && !title.contains(['/', '\\']);
        if is_name {
            places.push(folder.join(title));
            let above = self.searched.iter().filter(|searched| game.starts_with(searched));
            places.extend(above.map(|searched| searched.join(title)));
        }
        for place in places {
            self.free.remove(&place);
            for media in self.files.get(&place).into_iter().flatten() {
                if !to.iter().any(|known| known.path == media.path) {
                    to.push(media.clone());
                }
            }
        }
    }

    /// Folder and file name without its type for the artwork that no game had yet.
    fn left_over(&self) -> Vec<(PathBuf, String)> {
        let split = |path: &PathBuf| Some((path.parent()?.to_path_buf(), file_name(path)));
        self.free.iter().filter_map(split).collect()
    }
}
