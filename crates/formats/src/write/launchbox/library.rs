//! Which of the vault's games a LaunchBox folder has already, over all its platforms.
//!
//! A person's game can lie anywhere and in a platform with any name. It is the vault's game when
//! it starts the same file, or when an export gave it its ID and its file still has the name.
//! The name of a file alone says too little: a hack often has the name of the original, and a
//! manual that of its game.

use super::super::{Destination, place};
use super::{is_same, own_ids, plain_title};
use crate::launchbox::document::Document;
use crate::launchbox::{self as rules};
use crate::model::ExportGame;
use crate::names;
use crate::paths::{extension, file_stem};
use crate::read::launchbox::{Places, below, full_path, platform_name};
use crate::rules::Target;
use crate::systems;
use std::collections::{BTreeMap, HashMap, HashSet};

pub(super) const PLATFORMS: &str = "Data/Platforms.xml";
const LISTS: &str = "Data/Platforms";

pub(super) struct Library<'a> {
    target: &'a Target,
    places: Places<'a>,
    pub lists: Vec<List>,
    /// Platform files that make no sense.
    pub unreadable: Vec<String>,
    /// In the order of their names.
    platforms: Vec<Platform>,
    /// Those of all games, in lower case.
    ids: HashSet<String>,
}

/// One platform file.
pub(super) struct List {
    pub path: String,
    /// Its name without `.xml`, which the folders of the platform have too.
    pub folder: String,
    pub document: Document,
    pub games: Vec<Entry>,
    parts: Vec<Part>,
}

pub(super) struct Entry {
    /// Position in the document.
    pub at: usize,
    pub id: String,
    pub title: String,
    pub file: File,
}

/// A disc, version or tool of a game.
struct Part {
    /// Position of its game in the list.
    of: usize,
    file: File,
}

/// A file that LaunchBox starts.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct File {
    pub written: String,
    /// Its whole path in one form, for comparing.
    path: String,
}

impl File {
    /// Whether it is the game at this whole path, or lies in it when that is a folder.
    fn is_at(&self, path: &str, game: &ExportGame) -> bool {
        self.path
            .strip_prefix(path)
            .is_some_and(|rest| rest.is_empty() || game.starts.is_some() && rest.starts_with('\\'))
    }
}

struct Platform {
    folder: String,
    system: Option<&'static str>,
    /// Where its new games go, below the export root.
    games: String,
}

/// The platforms that can hold the games of one console, the usual one first.
pub(super) struct Console<'a> {
    /// The folder that an export uses without any of them.
    usual: &'static str,
    own: Vec<&'a Platform>,
    /// Those for several consoles that an export keeps in one folder, such as `Arcade`.
    shared: Vec<&'a Platform>,
    /// Positions of their files.
    lists: HashSet<usize>,
}

/// A game in the library: positions of its list and in that list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Spot {
    pub list: usize,
    pub game: usize,
}

/// What a game of the export is in the library.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Is {
    There(Spot),
    /// The only one with this file name and title, but it starts another file.
    Known(Spot),
    /// A part of this game, which starts this file.
    Part(Spot, File),
    New {
        id: String,
        /// Another game with a file of this name.
        beside: Option<Spot>,
    },
}

impl Is {
    pub fn spot(&self) -> Option<Spot> {
        match self {
            Is::There(spot) | Is::Known(spot) | Is::Part(spot, _) => Some(*spot),
            Is::New { .. } => None,
        }
    }
}

impl Console<'_> {
    fn all(&self) -> impl Iterator<Item = &Platform> {
        self.own.iter().chain(&self.shared).copied()
    }

    /// The folders of the platforms that new games can go to.
    pub fn choices(&self) -> Vec<&str> {
        let platforms = if self.own.is_empty() { &self.shared } else { &self.own };
        platforms.iter().map(|platform| platform.folder.as_str()).collect()
    }
}

