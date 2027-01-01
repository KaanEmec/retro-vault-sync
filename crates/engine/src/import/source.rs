//! Everything a source holds, read once. What to do with it is decided later, in `plan`.

use super::arcade;
use super::pictures::{self, Loose, Picture};
use super::saves;
use super::tables;
use super::titles;
use super::tree::Tree;
use crate::catalog::matches::Match;
use crate::catalog::releases::{ReleaseKind, Role};
use crate::drive::{self, Volume};
use crate::group::Game;
use crate::identify::{self, types};
use crate::progress::Progress;
use crate::reference::Reference;
use crate::scan::{FoundFile, Scan, note, scan};
use crate::system_files;
use crate::vault::volume_name;
use crate::{Error, Result};
use formats::arcade::{SetList, has_sets};
use formats::detect::Found;
use formats::model::{
    Field, Fields, MediaType, Note, SourceEntry, SourceLibrary, SourceMedia, SourceSystem,
    UnnamedArtwork,
};
use formats::names;
use formats::paths::{extension, file_name, join, parent};
use formats::pegasus::is_metadata_file;
use formats::read::{database, handheld, skyscraper_cache};
use formats::systems;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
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
    /// The drive, if it can be unplugged.
    pub(super) volume: Volume,
    pub library: SourceLibrary,
    /// Reader and scan together.
    pub notes: Vec<Note>,
    pub(super) groups: Vec<Group>,
    pub(super) games: Vec<FoundGame>,
    /// Artwork whose game isn't certain.
    pub(super) loose: Vec<Loose>,
    pub(super) saves: Vec<PathBuf>,
    /// The size of each of `saves`, in order.
    pub(super) save_sizes: Vec<u64>,
    /// Places below the source that may hold saves too, and whose files stay there.
    pub(super) saves_left: Vec<String>,
    /// BIOS files and settings, wherever they lie.
    pub(super) system: system_files::Found,
    /// Files that nothing here knows.
    pub(super) unknown: Vec<PathBuf>,
    /// The favourites and the custom collections, with at least one game each.
    pub(super) lists: Vec<SourceList>,
}

/// Favourites or a custom collection, as a choice of games.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct SourceList {
    /// `favourites`, or `collection/<name>`.
    pub id: String,
    /// The collection's name. Empty for the favourites.
    pub name: String,
    /// Positions in `Source::games`, each once.
    pub games: Vec<usize>,
}

/// Games of one folder that belong to one console. This is what the person corrects.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Group {
    pub id: String,
    pub folder: String,
    pub system: Option<String>,
    pub suggestion: Option<String>,
    /// What the console or the suggestion comes from. `None` when the launcher itself says it.
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct SourceFile {
    pub path: PathBuf,
    pub size: u64,
    pub modified: SystemTime,
}

