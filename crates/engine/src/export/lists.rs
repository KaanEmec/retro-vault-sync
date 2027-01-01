//! Game lists: rendered by `formats::write`, merged with what the destination has.

use super::places::Places;
use super::{PlannedFile, PlannedGame, Reason, Request, Source, State};
use crate::error::IoPath;
use crate::hash;
use crate::{Error, Result};
use formats::gamelist::{self, Dialect};
use formats::model::{ChangedThere, Choices, ExportGame, Field, Fields, Note};
use formats::paths::resolve;
use formats::read::MAX_TEXT;
use formats::rules::Target;
use formats::write::{self, WriteError};
use std::cell::{LazyCell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

/// Stands for a list that is there and can't be read. It can't be understood either, so the
/// writer leaves the list alone and makes no other one in its place.
const DAMAGED: &[u8] = b"<gameList><game";

pub(super) struct List {
    pub path: String,
    pub bytes: Vec<u8>,
    pub state: State,
    pub reason: Option<Reason>,
    pub old_size: u64,
}

impl List {
    fn left_alone(path: String, reason: Reason) -> List {
        let (bytes, state, old_size) = (Vec::new(), State::Excluded, 0);
        List { path, bytes, state, reason: Some(reason), old_size }
    }
}

pub(super) enum Rendered {
    Lists {
        lists: Vec<List>,
        notes: Vec<Note>,
        pending: Pending,
        /// Console folders whose new list hides one in another place, and that place.
        hidden: Vec<(String, PathBuf)>,
        /// Pictures that a list named and that ours take the place of there: ours and theirs.
        replaced: Vec<(String, Named)>,
        /// Every emulator choice that the app has there once the lists are, by its key, and
        /// the file of each.
        emulators: (BTreeMap<String, String>, BTreeMap<String, String>),
        changed_choices: Vec<ChangedThere>,
    },
    /// The lists need to know where the device sees the root. Holds an example, and what was
    /// wrong with the answer.
    DeviceRoot(String, Option<&'static str>),
    /// The list needs a command that starts the games. Holds an example, and what was wrong with
    /// the answer.
    LaunchCommand(&'static str, Option<&'static str>),
}

/// Files with edits that the launcher hadn't put into its lists.
#[derive(Default)]
pub(super) struct Pending {
    /// They are in the lists now.
    pub merged: Vec<String>,
    /// Edits of an even older list. The launcher ignores them, until a new list happens to have
    /// the size of that one.
    pub outdated: Vec<String>,
}

/// What the lists say about these games. Discs behind a playlist are entries of their own,
/// so that a launcher that lists every file hides them.
pub(super) fn entries<'a>(games: impl Iterator<Item = &'a PlannedGame>) -> Vec<ExportGame> {
    let mut entries = Vec::new();
    for game in games {
        entries.push(game.listed.clone());
        entries.extend(game.hidden.iter().map(|disc| ExportGame {
            entry: disc.clone(),
            fields: Fields::from([(Field::Hidden, "true".into())]),
            media: Vec::new(),
            ..game.listed.clone()
        }));
    }
    entries
}

pub(super) fn render(
    target: &Target,
    places: &Places,
    request: &Request,
    games: &[ExportGame],
    files_of_plan: &[PlannedFile],
) -> Result<Rendered> {
    // The writer can't carry an error, and a list made without an old one would lose its games.
    let problem = RefCell::new(None);
    let keep_first = |error: Error| {
        problem.borrow_mut().get_or_insert(error);
    };
    let elsewhere = lists_elsewhere(target, places, games);
    let read = |path: &str| match elsewhere
        .get(path)
        .map_or_else(|| read(places, path), |(_, list)| bytes(list))
    {
        Err(error) if places.is_one_file(&error) => Some(DAMAGED.to_vec()),
        found => found.map_err(keep_first).ok().flatten(),
    };
    let files = |path: &str| names(places, path).map_err(keep_first).unwrap_or_default();
    let by_path = LazyCell::new(|| {
        files_of_plan.iter().map(|file| (file.path.as_str(), file)).collect::<HashMap<_, _>>()
    });
    let same = |ours: &str, theirs: &str| {
        // Or with our file of the same name beside it, such as the track of a cue sheet.
        let beside = ours.rsplit_once('/').zip(theirs.rsplit_once('/'));
        let beside = beside.map(|((dir, _), (_, name))| format!("{dir}/{name}"));
        [Some(ours), beside.as_deref()]
            .into_iter()
            .flatten()
            .any(|ours| by_path.get(ours).is_some_and(|file| is_same(places, file, theirs)))
    };
    let is_ours = |path: &str| by_path.get(path).is_some_and(|file| file.state != State::Excluded);
    let root = places.root();
    let destination =
        write::Destination { read: &read, files: &files, same: &same, is_ours: &is_ours, root };
    let (root, command) = (request.root_on_device.as_deref(), request.launch_command.as_deref());
    let chosen = &request.emulators;
    let choices = Choices {
        consoles: chosen.consoles.clone(),
        written: chosen.written.clone(),
        replace: chosen.replace.clone(),
    };
    let mut rendered = match write::render(target, root, command, games, &choices, &destination) {
        Ok(rendered) => rendered,
        Err(WriteError::DeviceRoot { example, why, .. }) => {
            return Ok(Rendered::DeviceRoot(example, why));
        }
        Err(WriteError::LaunchCommand { example, why, .. }) => {
            return Ok(Rendered::LaunchCommand(example, why));
        }
    };
    if let Some(error) = problem.take() {
        return Err(error);
    }
    let pending = pending(target, places, games, &rendered)?;
    let systems = system_folders(target, games);
    let mut replaced = Vec::new();
    let mut lists = Vec::new();
    for (path, bytes) in rendered.files {
        if let Some(place) = places.link_out(&path) {
            let reason = Reason::Elsewhere { place: place.display().to_string() };
            lists.push(List::left_alone(path, reason));
            continue;
        }
        let old = match self::read(places, &path) {
            // Of a list without any structure, `DAMAGED` was read like a line.
            Err(error) if places.is_one_file(&error) => {
                rendered.unreadable.push(path);
                continue;
            }
            // Of a path below a file, Windows only says that nothing is there.
            Ok(None) if places.in_the_way(&path).is_some() => {
                rendered.unreadable.push(path);
                continue;
            }
            found => found?,
        };
        let state = match &old {
            None => State::New,
            Some(old) if *old == bytes => State::Identical,
            Some(_) => State::Updated,
        };
        if let (Some(old), Some(system)) =
            (old.as_ref().filter(|old| **old != bytes), systems.get(&path))
        {
            replaced.extend(replaced_pictures(target, places, system, (old, &bytes)));
        }
        let old_size = old.map_or(0, |old| old.len() as u64);
        lists.push(List { path, bytes, state, reason: None, old_size });
    }
    let unreadable = rendered.unreadable.into_iter();
    lists.extend(unreadable.map(|path| {
        let reason = places.in_the_way(&path).unwrap_or(Reason::UnreadableList);
        List::left_alone(path, reason)
    }));
    let is_new = |path: &str| lists.iter().any(|l| l.path == path && l.state == State::New);
    let hidden = elsewhere.into_iter().filter(|(path, _)| is_new(path));
    let hidden = hidden.map(|(_, hidden)| hidden).collect();
    Ok(Rendered::Lists {
        lists,
        notes: rendered.notes,
        pending,
        hidden,
        replaced,
        emulators: (rendered.emulators, rendered.emulator_files),
        changed_choices: rendered.changed_there,
    })
}

/// The folder of each game where the launcher's own lists say it. A list that can't be read says
/// nothing, and the export reports it.
pub(super) fn settle_folders(
    target: &Target,
    places: &Places,
    games: &[&ExportGame],
) -> Option<Vec<write::Settled>> {
    let read = |path: &str| read(places, path).ok().flatten();
    let files = |folder: &str| names(places, folder).unwrap_or_default();
    let destination = write::Destination {
        root: places.root(),
        read: &read,
        files: &files,
        same: &|_, _| false,
        is_ours: &|_| false,
    };
    write::settle_folders(target, &destination, games)
}

/// Titles of their own for the games where the target needs them, which keep those in its list.
/// A list that can't be read has no titles to keep, and stays as it is.
pub(super) fn settle_titles(
    target: &Target,
    places: &Places,
    request: &Request,
    games: &mut [&mut ExportGame],
) -> Vec<Note> {
    let read = |path: &str| read(places, path).ok().flatten();
    let files = |folder: &str| names(places, folder).unwrap_or_default();
    let destination = write::Destination {
        read: &read,
        files: &files,
        same: &|_, _| false,
        is_ours: &|_| false,
        root: places.root(),
    };
    write::settle_titles(target, request.root_on_device.as_deref(), &destination, games)
}

/// The console folder that the paths in each game list start from, by the path of the list.
fn system_folders(target: &Target, games: &[ExportGame]) -> HashMap<String, String> {
    let mut found = HashMap::new();
    for game in games {
        let system = game.moved.games.clone();
        let system = system.unwrap_or_else(|| target.roms.path.replace("{folder}", &game.folder));
        for list in target.lists.iter().filter(|list| list.ends_with(".xml")) {
            found.entry(write::place(target, list, game)).or_insert_with(|| system.clone());
        }
    }
    found
}

/// Pictures that the old list names and the new one names ours instead of. Ours are relative to
/// the export root.
fn replaced_pictures(
    target: &Target,
    places: &Places,
    system: &str,
    (old, new): (&[u8], &[u8]),
) -> Vec<(String, Named)> {
    let dialect = Dialect::of(&target.product);
    let (Ok(old), Ok(new)) = (gamelist::read(old, dialect), gamelist::read(new, dialect)) else {
        return Vec::new();
    };
    let counting = |list: gamelist::List| {
        let entries = list.entries.into_iter().filter(|entry| !entry.superseded && !entry.folder);
        entries.map(|entry| (entry.file, entry.media)).collect::<HashMap<_, _>>()
    };
    let old = counting(old);
    let mut found = Vec::new();
    for (file, media) in counting(new) {
        let Some(before) = old.get(&file) else { continue };
        for (tag, ours) in media {
            let theirs = before.iter().find(|(name, _)| *name == tag).map(|(_, path)| path);
            let Some(theirs) = theirs.filter(|theirs| **theirs != ours) else { continue };
            if let Some(ours) = resolve(system, &ours) {
                found.push((ours, named(places, system, theirs)));
            }
        }
    }
    found
}

/// A picture that a list names.
pub(super) enum Named {
    /// The path below the export root.
    Here(String),
    /// Nowhere below the export root. The path as the list writes it.
    Elsewhere(String),
}

/// Where a picture in a list is. A path from `~` or from the device's root leads to the longest
/// end of it, with a folder at least, that is a file below the export root. The root can be the
/// device's home folder, as RetroPie's is, or any folder above or below.
fn named(places: &Places, system: &str, written: &str) -> Named {
    let found = match is_on_device(written) {
        false => resolve(system, written),
        true => {
            let parts: Vec<&str> =
                written.split(['/', '\\']).filter(|part| !part.is_empty()).collect();
            let parts = parts.strip_prefix(&["~"]).unwrap_or(&parts);
            // A bare name would find any file of that name at the root.
            let ends = (0..parts.len().saturating_sub(1)).map(|skip| parts[skip..].join("/"));
            ends.into_iter().find(|end| places.within(end).is_ok_and(|place| place.is_file()))
        }
    };
    found.map_or_else(|| Named::Elsewhere(written.into()), Named::Here)
}

/// Whether a path in a list starts from `~` or from the device's root, or leads above the root.
pub(super) fn is_on_device(written: &str) -> bool {
    written.starts_with(['/', '\\', '~'])
        || written.as_bytes().get(1) == Some(&b':')
        || resolve("", written).is_none()
}

/// Lists in use that can't be written, because they lie outside the destination. The new list
/// goes where the launcher looks first, with everything from the old one. RetroPie links its
/// lists to `/opt`. By the path of the new list: the console's folder and the old list.
fn lists_elsewhere(
    target: &Target,
    places: &Places,
    games: &[ExportGame],
) -> BTreeMap<String, (String, PathBuf)> {
    let mut found = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for game in games.iter().filter(|game| seen.insert(game.folder.as_str())) {
        let mut lists = target.lists.iter().map(|list| write::place(target, list, game));
        let Some(first) =
            lists.next().filter(|first| places.within(first).is_ok_and(|first| !first.exists()))
        else {
            continue;
        };
        let in_use = lists.find(|list| places.join(list).is_file());
        let list = match in_use {
            Some(list) if places.within(&list).is_ok() => continue,
            Some(list) => places.join(&list),
            None => {
                let system = places.root().parent().and_then(Path::parent);
                let list = target.system_list.as_ref().map(|list| write::place(target, list, game));
                let Some(list) = system.zip(list).map(|(system, list)| system.join(list)) else {
                    continue;
                };
                list
            }
        };
        if list.is_file() {
            let list = list.canonicalize().unwrap_or(list);
            found.insert(first, (game.folder.clone(), list));
        }
    }
    found
}

/// Unsaved edits. The writer merged those of the list that is in use.
fn pending(
    target: &Target,
    places: &Places,
    games: &[ExportGame],
    rendered: &formats::model::Rendered,
) -> Result<Pending> {
    let mut found = Pending::default();
    let mut seen = BTreeSet::new();
    if target.pending_edits.is_empty() {
        return Ok(found);
    }
    for game in games.iter().filter(|game| seen.insert(game.folder.as_str())) {
        let lists = target.lists.iter().map(|list| write::place(target, list, game));
        let mut in_use = None;
        for list in lists {
            if readable(places, &list)?.is_file() {
                in_use = Some(list);
                break;
            }
        }
        // Edits of a list that the export can't change have to stay.
        in_use = in_use.filter(|list| places.within(list).is_ok());
        let Some(list) = in_use.filter(|list| !rendered.unreadable.contains(list)) else {
            continue;
        };
        let old = read(places, &list)?.unwrap_or_default();
        let is_replaced = rendered.files.iter().any(|(path, new)| *path == list && *new != old);
        let size = old.len();
        let for_this_list = format!("parentHash=\"{size}\"");
        for edits in &target.pending_edits {
            let folder = write::place(target, edits, game);
            for name in names(places, &folder)? {
                let path = format!("{folder}/{name}");
                let edit = match read(places, &path) {
                    Err(error) if places.is_one_file(&error) => continue,
                    found => found?.unwrap_or_default(),
                };
                let edit = String::from_utf8_lossy(&edit);
                if edit.contains(&for_this_list) {
                    found.merged.push(path);
                } else if is_replaced && edit.contains("parentHash=\"") {
                    found.outdated.push(path);
                }
            }
        }
    }
    Ok(found)
}

/// To read, a link may lead out of the destination. Nothing is ever written there.
fn readable(places: &Places, path: &str) -> Result<PathBuf> {
    let leads_out = || places.link_out(path).map(|_| places.join(path));
    places.within(path).or_else(|error| leads_out().ok_or(error))
}

/// The launcher's settings file that names the lists it shows, with its bytes when it is there.
/// `None` when the target has none, or it is outside the chosen folder.
pub(super) fn settings(
    target: &Target,
    places: &Places,
) -> Result<Option<(String, Option<Vec<u8>>)>> {
    let Some(path) = &target.game_lists.switch else { return Ok(None) };
    if places.within(path).is_err() {
        return Ok(None);
    }
    Ok(Some((path.clone(), read(places, path)?)))
}

pub(super) fn read(places: &Places, path: &str) -> Result<Option<Vec<u8>>> {
    bytes(&readable(places, path)?)
}

/// Whether a file that is there has the bytes that the export has for another place.
fn is_same(places: &Places, file: &PlannedFile, there: &str) -> bool {
    let Ok(place) = places.within(there) else { return false };
    let has_size = place.metadata().is_ok_and(|there| there.len() == file.size);
    has_size
        && match &file.source {
            Source::Vault { sha256, .. } => {
                hash::sha256(&place, &()).is_ok_and(|there| there == *sha256)
            }
            Source::Bytes(bytes) => fs::read(&place).is_ok_and(|there| there == *bytes),
            Source::Picture { .. } => false,
        }
}

/// A list larger than any real one is refused before it fills the memory.
fn bytes(place: &Path) -> Result<Option<Vec<u8>>> {
    let read = || {
        let size = fs::metadata(place)?.len();
        if size > MAX_TEXT {
            return Err(io::Error::other(format!("{size} bytes are too many for a list")));
        }
        fs::read(place)
    };
    match read() {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(None),
        Err(e) => Err(e).at(place),
    }
}

/// Names of the files in a folder.
fn names(places: &Places, folder: &str) -> Result<Vec<String>> {
    let place = readable(places, folder)?;
    let entries = match fs::read_dir(&place) {
        Ok(entries) => entries,
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(Vec::new());
        }
        Err(e) => return Err(e).at(place),
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.at(&place)?;
        if entry.path().is_file() {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();
    Ok(names)
}