impl<'a> Library<'a> {
    pub fn read(target: &'a Target, destination: &Destination<'a>) -> Library<'a> {
        let (mut lists, mut unreadable) = (Vec::new(), Vec::new());
        let mut names = (destination.files)(LISTS);
        names.sort();
        for name in names {
            let Some((folder, "xml")) = name.rsplit_once('.') else { continue };
            let path = format!("{LISTS}/{name}");
            match Document::parse((destination.read)(&path)) {
                Some(document) => {
                    let file = |written: &str| File {
                        written: written.to_string(),
                        path: full_path(destination.root, written),
                    };
                    lists.push(List::read(path, folder.into(), document, file));
                }
                None => unreadable.push(path),
            }
        }
        let places = Places::at(destination.root);
        let platforms = platforms(target, destination);
        let games = lists.iter().flat_map(|list| &list.games);
        let ids = games.map(|game| game.id.to_lowercase()).collect();
        Library { target, places, lists, unreadable, platforms, ids }
    }

    pub fn entry(&self, spot: Spot) -> &Entry {
        &self.lists[spot.list].games[spot.game]
    }

    pub fn spots(&self) -> impl Iterator<Item = Spot> {
        let lists = self.lists.iter().enumerate();
        lists.flat_map(|(list, there)| (0..there.games.len()).map(move |game| Spot { list, game }))
    }

    /// The file that LaunchBox starts for a game which it has.
    pub fn file<'b>(&'b self, is: &'b Is) -> Option<&'b File> {
        match is {
            Is::There(spot) | Is::Known(spot) => Some(&self.entry(*spot).file),
            Is::Part(_, file) => Some(file),
            Is::New { .. } => None,
        }
    }

    /// Finds each game. No game of LaunchBox is two of the vault's.
    pub fn find(&self, games: &[&ExportGame]) -> Vec<Is> {
        let consoles = self.consoles(games);
        // The same for every order of `games`, and whatever folder they have so far.
        let mut order: Vec<usize> = (0..games.len()).collect();
        order.sort_by_key(|at| (&games[*at].system, &games[*at].entry));

        // In the order of their paths, so that all in one folder are beside each other.
        let mut by_file: BTreeMap<&str, Vec<Spot>> = BTreeMap::new();
        let mut by_id: HashMap<String, Vec<Spot>> = HashMap::new();
        for spot in self.spots() {
            let entry = self.entry(spot);
            by_id.entry(entry.id.to_lowercase()).or_default().push(spot);
            by_file.entry(&entry.file.path).or_default().push(spot);
        }
        let mut part_by_file: HashMap<&str, (Spot, &File)> = HashMap::new();
        for (spot, file) in self.parts() {
            part_by_file.entry(&file.path).or_insert((spot, file));
        }

        let paths = games.iter().map(|game| self.paths(game, &consoles[game.system.as_str()]));
        let paths: Vec<Vec<String>> =
            paths.map(|all| all.into_iter().map(|(path, _)| path).collect()).collect();
        let with_id = |at: usize| {
            // A second one comes only after the first was in use.
            let ids = own_ids(games[at]).map_while(|id| by_id.get(&id));
            ids.flatten().copied().collect::<Vec<Spot>>()
        };
        let has_path = |at: usize, spot: &Spot| {
            paths[at].iter().any(|path| self.entry(*spot).file.is_at(path, games[at]))
        };
        let starts = |at: usize| paths[at].iter().map(move |path| start_in(path, games[at]));
        // A folder can have several games in it, such as an expansion.
        let in_folder = |at: usize, path: &String| {
            if games[at].starts.is_none() {
                return Vec::new();
            }
            let inside = format!("{path}\\");
            let below = by_file.range(&*inside..);
            let below = below.take_while(|(file, _)| file.starts_with(&inside));
            let below = below.flat_map(|(_, spots)| spots.iter().copied());
            below.filter(|spot| self.is_like(*spot, games[at])).collect::<Vec<Spot>>()
        };
        let has_name = |at: usize, spot: &Spot| {
            let file = &self.entry(*spot).file.written;
            match games[at].starts {
                Some(_) => folders_of(file).any(|folder| folder == name_of(games[at])),
                None => is_same(last(file), last(&games[at].entry)),
            }
        };
        let ways: [&dyn Fn(usize) -> Vec<Spot>; 4] = [
            &|at| with_id(at).into_iter().filter(|spot| has_path(at, spot)).collect(),
            &|at| starts(at).filter_map(|path| by_file.get(&*path)).flatten().copied().collect(),
            &|at| paths[at].iter().flat_map(|path| in_folder(at, path)).collect(),
            &|at| with_id(at).into_iter().filter(|spot| has_name(at, spot)).collect(),
        ];
        let mut found: Vec<Option<Is>> = vec![None; games.len()];
        let mut taken: HashSet<Spot> = HashSet::new();
        for way in ways {
            for at in order.iter().copied() {
                if found[at].is_none()
                    && let Some(spot) = way(at).into_iter().find(|spot| !taken.contains(spot))
                {
                    taken.insert(spot);
                    found[at] = Some(Is::There(spot));
                }
            }
        }
        for (at, found) in found.iter_mut().enumerate().filter(|(_, found)| found.is_none()) {
            let part = starts(at).find_map(|path| part_by_file.get(&*path));
            *found = part.map(|(spot, file)| Is::Part(*spot, (*file).clone()));
        }

        // What is left can only be known by its name and title together.
        let mut by_name: HashMap<String, Vec<(Spot, Option<&File>)>> = HashMap::new();
        let has_folders = games.iter().any(|game| game.starts.is_some());
        let names = |file: &File| {
            let folders = folders_of(&file.written).filter(|_| has_folders);
            folders.chain([bare_name(&file.written)]).collect::<Vec<_>>()
        };
        for spot in self.spots().filter(|spot| !taken.contains(spot)) {
            for name in names(&self.entry(spot).file) {
                by_name.entry(name).or_default().push((spot, None));
            }
        }
        for (spot, file) in self.parts() {
            for name in names(file) {
                by_name.entry(name).or_default().push((spot, Some(file)));
            }
        }
        let ours = |game: &ExportGame| {
            let usual = consoles[game.system.as_str()].usual;
            (name_of(game), names::title_key(plain_title(game)), usual)
        };
        let mut sharing: HashMap<(String, String, &str), usize> = HashMap::new();
        for at in order.iter().filter(|at| found[**at].is_none()) {
            *sharing.entry(ours(games[*at])).or_default() += 1;
        }
        let mut ids = self.ids.clone();
        for at in order.iter().copied() {
            if found[at].is_some() {
                continue;
            }
            let game = games[at];
            let ours = ours(game);
            let lists = &consoles[game.system.as_str()].lists;
            let there = by_name.get(&ours.0).into_iter().flatten().copied();
            let there: Vec<_> = there.filter(|(spot, _)| lists.contains(&spot.list)).collect();
            let is_it = |(spot, part): &&(Spot, Option<&File>)| {
                let file = part.unwrap_or(&self.entry(*spot).file);
                names::title_key(&self.entry(*spot).title) == ours.1
                    && is_named_like(&file.written, game)
                    && !self.is_empty(file)
                    && (part.is_none() || self.has(file))
            };
            let mut same = there.iter().filter(is_it);
            if sharing[&ours] == 1
                && let Some((spot, part)) = same.next()
                && same.all(|(other, _)| other == spot)
            {
                // The game itself comes before its parts.
                found[at] = Some(match part {
                    None => Is::Known(*spot),
                    Some(file) => Is::Part(*spot, (*file).clone()),
                });
                continue;
            }
            let id = own_ids(game).find(|id| !ids.contains(id));
            let id = id.expect("the numbers of the IDs never end");
            ids.insert(id.clone());
            let beside = there.iter().find(|(_, part)| part.is_none()).map(|(spot, _)| *spot);
            found[at] = Some(Is::New { id, beside });
        }
        found.into_iter().map(|found| found.expect("every game is found or new")).collect()
    }

    fn parts(&self) -> impl Iterator<Item = (Spot, &File)> {
        self.lists.iter().enumerate().flat_map(|(list, there)| {
            there.parts.iter().map(move |part| (Spot { list, game: part.of }, &part.file))
        })
    }

    /// Whether an export added the game at `spot` for this one.
    pub fn is_ours(&self, spot: Spot, game: &ExportGame) -> bool {
        let id = self.entry(spot).id.to_lowercase();
        own_ids(game).take_while(|own| self.ids.contains(own)).any(|own| own == id)
    }

    /// The platforms for the console of each game.
    pub fn consoles<'g>(&self, games: &[&'g ExportGame]) -> HashMap<&'g str, Console<'_>> {
        let mut found = HashMap::new();
        for game in games {
            found.entry(game.system.as_str()).or_insert_with(|| self.console(&game.system));
        }
        found
    }

    fn console(&self, system: &str) -> Console<'_> {
        let folders = systems::folders(&self.target.folders);
        let usual = |system| Some(folders?.for_system(system)?.name);
        let usual_name = usual(system).unwrap_or_default();
        let is_usual = |platform: &&Platform| is_same(&platform.folder, usual_name);
        let shares = |platform: &&Platform| {
            is_usual(platform) || platform.system.is_some_and(|other| usual(other) == usual(system))
        };
        let platforms = self.platforms.iter().filter(shares);
        let (mut own, mut shared): (Vec<_>, Vec<_>) =
            platforms.partition(|platform| platform.system == Some(system));
        own.sort_by_key(|platform| !is_usual(platform));
        shared.sort_by_key(|platform| !is_usual(platform));
        let folders = own.iter().chain(&shared).map(|platform| platform.folder.as_str());
        let lists = folders.chain([usual_name]).filter_map(|folder| self.list_of(folder)).collect();
        Console { usual: usual_name, own, shared, lists }
    }

    /// The position of a platform's file.
    fn list_of(&self, folder: &str) -> Option<usize> {
        self.lists.iter().position(|list| is_same(&list.folder, folder))
    }

    /// Where the file of a game is after an export: in the folder that this one has for it, or in
    /// that of another platform for its console. Whole paths, and the folders of the games.
    fn paths(&self, game: &ExportGame, console: &Console) -> Vec<(String, String)> {
        let own = place(self.target, &self.target.roms.path, game);
        let folders = console.all().map(|platform| platform.games.clone());
        let path = |games: String| {
            (full_path(self.places.root, &format!("{games}/{}", game.entry)), games)
        };
        std::iter::once(own).chain(folders).map(path).collect()
    }

    /// The folder of the games in which an export put this file for the game. `None` when the
    /// file is another one.
    pub fn games_folder(
        &self,
        game: &ExportGame,
        console: &Console,
        file: &File,
    ) -> Option<String> {
        let mut paths = self.paths(game, console).into_iter();
        paths.find(|(path, _)| file.is_at(path, game)).map(|(_, games)| games)
    }

    /// Whether this is where the export puts the game.
    pub fn is_file_of(&self, game: &ExportGame, file: &File) -> bool {
        let own = place(self.target, &self.target.roms.path, game);
        file.is_at(&full_path(self.places.root, &format!("{own}/{}", game.entry)), game)
    }

    /// Whether the file is on this computer and has something in it. Not on a server that only the
    /// list names: that one isn't asked.
    pub fn has(&self, file: &File) -> bool {
        let place = self.places.locate(&file.written);
        place.file().is_some_and(|path| self.places.is_there(path)) && !self.is_empty(file)
    }

    fn is_empty(&self, file: &File) -> bool {
        let place = self.places.locate(&file.written);
        let found = place.file().and_then(|path| path.metadata().ok());
        found.is_some_and(|found| found.is_file() && found.len() == 0)
    }

    /// Whether a game in the folder of this one has its title and starts a program too.
    fn is_like(&self, spot: Spot, game: &ExportGame) -> bool {
        let entry = self.entry(spot);
        names::title_key(&entry.title) == names::title_key(plain_title(game))
            && is_named_like(&entry.file.written, game)
    }
}