impl SourceFile {
    pub fn name(&self) -> String {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }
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
    /// Other games of the source without which this one doesn't start, such as the parent and
    /// the BIOS of an arcade set. Positions in `Source::games`.
    pub needs: Vec<usize>,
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
    /// As the source has it. [`super::Choices::kind`] is what the picture comes in as.
    pub kind: MediaType,
    /// The source may have made it smaller than the original: it takes the place of a picture
    /// that the game has only when that one has fewer pixels (D-102).
    pub smaller: bool,
    /// Another site's picture beside the one the source would use. It only comes beside (D-101).
    pub alternative: bool,
    /// The folder that the person is asked about, by its position in `library.unnamed`.
    pub unnamed: Option<usize>,
    /// The region the source files it under. Otherwise its name may say one.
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

impl Request {
    pub(super) fn folder(&self) -> &Path {
        let chosen = &self.chosen;
        if chosen.is_file() { chosen.parent().unwrap_or(chosen) } else { chosen }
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
        let volume = volume(request.folder())?;
        let mut source = Source {
            volume,
            notes: library.notes.clone(),
            groups: Vec::new(),
            games: Vec::new(),
            loose: Vec::new(),
            saves: Vec::new(),
            saves_left: Vec::new(),
            save_sizes: Vec::new(),
            system: system_files::Found::default(),
            unknown: Vec::new(),
            lists: Vec::new(),
            request,
            library,
        };
        let mut pictures = Vec::new();
        let mut scans = Vec::new();
        // A scraper's cache holds no game file. Its entries only bring media and details.
        let is_cache = source.library.product == skyscraper_cache::PRODUCT;
        let roots = if is_cache { Vec::new() } else { outermost(&source.library.systems) };
        for root in roots {
            // A folder of one console, as most launchers have, names it while it is read.
            let inside = source.library.systems.iter().filter(|s| s.path.starts_with(&root));
            if let [one] = inside.collect::<Vec<_>>()[..]
                && let Some(system) = &one.system
            {
                progress.system(system);
            }
            let tree = Tree::read(&root, &source.library, lists, progress)?;
            source.add_games(&tree, lists);
            let systems: HashSet<_> = source.groups.iter().map(|g| &g.system).collect();
            progress.found(systems.len(), source.games());
            source.add_rest(&tree, &mut pictures);
            source.saves.extend(tree.saves);
            scans.push(tree.scan);
        }
        source.add_unfiled_elsewhere(&scans);
        if is_cache {
            progress.found(source.groups.len(), source.games());
        }
        if !source.request.chosen.is_file() {
            source.find_system_files(&scans, progress)?;
        }
        let listed: HashSet<&Path> =
            source.games.iter().flat_map(|g| &g.media).map(|m| m.file.path.as_path()).collect();
        pictures.retain(|picture: &Picture| !listed.contains(picture.file.path.as_path()));
        source.keep_only_chosen_file();
        if let Some(folder) = source.request.media.clone().or_else(|| source.media_beside()) {
            let artwork = scan(&folder, progress)?;
            source.notes.extend(artwork.notes.iter().cloned());
            // A folder inside the source was seen already.
            pictures.retain(|old| !old.file.path.starts_with(&folder));
            pictures.extend(pictures::among(&artwork));
        }
        pictures.extend(source.library.loose.iter().filter_map(pictures::unsure));
        source.loose = pictures::attach(&mut source.games, &source.groups, pictures);
        if source.request.chosen.is_file() {
            // The other pictures in the folder belong to games nobody asked for.
            source.loose.retain(|loose| loose.game.is_some());
        }
        let own = saves::in_own_folders(&source.request.found, progress)?;
        source.saves.extend(own.saves);
        source.notes.extend(own.notes);
        source.saves_left = own.left_out.into_iter().collect();
        source.saves.sort();
        source.saves.dedup();
        let size = |save: &PathBuf| std::fs::metadata(save).map_or(0, |about| about.len());
        source.save_sizes = source.saves.iter().map(size).collect();
        // Last, because the games above can still be taken away.
        source.link_needed();
        source.lists = source.lists();
        Ok(source)
    }

    /// Finds the games that an arcade set needs among the others of its system, as
    /// `Catalog::link_arcade_sets` does in the vault: a set by its started archive, a disk by
    /// its path. Without a system, only its own folder counts.
    fn link_needed(&mut self) {
        let groups = &self.groups;
        let place = |game: &FoundGame| match &groups[game.group].system {
            Some(system) => (Some(system.as_str()), None),
            None => (None, Some(game.group)),
        };
        let mut by_name: HashMap<(_, String), usize> = HashMap::new();
        for (index, game) in self.games.iter().enumerate() {
            for (part, _) in game.files() {
                let name = part.name.to_lowercase();
                if part.is_entry || !name.ends_with(".zip") {
                    by_name.entry((place(game), name)).or_insert(index);
                }
            }
        }
        let mut needs = Vec::with_capacity(self.games.len());
        for (index, game) in self.games.iter().enumerate() {
            let missing = game.parts.iter().filter(|p| p.file.is_none() && p.role == Role::Member);
            let found =
                missing.filter_map(|part| by_name.get(&(place(game), part.name.to_lowercase())));
            let mut found: Vec<usize> = found.copied().filter(|&other| other != index).collect();
            found.sort_unstable();
            found.dedup();
            needs.push(found);
        }
        for (game, found) in self.games.iter_mut().zip(needs) {
            game.needs = found;
        }
    }

