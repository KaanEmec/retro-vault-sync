//! Everything a source holds, read once. What to do with it is decided later, in `plan`.

use super::arcade;
use super::pictures::{self, Loose, Picture};
use super::saves;
use super::titles;
use crate::catalog::releases::{Match, ReleaseKind, Role};
use crate::group::{self, Consoles, Game, Grouped};
use crate::identify;
use crate::progress::Progress;
use crate::reference::Reference;
use crate::scan::{FoundFile, Scan, file_name, join, note, scan, slashed};
use crate::system_files;
use crate::{Error, Result};
use formats::arcade::SetList;
use formats::detect::Found;
use formats::model::{
    Field, Fields, MediaType, Note, SourceEntry, SourceLibrary, SourceMedia, SourceSystem,
};
use formats::names;
use formats::read::handheld;
use formats::systems;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What to import. Together with the choices it is enough to continue after a crash.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Request {
    /// The folder, card or single file the person chose.
    pub chosen: PathBuf,
    pub found: Found,
    /// Separate folder with artwork.
    pub media: Option<PathBuf>,
}

/// Lists that recognise games. An import works without them.
#[derive(Clone, Copy)]
pub struct Lists<'a> {
    pub reference: &'a Reference,
    pub arcade: &'a [SetList],
}

pub struct Source {
    pub request: Request,
    pub library: SourceLibrary,
    /// Reader and scan together.
    pub notes: Vec<Note>,
    pub(super) groups: Vec<Group>,
    pub(super) games: Vec<FoundGame>,
    /// Artwork whose game isn't certain.
    pub(super) loose: Vec<Loose>,
    pub(super) saves: Vec<PathBuf>,
    /// BIOS files and settings, wherever they lie.
    pub(super) system: system_files::Found,
    /// Files that nothing here knows.
    pub(super) unknown: Vec<PathBuf>,
}

/// Games of one folder that belong to one console. This is what the person corrects.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Group {
    pub id: String,
    pub folder: String,
    pub system: Option<String>,
    pub suggestion: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct SourceFile {
    pub path: PathBuf,
    pub size: u64,
    pub modified: SystemTime,
}

#[derive(Debug, Clone)]
pub(super) struct FoundGame {
    pub group: usize,
    pub kind: ReleaseKind,
    /// File or folder that stands for the game, such as `Voyage.m3u`.
    pub name: String,
    /// The game is a folder, and the names of its parts start with it.
    pub is_folder: bool,
    /// What the source says. The first entry leads. The others are menu items of the same
    /// game, such as its second disc.
    pub entries: Vec<SourceEntry>,
    pub parts: Vec<FoundPart>,
    pub media: Vec<FoundMedia>,
    /// Details from the file name and the arcade lists.
    pub guesses: Fields,
    pub arcade: Option<Match>,
}

#[derive(Debug, Clone)]
pub(super) struct FoundPart {
    pub name: String,
    pub role: Role,
    pub is_entry: bool,
    pub disc: Option<u32>,
    /// `None` for a part that something names and nobody found.
    pub file: Option<SourceFile>,
    /// The scan's view, for the hashes of what is in an archive.
    pub scanned: Option<FoundFile>,
}

#[derive(Debug, Clone)]
pub(super) struct FoundMedia {
    pub file: SourceFile,
    pub kind: MediaType,
    pub region: Option<String>,
}

impl FoundGame {
    pub fn key(&self) -> &str {
        &self.entries[0].key
    }

    pub fn files(&self) -> impl Iterator<Item = (&FoundPart, &SourceFile)> {
        self.parts.iter().filter_map(|part| Some((part, part.file.as_ref()?)))
    }
}

impl Source {
    /// Reads a recognised library and lists its files. Put the answer to a
    /// `ReadError::FolderMissing` into `request.found.moved` first. Of a product that the app
    /// can't read, only the games come in.
    pub fn read(request: Request, lists: Lists, progress: &dyn Progress) -> Result<Source> {
        let library = if request.chosen.is_file() {
            one_folder(parent_folder(&request.chosen))
        } else {
            read_library(&request.found)?
        };
        Source::of(request, library, lists, progress)
    }