impl List {
    pub fn new(path: String, folder: String) -> List {
        let document = Document::parse(None).expect("a new file makes sense");
        List { path, folder, document, games: Vec::new(), parts: Vec::new() }
    }

    fn read(path: String, folder: String, document: Document, file: impl Fn(&str) -> File) -> List {
        let (mut games, mut parts) = (Vec::new(), Vec::new());
        let mut by_id = HashMap::new();
        for (at, record) in document.records().enumerate() {
            let text = |name: &str| record.get(name).trim().to_string();
            match record.name.as_str() {
                "Game" => {
                    let (id, title) = (text("ID"), text("Title"));
                    by_id.insert(id.to_lowercase(), games.len());
                    games.push(Entry { at, id, title, file: file(&text("ApplicationPath")) });
                }
                "AdditionalApplication" => {
                    parts.push((text("GameID").to_lowercase(), text("ApplicationPath")));
                }
                _ => {}
            }
        }
        let part = |(id, written): (String, String)| {
            Some(Part { of: *by_id.get(&id)?, file: file(&written) })
        };
        let parts = parts.into_iter().filter_map(part).collect();
        List { path, folder, document, games, parts }
    }
}

/// The platforms that LaunchBox has. When their file makes no sense, the export itself says so.
fn platforms(target: &Target, destination: &Destination) -> Vec<Platform> {
    let Some(document) = Document::parse((destination.read)(PLATFORMS)) else { return Vec::new() };
    let rows = document.records().filter(|record| record.name == "Platform");
    let platforms = rows.map(|record| {
        let name = platform_name(record.get("Name"));
        let folder = rules::file_name(&name);
        let games = below(destination.root, record.get("Folder"));
        let games = games.filter(|games| !games.is_empty());
        // An import asks about a name such as `MAME`, which LaunchBox has for all of `Arcade`.
        let system = rules::system(&name, Some(record.get("ScrapeAs")));
        Platform {
            system: system.or_else(|| systems::find(&name)).map(|system| system.id),
            games: games.unwrap_or_else(|| target.roms.path.replace("{folder}", &folder)),
            folder,
        }
    });
    let mut platforms: Vec<Platform> =
        platforms.filter(|platform| !platform.folder.is_empty()).collect();
    platforms.sort_by(|a, b| a.folder.cmp(&b.folder));
    platforms
}