    fn lists(&self) -> Vec<SourceList> {
        // An entry without its file is no game to choose: Check matches finds its game.
        let has_file = |game: &FoundGame| game.files().next().is_some();
        let mut by_key: HashMap<&str, usize> = HashMap::new();
        for (index, game) in self.games.iter().enumerate().filter(|(_, game)| has_file(game)) {
            by_key.extend(game.entries.iter().map(|entry| (entry.key.as_str(), index)));
        }
        let is_favourite = |game: &FoundGame| {
            let mut marks = game.entries.iter().filter_map(|e| e.fields.get(&Field::Favorite));
            has_file(game) && marks.any(|value| value.eq_ignore_ascii_case("true"))
        };
        let favourites = (0..self.games.len()).filter(|&index| is_favourite(&self.games[index]));
        let mut lists = vec![SourceList {
            id: "favourites".into(),
            name: String::new(),
            games: favourites.collect(),
        }];
        for collection in &self.library.collections {
            let mut seen = HashSet::new();
            let found = collection.entries.iter().filter_map(|key| by_key.get(key.as_str()));
            // The discs of one game can each be a line.
            let games = found.copied().filter(|index| seen.insert(*index)).collect();
            let id = format!("collection/{}", collection.name);
            lists.push(SourceList { id, name: collection.name.clone(), games });
        }
        lists.retain(|list| !list.games.is_empty());
        lists
    }