    /// Lists the files of a library that was read already.
    pub fn of(
        request: Request,
        library: SourceLibrary,
        lists: Lists,
        progress: &dyn Progress,
    ) -> Result<Source> {
        let mut source = Source {
            notes: library.notes.clone(),
            groups: Vec::new(),
            games: Vec::new(),
            loose: Vec::new(),
            saves: Vec::new(),
            system: system_files::Found::default(),
            unknown: Vec::new(),
            request,
            library,
        };
        let mut pictures = Vec::new();
        let mut scans = Vec::new();
        for root in outermost(&source.library.systems) {
            let tree = Tree::read(&root, &source.library, progress)?;
            source.add_games(&tree, lists);
            source.add_rest(&tree, &mut pictures);
            source.saves.extend(tree.saves);
            scans.push(tree.scan);
        }
        if !source.request.chosen.is_file() {
            source.find_system_files(&scans, progress)?;
        }
        let listed: HashSet<&Path> =
            source.games.iter().flat_map(|g| &g.media).map(|m| m.file.path.as_path()).collect();
        pictures.retain(|picture: &Picture| !listed.contains(picture.file.path.as_path()));
        source.keep_only_chosen_file();
        if let Some(folder) = source.request.media.clone() {
            let artwork = finished(scan(&folder, progress)?)?;
            source.notes.extend(artwork.notes.iter().cloned());
            // A folder inside the source was seen already.
            pictures.retain(|old| !old.file.path.starts_with(&folder));
            pictures.extend(pictures::among(&artwork));
        }
        source.loose = pictures::attach(&mut source.games, &source.groups, pictures);
        if source.request.chosen.is_file() {
            // The other pictures in the folder belong to games nobody asked for.
            source.loose.retain(|loose| loose.game.is_some());
        }
        source.saves.extend(saves::in_own_folders(&source.request.found, progress)?);
        source.saves.sort();
        source.saves.dedup();
        Ok(source)
    }

    /// The folder that names this source in the catalog.
    pub(super) fn root(&self) -> String {
        let root = &self.request.found.root;
        let root = if root.as_os_str().is_empty() { &self.request.chosen } else { root };
        root.to_string_lossy().into_owned()
    }

    /// How many games were found, BIOS and device sets of arcade machines left out.
    pub fn games(&self) -> usize {
        self.games.iter().filter(|game| game.kind != ReleaseKind::Needed).count()
    }

    fn add_games(&mut self, tree: &Tree, lists: Lists) {
        let mut listed: Vec<(Game, Vec<SourceEntry>)> = Vec::new();
        let mut place: HashMap<String, usize> = HashMap::new();
        for entry in &self.library.entries {
            let Some(path) = tree.relative(&entry.path) else { continue };
            let Some(game) = tree.grouped.launched(&tree.scan, &path) else { continue };
            match place.get(&game.entry) {
                // The entry of the playlist leads, whatever the order in the list.
                Some(&known) if game.entry == path => listed[known].1.insert(0, entry.clone()),
                Some(&known) => listed[known].1.push(entry.clone()),
                None => {
                    place.insert(game.entry.clone(), listed.len());
                    listed.push((game, vec![entry.clone()]));
                }
            }
        }
        let claimed: HashSet<&str> =
            listed.iter().flat_map(|(game, _)| &game.parts).map(|p| p.path.as_str()).collect();
        let is_free = |game: &&Game| {
            !place.contains_key(&game.entry)
                && !game.parts.iter().any(|part| claimed.contains(part.path.as_str()))
        };
        let unlisted: Vec<(Game, Vec<SourceEntry>)> = tree
            .grouped
            .games
            .iter()
            .filter(is_free)
            .map(|game| (game.clone(), vec![tree.unlisted_entry(game)]))
            .collect();
        for (game, entries) in listed.into_iter().chain(unlisted) {
            if game.parts.iter().all(|part| tree.is_save(&part.path)) {
                self.saves.extend(game.parts.iter().map(|part| tree.scan.full_path(&part.path)));
                continue;
            }
            self.notes.extend(game.notes.iter().cloned());
            self.add_game(tree, &game, entries, lists);
        }
    }