/// The name of a file on a path of any system.
fn last(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// A file name without its type and disc number, so that a playlist finds the game that starts
/// with the first of its discs.
fn bare_name(path: &str) -> String {
    let name = last(path);
    let bare = names::disc_name(name).map(|disc| disc.rest);
    bare.unwrap_or_else(|| file_stem(name).to_string()).to_lowercase()
}

/// The bare name of a game's file, or its folder with a `/`.
fn name_of(game: &ExportGame) -> String {
    match game.starts {
        Some(_) => format!("{}/", last(&game.entry).to_lowercase()),
        None => bare_name(&game.entry),
    }
}

/// The folders that can be the whole game of a file, which is as deep as
/// `Orbit/PS3_GAME/USRDIR/EBOOT.BIN`. LaunchBox can also have the folder itself.
fn folders_of(file: &str) -> impl Iterator<Item = String> {
    let names = file.rsplit(['\\', '/']).filter(|name| !name.is_empty() && *name != "..");
    names.take(4).map(|name| format!("{}/", name.to_lowercase()))
}

/// The whole path of what starts a game that has this whole path.
fn start_in(path: &str, game: &ExportGame) -> String {
    let inside = game.starts.as_ref().and_then(|starts| starts.strip_prefix(&game.entry));
    path.to_string() + &inside.unwrap_or_default().replace('/', "\\").to_lowercase()
}

/// Whether a file with the bare name of the game can be it. A manual or a tool often has that too.
fn is_named_like(written: &str, game: &ExportGame) -> bool {
    let (theirs, ours) = (last(written), last(&game.entry));
    let kind = extension(theirs);
    if let Some(starts) = &game.starts {
        return is_same(theirs, ours)
            || kind == extension(starts)
            || ["exe", "com", "bat", "cmd", "lnk", "scummvm", "svm"].contains(&kind.as_str());
    }
    let is_first =
        |disc: names::DiscName| disc.disc == 1 && disc.side.is_none_or(|side| side == 'A');
    if extension(ours) == "m3u" && names::disc_name(theirs).is_some_and(is_first) {
        return true;
    }
    is_same(file_stem(theirs), file_stem(ours))
        && (kind == extension(ours) || ["zip", "7z", "rar"].contains(&kind.as_str()))
}