    /// Where an export to plain folders put the artwork: next to the folder with the games.
    fn media_beside(&self) -> Option<PathBuf> {
        let Request { chosen, found, .. } = &self.request;
        let media = chosen.join("media");
        (found.product == "folders" && found.root != *chosen && media.is_dir()).then_some(media)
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

    /// Whether any game has its file, and not only an entry in a list.
    pub fn has_game_files(&self) -> bool {
        self.games.iter().any(|game| game.files().next().is_some())
    }

    /// The pictures, videos and manuals that the scan found, in one order for the window to
    /// number them: those of the games, then the loose ones. Each lies in the source.
    pub fn pictures(&self) -> impl Iterator<Item = &Path> {
        let of_games = self.games.iter().flat_map(|game| &game.media).map(|media| &media.file);
        of_games.chain(self.loose.iter().map(|loose| &loose.file)).map(|file| file.path.as_path())
    }

    fn add_games(&mut self, tree: &Tree, lists: Lists) {
        let mut listed: Vec<(Game, Vec<SourceEntry>)> = Vec::new();
        let mut place: HashMap<String, usize> = HashMap::new();
        for entry in &self.library.entries {
            let Some(path) = tree.relative(&entry.path) else { continue };
            let Some(game) = tree.launched(&path) else {
                if !tree.scan.below(&path).is_empty() {
                    let text = "This folder holds several games, so its own picture and details \
                                belong to none of them.";
                    self.notes.push(note("ignored-entry", tree.scan.full_path(&path), text));
                }
                continue;
            };
            match place.get(&game.entry) {
                // A file that no list names adds nothing to a game that one does.
                Some(&known) if entry.unlisted && !listed[known].1[0].unlisted => {}
                // The entry of the playlist leads, whatever the order in the list. Of two for
                // one file the first does.
                Some(&known) if game.entry == path && listed[known].1[0].path != entry.path => {
                    listed[known].1.insert(0, entry.clone())
                }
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
        let (taken, left): (Vec<&Game>, Vec<&Game>) =
            tree.grouped.games.iter().filter(is_free).partition(|game| tree.takes_unlisted(game));
        let left = left.iter().map(|game| &game.entry);
        let beside = tree.scan.unlisted.iter().flatten();
        let beside = beside.filter(|path| types::is_game(&types::type_of(path)));
        self.notes.extend(not_listed(&tree.scan, left.chain(beside)));
        let unlisted: Vec<(Game, Vec<SourceEntry>)> =
            taken.into_iter().map(|game| (game.clone(), vec![tree.unlisted_entry(game)])).collect();
        for (game, entries) in listed.into_iter().chain(unlisted) {
            if game.parts.iter().all(|part| tree.is_save(&part.path)) {
                self.saves.extend(game.parts.iter().map(|part| tree.scan.full_path(&part.path)));
                continue;
            }
            self.notes.extend(game.notes.iter().cloned());
            self.add_game(tree, &game, entries, lists);
        }
        for entry in &self.library.unfiled.clone() {
            self.add_unfiled(tree, entry);
        }
    }

    /// A game that a list names without its file, if it lies in this folder. It can only bring
    /// details and media to a game that the vault has.
    fn add_unfiled(&mut self, tree: &Tree, entry: &SourceEntry) {
        let Some(path) = tree.relative(&entry.path) else { return };
        let system = tree.system_for(entry, &self.library).unwrap_or_else(|| tree.system_of(&path));
        self.add_unfiled_to(&system, entry);
    }

    /// The same for the games of a folder that isn't there at all, and those of a scraper's cache.
    fn add_unfiled_elsewhere(&mut self, scans: &[Scan]) {
        for entry in &self.library.unfiled.clone() {
            let mut systems = self.library.systems.iter();
            let system = systems.find(|system| system.folder == entry.folder).cloned();
            if let Some(system) = system
                && !scans.iter().any(|scan| entry.path.starts_with(&scan.root))
            {
                self.add_unfiled_to(&system, entry);
            }
        }
    }

    fn add_unfiled_to(&mut self, system: &SourceSystem, entry: &SourceEntry) {
        let by_name = || systems::find(&system.folder).map(|system| system.id.to_string());
        let known = entry.system.clone().or(system.system.clone());
        let suggestion = if known.is_none() { by_name() } else { None };
        let group = self.group(system, known, suggestion, None);
        let name = entry.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let part = FoundPart { is_entry: true, ..missing_part(name.clone(), Role::Entry) };
        self.games.push(FoundGame {
            group,
            kind: ReleaseKind::Game,
            guesses: names::parse(&name, false).fields(),
            name,
            is_folder: false,
            entries: vec![entry.clone()],
            parts: vec![part],
            // Skyscraper's own choice of each kind goes first, to be the main one of a game that
            // has none.
            media: (entry
                .media
                .iter()
                .filter_map(|media| listed_media(media, &self.library.unnamed)))
            .chain(entry.alternatives.media.iter().filter_map(|media| {
                Some(FoundMedia {
                    alternative: true,
                    ..listed_media(media, &self.library.unnamed)?
                })
            }))
            .collect(),
            arcade: None,
            needs: Vec::new(),
        });
    }

    fn add_game(&mut self, tree: &Tree, game: &Game, entries: Vec<SourceEntry>, lists: Lists) {
        let system = tree
            .system_for(&entries[0], &self.library)
            .unwrap_or_else(|| tree.system_of(&game.entry));
        let named = entries.iter().find_map(|entry| entry.system.clone());
        let mut known = named.or(system.system.clone());
        let mut candidate = None;
        let mut reason = None;
        // A game or folder that the launcher itself ties to a console needs no second opinion.
        if known.is_none() {
            let identity = identify::identify(&tree.scan, game, &tree.consoles);
            self.notes.extend(identity.notes);
            let by_name = || systems::find(&system.folder).map(|system| system.id.to_string());
            candidate = identity.candidates.first().cloned().or_else(by_name);
            known = identity.system;
            reason = Some(identity.reason).filter(|reason| !reason.is_empty());
        } else if game.parts.iter().any(|part| extension(&part.path) == "chd") {
            // But only the disc says that it needs another file.
            self.notes.extend(identify::identify(&tree.scan, game, &tree.consoles).notes);
        }
        let group = self.group(&system, known, candidate, reason);
        let is_arcade = self.groups[group].system.as_deref().is_some_and(has_sets);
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
        // A sheet or playlist can name the same absent file on two lines.
        let mut seen = HashSet::new();
        parts.retain(|part| seen.insert(part.name.clone()));
        let mut media = Vec::new();
        for entry in &entries {
            let unnamed = &self.library.unnamed;
            for picture in entry.media.iter().filter_map(|media| listed_media(media, unnamed)) {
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
            needs: Vec::new(),
        });
    }

    /// The group for games of one folder and one console, made on first use.
    fn group(
        &mut self,
        from: &SourceSystem,
        system: Option<String>,
        candidate: Option<String>,
        reason: Option<String>,
    ) -> usize {
        let folder = &from.folder;
        let mut id = match &system {
            Some(system) if from.system.as_ref() != Some(system) => format!("{folder}/{system}"),
            _ => folder.to_string(),
        };
        // The games for the SNES in `Games` aren't those of the folder `Games/snes`.
        while self.groups.iter().any(|group| group.id == id && group.folder != *folder) {
            id.push('/');
        }
        if let Some(index) = self.groups.iter().position(|group| group.id == id) {
            let group = &mut self.groups[index];
            group.suggestion = group.suggestion.take().or(candidate.filter(|_| system.is_none()));
            return index;
        }
        let suggestion = candidate.filter(|_| system.is_none());
        self.groups.push(Group { id, folder: folder.to_string(), system, suggestion, reason });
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
            let mut files = game.files().peekable();
            let is_unfiled = files.peek().is_none();
            is_unfiled
                || game.arcade.is_some()
                || !files.all(|(_, file)| known.contains(&*file.path))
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

/// The drive of a source, if it can be unplugged.
pub(super) fn volume(folder: &Path) -> Result<Volume> {
    match volume_name(folder) {
        Some(_) => drive::volume(folder),
        None => Ok(Volume::default()),
    }
}

fn read_library(found: &Found) -> Result<SourceLibrary> {
    let read = |found: &Found| {
        formats::read::read(found).map_err(|problem| Error::Invalid(problem.to_string()))
    };
    let databases = database::databases(found);
    if !databases.is_empty() {
        // A folder of games that isn't here is a question, and needs no database.
        read(found)?;
        let databases =
            databases.iter().map(|path| tables::read(path)).collect::<Result<Vec<_>>>()?;
        return database::read_tables(found, &databases)
            .map_err(|problem| Error::Invalid(problem.to_string()));
    }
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
pub(super) fn listed_media(media: &SourceMedia, unnamed: &[UnnamedArtwork]) -> Option<FoundMedia> {
    let about = std::fs::metadata(&media.path).ok().filter(|about| about.is_file())?;
    pictures::listed_type(&media.path)?;
    let modified = about.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    Some(FoundMedia {
        file: SourceFile { path: media.path.clone(), size: about.len(), modified },
        kind: media.kind,
        smaller: media.smaller,
        alternative: false,
        region: media.region.clone(),
        unnamed: unnamed.iter().position(|folder| media.path.starts_with(&folder.path)),
    })
}

/// One note for each folder with games that the launcher doesn't list.
fn not_listed<'a>(scan: &Scan, paths: impl Iterator<Item = &'a String>) -> Vec<Note> {
    let mut folders: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for path in paths {
        folders.entry(parent(path)).or_default().push(file_name(path));
    }
    let note = |(folder, mut names): (&str, Vec<&str>)| {
        names.sort_unstable();
        let text = format!(
            "Files here that the launcher doesn't list: {}, such as {}. They are left out.",
            names.len(),
            names[0]
        );
        note("not-listed", scan.full_path(folder), &text)
    };
    folders.into_iter().map(note).collect()
}

/// Game lists and notes of launchers. The readers know them.
fn is_list(name: &str) -> bool {
    let name = name.to_lowercase();
    is_metadata_file(&name)
        || name.starts_with("gamelist") && (name.contains(".xml") || name.ends_with(".ini"))
        || name.ends_with(".recalbox.conf")
        || matches!(
            name.as_str(),
            "miyoogamelist.xml" | "systeminfo.txt" | "_info.txt" | "map.txt" | "noload.txt"
        )
}

#[test]
fn metadata_files_of_pegasus_are_no_unknown_files() {
    for name in ["metadata.pegasus.txt", "Metadata.txt", "snes.metadata.pegasus.txt"] {
        assert!(is_list(name), "{name}");
    }
    assert!(!is_list("mymetadata.txt"));
}