    fn add_game(&mut self, tree: &Tree, game: &Game, entries: Vec<SourceEntry>, lists: Lists) {
        let system = tree.system_of(&game.entry);
        let mut known = system.system.clone();
        let mut candidate = None;
        // A folder that the launcher itself ties to a console needs no second opinion.
        if known.is_none() {
            let identity = identify::identify(&tree.scan, game, &tree.consoles);
            self.notes.extend(identity.notes);
            let by_name = || systems::find(&system.folder).map(|system| system.id.to_string());
            candidate = identity.candidates.first().cloned().or_else(by_name);
            known = identity.system;
        }
        let group = self.group(&system.folder, system.system.is_some(), known, candidate);
        let is_arcade = self.groups[group].system.as_deref().is_some_and(arcade::is_arcade);
        let found = is_arcade.then(|| arcade::inspect(&tree.scan, game, lists)).flatten();

        // The name of a folder that is a game matters: `Flight.ps3/`. Only `Voyage.m3u/Voyage.m3u`
        // is another way to write a playlist.
        let name = file_name(&game.entry).to_string();
        let same_name = game.start.as_deref().is_some_and(|start| file_name(start) == name);
        let is_folder = game.is_folder() && !name.is_empty() && !same_name;
        let name = if name.is_empty() { folder_name(&tree.scan.root) } else { name };
        let named = |part: &str| if is_folder { join(&name, part) } else { part.to_string() };
        let mut parts: Vec<FoundPart> = game
            .parts
            .iter()
            .filter_map(|part| {
                let file = tree.scan.find(&part.path)?;
                Some(FoundPart {
                    name: named(&part.name),
                    role: part.role,
                    is_entry: game.start.as_ref() == Some(&part.path),
                    disc: part.disc,
                    file: Some(source_file(&tree.scan, file)),
                    scanned: Some(file.clone()),
                })
            })
            .collect();
        parts.extend(game.missing.iter().map(|part| FoundPart {
            disc: part.disc,
            ..missing_part(named(&part.name), part.role)
        }));
        let mut kind = game.kind;
        let mut guesses = names::parse(&name, is_arcade).fields();
        let mut arcade = None;
        if let Some(found) = found {
            kind = found.kind;
            guesses.extend(found.title.map(|title| (Field::Title, title)));
            let has = |name: &String| parts.iter().any(|part| part.name.eq_ignore_ascii_case(name));
            let needed: Vec<String> = found.needed.into_iter().filter(|n| !has(n)).collect();
            parts.extend(needed.into_iter().map(|name| missing_part(name, Role::Member)));
            arcade = found.entry;
        }
        let mut media = Vec::new();
        for entry in &entries {
            for picture in entry.media.iter().filter_map(listed_media) {
                // The discs of a game often name the same cover.
                if !media.iter().any(|m: &FoundMedia| m.file.path == picture.file.path) {
                    media.push(picture);
                }
            }
        }
        self.games.push(FoundGame {
            group,
            kind,
            name,
            is_folder,
            entries,
            parts,
            media,
            guesses,
            arcade,
        });
    }

    /// The group for games of one folder and one console, made on first use.
    fn group(
        &mut self,
        folder: &str,
        from_folder: bool,
        system: Option<String>,
        candidate: Option<String>,
    ) -> usize {
        let id = match &system {
            Some(system) if !from_folder => format!("{folder}/{system}"),
            _ => folder.to_string(),
        };
        if let Some(index) = self.groups.iter().position(|group| group.id == id) {
            let group = &mut self.groups[index];
            group.suggestion = group.suggestion.take().or(candidate.filter(|_| system.is_none()));
            return index;
        }
        let suggestion = candidate.filter(|_| system.is_none());
        self.groups.push(Group { id, folder: folder.to_string(), system, suggestion });
        self.groups.len() - 1
    }

