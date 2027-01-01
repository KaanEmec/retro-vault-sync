//! What is at the destination now, and what that means for a planned file.

use super::lists::Named;
use super::manifest::{Entry, Owner};
use super::places::Places;
use super::records::Records;
use super::{PlannedFile, Reason, Shown, Source, State, What};
use crate::Result;
use crate::error::IoPath;
use crate::file_names::{FileSystem, key};
use crate::hash::{self, sha256_of};
use crate::progress::Progress;
use formats::paths::{file_name, parent};
use std::collections::HashMap;
use std::fs::{self, Metadata};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// A file at the destination: its name as it is spelled there.
struct There {
    name: String,
    found: Metadata,
}

struct Folder {
    place: PathBuf,
    files: HashMap<String, There>,
    /// A file that has the name of this folder, or of one above it.
    file_instead: Option<String>,
}

/// The destination's folders. Each is read once, so an empty card costs nothing.
pub(super) struct Destination<'a> {
    places: &'a Places,
    /// Of each place.
    rules: &'a [Vec<FileSystem>],
    records: &'a Records,
    progress: &'a dyn Progress,
    folders: HashMap<String, Folder>,
}

impl<'a> Destination<'a> {
    pub fn new(
        places: &'a Places,
        rules: &'a [Vec<FileSystem>],
        records: &'a Records,
        progress: &'a dyn Progress,
    ) -> Self {
        Destination { places, rules, records, progress, folders: HashMap::new() }
    }

