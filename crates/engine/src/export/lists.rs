//! Game lists: rendered by `formats::write`, merged with what the destination has.

use super::destination::{is_one_file, link_out, within};
use super::states::in_the_way;
use super::{PlannedGame, Reason, State};
use crate::error::IoPath;
use crate::{Error, Result};
use formats::model::{ExportGame, Field, Fields, Note};
use formats::rules::Target;
use formats::write::{self, WriteError};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::ErrorKind;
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
        /// Files with edits that the launcher hadn't put into its lists. They are in them now.
        pending: Vec<String>,
    },
    /// The lists need to know where the device sees the root. Holds an example.
    DeviceRoot(&'static str),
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
    root: &Path,
    root_on_device: Option<&str>,
    games: &[ExportGame],
) -> Result<Rendered> {
    // The writer can't carry an error, and a list made without an old one would lose its games.
    let problem = RefCell::new(None);
    let keep_first = |error: Error| {
        problem.borrow_mut().get_or_insert(error);
    };
    let read = |path: &str| match read(root, path) {
        Err(error) if is_one_file(&error, root) => Some(DAMAGED.to_vec()),
        found => found.map_err(keep_first).ok().flatten(),
    };
    let files = |path: &str| names(root, path).map_err(keep_first).unwrap_or_default();
    let destination = write::Destination { read: &read, files: &files };
    let mut rendered = match write::render(target, root_on_device, games, &destination) {
        Ok(rendered) => rendered,
        Err(WriteError::DeviceRoot { example, .. }) => return Ok(Rendered::DeviceRoot(example)),
    };
    if let Some(error) = problem.take() {
        return Err(error);
    }
    let pending = pending(target, root, games, &rendered.unreadable)?;
    let instead = instead(target, root, games);
    let mut lists = Vec::new();
    for (path, bytes) in rendered.files {
        let path = match (link_out(root, &path), instead.get(&path)) {
            (None, _) => path,
            (Some(_), Some(other)) => other.clone(),
            (Some(place), None) => {
                let reason = Reason::Elsewhere { place: place.display().to_string() };
                lists.push(List::left_alone(path, reason));
                continue;
            }
        };
        let old = match self::read(root, &path) {
            // Of a list without any structure, `DAMAGED` was read like a line.
            Err(error) if is_one_file(&error, root) => {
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
        let old_size = old.map_or(0, |old| old.len() as u64);
        lists.push(List { path, bytes, state, reason: None, old_size });
    }
    let unreadable = rendered.unreadable.into_iter();
    lists.extend(unreadable.map(|path| {
        let reason = in_the_way(root, &path).unwrap_or(Reason::UnreadableList);
        List::left_alone(path, reason)
    }));
    Ok(Rendered::Lists { lists, notes: rendered.notes, pending })
}

/// For a list behind a link that leads out of the destination: the place that the launcher
/// looks at before it. RetroPie links its lists to `/opt`, and a list beside the games wins.
fn instead(target: &Target, root: &Path, games: &[ExportGame]) -> HashMap<String, String> {
    let mut instead = HashMap::new();
    let mut seen = BTreeSet::new();
    for game in games.iter().filter(|game| seen.insert(game.folder.as_str())) {
        let mut places = target.lists.iter().map(|list| write::place(target, list, game));
        let Some(first) = places.next().filter(|first| within(root, first).is_ok()) else {
            continue;
        };
        instead.extend(places.map(|place| (place, first.clone())));
    }
    instead
}

/// Unsaved edits that the writer merged, which it does where there is a list to merge with.
fn pending(
    target: &Target,
    root: &Path,
    games: &[ExportGame],
    unreadable: &[String],
) -> Result<Vec<String>> {
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    if target.pending_edits.is_empty() {
        return Ok(found);
    }
    for game in games.iter().filter(|game| seen.insert(game.folder.as_str())) {
        let lists = target.lists.iter().map(|list| write::place(target, list, game));
        let mut in_use = None;
        for list in lists {
            if readable(root, &list)?.is_file() {
                in_use = Some(list);
                break;
            }
        }
        // Edits of a list that the export can't change have to stay.
        in_use = in_use.filter(|list| within(root, list).is_ok());
        let Some(list) = in_use.filter(|list| !unreadable.contains(list)) else { continue };
        let size = read(root, &list)?.map_or(0, |list| list.len());
        let for_this_list = format!("parentHash=\"{size}\"");
        for edits in &target.pending_edits {
            let folder = write::place(target, edits, game);
            for name in names(root, &folder)? {
                let path = format!("{folder}/{name}");
                let edit = match read(root, &path) {
                    Err(error) if is_one_file(&error, root) => continue,
                    found => found?.unwrap_or_default(),
                };
                // Edits of an older list stay. The launcher ignores them as well.
                if String::from_utf8_lossy(&edit).contains(&for_this_list) {
                    found.push(path);
                }
            }
        }
    }
    Ok(found)
}

/// To read, a link may lead out of the destination. Nothing is ever written there.
fn readable(root: &Path, path: &str) -> Result<PathBuf> {
    within(root, path).or_else(|error| link_out(root, path).map(|_| root.join(path)).ok_or(error))
}

fn read(root: &Path, path: &str) -> Result<Option<Vec<u8>>> {
    let place = readable(root, path)?;
    match fs::read(&place) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(None),
        Err(e) => Err(e).at(place),
    }
}

/// Names of the files in a folder.
fn names(root: &Path, folder: &str) -> Result<Vec<String>> {
    let place: PathBuf = if folder.is_empty() { root.into() } else { readable(root, folder)? };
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