    /// Sorts the files that belong to no game.
    fn add_rest(&mut self, tree: &Tree, found_pictures: &mut Vec<Picture>) {
        self.notes.extend(tree.scan.notes.iter().cloned());
        self.notes.extend(tree.grouped.notes.iter().cloned());
        let kept: Vec<&Path> = self
            .library
            .system_paths
            .iter()
            .chain(self.library.settings.iter().map(|settings| &settings.path))
            .map(PathBuf::as_path)
            .collect();
        for path in &tree.grouped.unused {
            let Some(file) = tree.scan.find(path) else { continue };
            let full = tree.scan.full_path(path);
            if kept.iter().any(|kept| full.starts_with(kept)) {
                continue;
            }
            if tree.is_save(path) {
                self.saves.push(full);
            } else if let Some(picture) = pictures::picture(&tree.scan, file, false) {
                found_pictures.push(picture);
            } else if !is_list(file_name(path)) {
                self.unknown.push(full);
            }
        }
    }

    /// Some launchers want BIOS files among the games. They are no games then.
    fn find_system_files(&mut self, scans: &[Scan], progress: &dyn Progress) -> Result<()> {
        let library = &self.library;
        let scans: Vec<&Scan> = scans.iter().collect();
        self.system =
            system_files::find(&library.system_paths, &library.settings, &scans, progress)?;
        let known: HashSet<&Path> =
            self.system.files.iter().map(|file| file.path.as_path()).collect();
        self.unknown.retain(|path| !known.contains(path.as_path()));
        self.games.retain(|game| {
            game.arcade.is_some() || !game.files().all(|(_, file)| known.contains(&*file.path))
        });
        Ok(())
    }

    /// For a single file, the rest of its folder doesn't matter.
    fn keep_only_chosen_file(&mut self) {
        let chosen = self.request.chosen.clone();
        if !chosen.is_file() {
            return;
        }
        self.games.retain(|game| game.files().any(|(_, file)| file.path == chosen));
        let used: HashSet<usize> = self.games.iter().map(|game| game.group).collect();
        let kept: Vec<usize> = (0..self.groups.len()).filter(|i| used.contains(i)).collect();
        for game in &mut self.games {
            game.group = kept.iter().position(|&i| i == game.group).unwrap_or(0);
        }
        self.groups = kept.iter().map(|&i| self.groups[i].clone()).collect();
        self.saves.clear();
        self.unknown.clear();
        self.notes.retain(|note| note.path.as_ref() == Some(&chosen));
    }
}

/// One folder of the source with everything in it.
struct Tree {
    scan: Scan,
    grouped: Grouped,
    consoles: Consoles,
    /// Systems in this folder with their path relative to it, the deepest first.
    systems: Vec<(String, SourceSystem)>,
    /// Saved games that the reader named.
    saves: HashSet<PathBuf>,
}

impl Tree {
    fn read(root: &Path, library: &SourceLibrary, progress: &dyn Progress) -> Result<Tree> {
        let scan = finished(scan(root, progress)?)?;
        let mut systems: Vec<(String, SourceSystem)> = library
            .systems
            .iter()
            .filter_map(|s| Some((slashed(s.path.strip_prefix(root).ok()?)?, s.clone())))
            .collect();
        systems.sort_by_key(|(path, _)| std::cmp::Reverse(path.len()));
        let mut consoles = identify::console_folders(&scan);
        // Some launchers keep two consoles in one folder. There the name decides nothing.
        let shared = library.notes.iter().filter(|note| note.code == "shared-folder");
        for folder in shared.filter_map(|note| note.path.as_ref()?.strip_prefix(root).ok()) {
            consoles.remove(&slashed(folder).unwrap_or_default());
        }
        for (path, system) in &systems {
            // What the reader says goes before what a name suggests.
            if let Some(system) = &system.system {
                consoles.insert(path.clone(), system.clone());
            }
        }
        let grouped = group::group(&scan, &consoles, progress)?;
        let is_save = |note: &&Note| note.code == "save-beside-game";
        let saves = library.notes.iter().filter(is_save).filter_map(|n| n.path.clone()).collect();
        Ok(Tree { scan, grouped, consoles, systems, saves })
    }

    fn relative(&self, path: &Path) -> Option<String> {
        slashed(path.strip_prefix(&self.scan.root).ok()?)
    }