    fn rules(&self, path: &str) -> &'a [FileSystem] {
        &self.rules[self.places.split(path).0]
    }

    /// Fails for a folder that leads out of the destination.
    fn folder(&mut self, path: &str) -> Result<&Folder> {
        if !self.folders.contains_key(path) {
            let rules = self.rules(path);
            let file_instead = self.places.file_instead(path);
            let place = match file_instead {
                Some(_) => self.places.join(path),
                None => self.places.within(path)?,
            };
            let mut files = HashMap::new();
            match fs::read_dir(&place) {
                Ok(entries) => {
                    for entry in entries {
                        let entry = entry.at(&place)?;
                        // Not `entry.metadata()`: a link to a file counts as that file.
                        let Ok(found) = fs::metadata(entry.path()) else { continue };
                        let name = entry.file_name().to_string_lossy().into_owned();
                        files.insert(key(&name, rules), There { name, found });
                    }
                }
                Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {}
                Err(e) => return Err(e).at(place),
            }
            self.folders.insert(path.to_string(), Folder { place, files, file_instead });
        }
        Ok(&self.folders[path])
    }

    fn look(&mut self, path: &str) -> Result<Option<(PathBuf, Metadata)>> {
        let (folder, name) = (parent(path), file_name(path));
        let wanted = key(name, self.rules(folder));
        let Folder { place, files, .. } = self.folder(folder)?;
        Ok(files.get(&wanted).map(|there| (place.join(&there.name), there.found.clone())))
    }

    /// Compares one file with what is there.
    pub fn judge(&mut self, file: &mut PlannedFile) -> Result<()> {
        let compared = self.compare(file);
        self.or_unreadable(file, compared)
    }

    /// A file that can't be read is someone's until the person says otherwise. The others go on.
    fn or_unreadable(&self, file: &mut PlannedFile, compared: Result<()>) -> Result<()> {
        match compared {
            Err(error) if self.places.is_one_file(&error) => {
                file.state = State::Conflicting;
                file.reason = Some(Reason::UnreadableThere);
                Ok(())
            }
            Err(error) => {
                let place = self.places.link_out(&file.path).ok_or(error)?;
                file.state = State::Excluded;
                file.reason = Some(Reason::Elsewhere { place: place.display().to_string() });
                Ok(())
            }
            Ok(()) => Ok(()),
        }
    }

    fn compare(&mut self, file: &mut PlannedFile) -> Result<()> {
        let records = self.records;
        if let Some(name) = self.folder(parent(&file.path))?.file_instead.clone() {
            file.state = State::Conflicting;
            file.reason = Some(Reason::FileThere { name });
            return Ok(());
        }
        let Some((place, found)) = self.look(&file.path)? else {
            file.state = State::New;
            return Ok(());
        };
        file.old_size = found.len();
        (file.state, file.reason) = if file.what == What::Marker {
            (State::Identical, None)
        } else if found.is_dir() {
            (State::Conflicting, Some(Reason::FolderThere))
        } else {
            match records.owner(&file.path, &place, &found, self.progress)? {
                Owner::App(entry) if entry.made_from == file.made_from => {
                    file.size = entry.size;
                    (State::Identical, None)
                }
                Owner::App(entry) if entry.is_for(&file.games) && records.serves(entry) => {
                    (State::Updated, None)
                }
                owner => {
                    let shown = self.show(file.path.clone(), &place, &found, &mut file.shown)?;
                    match is_same(file, &shown) {
                        true => (State::Identical, None),
                        false => (State::Conflicting, Some(records.reason(&owner))),
                    }
                }
            }
        };
        Ok(())
    }

    /// Compares one of the person's lists with the file that has its name there. Someone else's
    /// file, and ours that someone changed since, wait for a yes.
    pub fn judge_list(&mut self, file: &mut PlannedFile) -> Result<()> {
        let compared = self.compare_list(file);
        self.or_unreadable(file, compared)
    }

    fn compare_list(&mut self, file: &mut PlannedFile) -> Result<()> {
        let records = self.records;
        if let Some(name) = self.folder(parent(&file.path))?.file_instead.clone() {
            file.state = State::Conflicting;
            file.reason = Some(Reason::FileThere { name });
            return Ok(());
        }
        let Some((place, found)) = self.look(&file.path)? else {
            file.state = State::New;
            return Ok(());
        };
        file.old_size = found.len();
        if found.is_dir() {
            (file.state, file.reason) = (State::Conflicting, Some(Reason::FolderThere));
            return Ok(());
        }
        let Source::Bytes(bytes) = &file.source else { return Ok(()) };
        let is_list = |entry: &Entry| entry.made_from == file.made_from;
        (file.state, file.reason) =
            match records.owner(&file.path, &place, &found, self.progress)? {
                Owner::App(entry)
                    if is_list(entry) && entry.is_for(&file.games) && records.serves(entry) =>
                {
                    match entry.sha256 == sha256_of(bytes) {
                        true => (State::Identical, None),
                        false => (State::Updated, None),
                    }
                }
                owner => {
                    let shown = self.show(file.path.clone(), &place, &found, &mut file.shown)?;
                    let by = match owner {
                        _ if is_same(file, &shown) => None,
                        Owner::App(entry) if is_list(entry) => {
                            Some("Another list that the app exported")
                        }
                        Owner::App(_) => Some("A file that the app wrote for the games"),
                        // The app wrote this list, and someone changed it since.
                        Owner::Someone if records.newest(&file.path).is_some_and(is_list) => {
                            (file.state, file.reason) =
                                (State::Conflicting, Some(Reason::ChangedThere));
                            return Ok(());
                        }
                        Owner::Someone => Some("A list that the app didn't write"),
                    };
                    match by {
                        None => (State::Identical, None),
                        Some(by) => (State::Conflicting, Some(Reason::NameTaken { by: by.into() })),
                    }
                }
            };
        Ok(())
    }

    /// Finds the files that the device made out of our picture and shows instead of it. `copies`
    /// are their possible paths, the main one first.
    pub fn judge_copies(&mut self, file: &mut PlannedFile, copies: &[String]) -> Result<()> {
        let is_ours = matches!(file.state, State::New | State::Identical | State::Updated);
        let newest = self.records.newest(&file.path).filter(|_| is_ours);
        // The device made its files out of the last picture that the app put there.
        let is_same = |newest: &&Entry| newest.made_from == file.made_from;
        let Some(newest) = newest.filter(|one| is_same(one) || one.is_for(&file.games)) else {
            return Ok(());
        };
        let mut there = Vec::new();
        for copy in copies {
            if let Some((_, found)) = self.look(copy)? {
                there.push((copy, found.len()));
            }
        }
        let main = there.first().filter(|(copy, _)| copies.first() == Some(*copy));
        // Our picture may never have arrived, when an export stopped. Its record has no time then.
        let arrived = newest.mtime > 0;
        if let Some((copy, size)) = main
            && file.state == State::New
            && newest.made_from == file.made_from
            && arrived
        {
            file.size = *size;
            file.state = State::Identical;
            file.planned_as = Some(std::mem::replace(&mut file.path, copy.to_string()));
        } else if !there.is_empty() {
            file.state = State::Updated;
            file.old_copies = there.into_iter().map(|(copy, _)| copy.clone()).collect();
        }
        Ok(())
    }

    /// Finds a picture of the same game in another file type, which the launcher could show
    /// instead of ours. `others` are its possible paths.
    pub fn judge_rivals(&mut self, file: &mut PlannedFile, others: &[String]) -> Result<()> {
        let compared = self.compare_rivals(file, others);
        self.or_unreadable(file, compared)
    }

    fn compare_rivals(&mut self, file: &mut PlannedFile, others: &[String]) -> Result<()> {
        let records = self.records;
        if !matches!(file.state, State::New | State::Identical) {
            return Ok(());
        }
        for other in others.iter().filter(|other| **other != file.path) {
            let Some((place, found)) = self.look(other)? else { continue };
            if found.is_dir() {
                continue;
            }
            let owner = records.owner(other, &place, &found, self.progress)?;
            match owner {
                // An export stopped before it could remove the older one.
                Owner::App(entry)
                    if file.state == State::Identical
                        && entry.is_for(&file.games)
                        && records.serves(entry) =>
                {
                    file.replaces = Some(other.clone());
                    file.state = State::Updated;
                }
                _ if file.state == State::Identical => {}
                // The type was a guess, and the real one is there already.
                Owner::App(entry) if entry.made_from == file.made_from => {
                    let planned = std::mem::replace(&mut file.path, other.clone());
                    file.planned_as.get_or_insert(planned);
                    file.size = entry.size;
                    file.state = State::Identical;
                }
                Owner::App(entry) if entry.is_for(&file.games) && records.serves(entry) => {
                    file.old_size = found.len();
                    file.replaces = Some(other.clone());
                    file.state = State::Updated;
                }
                owner => {
                    file.old_size = found.len();
                    file.replaces = Some(other.clone());
                    file.state = State::Conflicting;
                    file.reason = Some(records.reason(&owner));
                    self.show(other.clone(), &place, &found, &mut file.shown)?;
                }
            }
            return Ok(());
        }
        Ok(())
    }

    /// Takes the picture that an export put there for the same game under another name.
    pub fn judge_renamed(&mut self, file: &mut PlannedFile, older: &str) -> Result<()> {
        let is_ours = matches!(file.state, State::New | State::Identical | State::Updated);
        if !is_ours || file.replaces.is_some() {
            return Ok(());
        }
        let Some((place, found)) = self.look(older)?.filter(|(_, found)| found.is_file()) else {
            return Ok(());
        };
        if let Owner::App(_) = self.records.owner(older, &place, &found, self.progress)? {
            file.old_size = found.len();
            file.replaces = Some(older.to_string());
            file.state = State::Updated;
        }
        Ok(())
    }

    /// Finds whether the picture that a list names now, where it will name ours, is someone's.
    /// It stays named until the person says otherwise.
    pub fn judge_named(&mut self, file: &mut PlannedFile, theirs: &Named) -> Result<()> {
        let compared = self.compare_named(file, theirs);
        self.or_unreadable(file, compared)
    }

    fn compare_named(&mut self, file: &mut PlannedFile, theirs: &Named) -> Result<()> {
        if !matches!(file.state, State::New | State::Identical | State::Updated) {
            return Ok(());
        }
        let theirs = match theirs {
            Named::Here(theirs) => theirs,
            // Only the device can tell what it is.
            Named::Elsewhere(written) => {
                file.state = State::Conflicting;
                file.reason = Some(Reason::ChangedThere);
                file.shown = Some(Shown { path: written.clone(), size: 0, sha256: String::new() });
                return Ok(());
            }
        };
        // Copies that the device made, and older pictures, go once the lists name ours.
        if file.old_copies.iter().chain(&file.replaces).any(|path| path == theirs) {
            return Ok(());
        }
        let Some((place, found)) = self.look(theirs)?.filter(|(_, found)| found.is_file()) else {
            return Ok(());
        };
        let owner = self.records.owner(theirs, &place, &found, self.progress)?;
        if owner == Owner::Someone {
            file.state = State::Conflicting;
            file.reason = Some(owner.reason());
            self.show(theirs.clone(), &place, &found, &mut file.shown)?;
        }
        Ok(())
    }

    /// Notes which file a yes is for. One that can't be read stays without a digest.
    fn show(
        &self,
        path: String,
        place: &Path,
        found: &Metadata,
        shown: &mut Option<Shown>,
    ) -> Result<Shown> {
        let shown = shown.insert(Shown { path, size: found.len(), sha256: String::new() });
        shown.sha256 = hash::sha256(place, self.progress)?;
        Ok(shown.clone())
    }
}

/// Whether someone else already put the very same bytes there.
fn is_same(file: &PlannedFile, shown: &Shown) -> bool {
    let (size, theirs) = (shown.size, &shown.sha256);
    match &file.source {
        // The size of a fitted picture isn't known, but the original may have been copied.
        Source::Picture { sha256, .. } => sha256 == theirs,
        Source::Vault { sha256, .. } => file.size == size && sha256 == theirs,
        Source::Bytes(bytes) => file.size == size && sha256_of(bytes) == *theirs,
    }
}