    fn system_of(&self, path: &str) -> SourceSystem {
        let holds = |folder: &str| {
            folder.is_empty()
                || path == folder
                || path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
        };
        // The tree starts at a system folder, so the last one always holds the path.
        let found = self.systems.iter().find(|(folder, _)| holds(folder));
        found.or(self.systems.last()).map(|(_, system)| system.clone()).unwrap_or_default()
    }

    fn is_save(&self, path: &str) -> bool {
        self.scan.find(path).is_some_and(|file| saves::is_save(path, file.size))
            || self.saves.contains(&self.scan.full_path(path))
    }

    /// The record of a game that no list mentions.
    fn unlisted_entry(&self, game: &Game) -> SourceEntry {
        let system = self.system_of(&game.entry);
        let path = self.scan.full_path(&game.entry);
        let inside = path.strip_prefix(&system.path).ok().and_then(slashed).unwrap_or_default();
        SourceEntry {
            key: join(&system.folder, &inside),
            folder: system.folder.clone(),
            path,
            ..SourceEntry::default()
        }
    }
}

fn read_library(found: &Found) -> Result<SourceLibrary> {
    let read = |found: &Found| {
        formats::read::read(found).map_err(|problem| Error::Invalid(problem.to_string()))
    };
    if !found.can_read {
        return read(&Found { product: "folders".into(), ..found.clone() });
    }
    let mut library = read(found)?;
    for cache in handheld::title_caches(&library) {
        match titles::rows(&cache) {
            Ok(rows) => handheld::add_cache_titles(&mut library, &found.root, &rows),
            Err(problem) => library.notes.push(note("broken-list", cache, &problem.to_string())),
        }
    }
    Ok(library)
}

fn finished(scan: Scan) -> Result<Scan> {
    if scan.complete { Ok(scan) } else { Err(Error::Cancelled) }
}

/// Folders of systems that lie in no other system's folder. Missing ones are left out: the
/// reader has a note about them.
fn outermost(systems: &[SourceSystem]) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> =
        systems.iter().filter(|s| s.path.is_dir()).map(|s| s.path.clone()).collect();
    paths.sort();
    let mut roots: Vec<PathBuf> = Vec::new();
    for path in paths {
        if !roots.iter().any(|root| path.starts_with(root)) {
            roots.push(path);
        }
    }
    roots
}

/// For a single file: its folder, whose name may be that of a console.
fn one_folder(path: &Path) -> SourceLibrary {
    let system = SourceSystem { folder: folder_name(path), path: path.into(), system: None };
    SourceLibrary { product: "folders".into(), systems: vec![system], ..SourceLibrary::default() }
}

fn parent_folder(path: &Path) -> &Path {
    path.parent().unwrap_or(path)
}

fn folder_name(path: &Path) -> String {
    path.file_name().map_or("Games".into(), |name| name.to_string_lossy().into_owned())
}

fn missing_part(name: String, role: Role) -> FoundPart {
    FoundPart { name, role, is_entry: false, disc: None, file: None, scanned: None }
}

pub(super) fn source_file(scan: &Scan, file: &FoundFile) -> SourceFile {
    SourceFile { path: scan.full_path(&file.path), size: file.size, modified: file.modified }
}

/// A picture that the source names itself. One that isn't there is skipped.
fn listed_media(media: &SourceMedia) -> Option<FoundMedia> {
    let about = std::fs::metadata(&media.path).ok().filter(|about| about.is_file())?;
    pictures::type_of(&media.path)?;
    let modified = about.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    Some(FoundMedia {
        file: SourceFile { path: media.path.clone(), size: about.len(), modified },
        kind: media.kind,
        region: media.region.clone(),
    })
}

/// Game lists and notes of launchers. The readers know them.
fn is_list(name: &str) -> bool {
    let name = name.to_lowercase();
    name.starts_with("gamelist") && (name.contains(".xml") || name.ends_with(".ini"))
        || matches!(
            name.as_str(),
            "miyoogamelist.xml" | "systeminfo.txt" | "_info.txt" | "map.txt" | "noload.txt"
        )
}
