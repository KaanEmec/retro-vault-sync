//! What is at the destination now, and what that means for a planned file.

use super::manifest::{Manifest, Owner};
use super::{PlannedFile, Reason, Shown, Source, State, What};
use crate::Result;
use crate::drive::{is_one_file, link_out, within};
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
    pub root: &'a Path,
    pub rules: &'a [FileSystem],
    pub manifest: &'a Manifest,
    progress: &'a dyn Progress,
    folders: HashMap<String, Folder>,
}

impl<'a> Destination<'a> {
    pub fn new(
        root: &'a Path,
        rules: &'a [FileSystem],
        manifest: &'a Manifest,
        progress: &'a dyn Progress,
    ) -> Self {
        Destination { root, rules, manifest, progress, folders: HashMap::new() }
    }

    /// Fails for a folder that leads out of the destination.
    fn folder(&mut self, path: &str) -> Result<&Folder> {
        if !self.folders.contains_key(path) {
            let file_instead = file_instead(self.root, path);
            let place = match path {
                "" => self.root.to_path_buf(),
                _ if file_instead.is_some() => self.root.join(path),
                _ => within(self.root, path)?,
            };
            let mut files = HashMap::new();
            match fs::read_dir(&place) {
                Ok(entries) => {
                    for entry in entries {
                        let entry = entry.at(&place)?;
                        // Not `entry.metadata()`: a link to a file counts as that file.
                        let Ok(found) = fs::metadata(entry.path()) else { continue };
                        let name = entry.file_name().to_string_lossy().into_owned();
                        files.insert(key(&name, self.rules), There { name, found });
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
        let wanted = key(name, self.rules);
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
            Err(error) if is_one_file(&error, self.root) => {
                file.state = State::Conflicting;
                file.reason = Some(Reason::UnreadableThere);
                Ok(())
            }
            Err(error) => {
                let place = link_out(self.root, &file.path).ok_or(error)?;
                file.state = State::Excluded;
                file.reason = Some(Reason::Elsewhere { place: place.display().to_string() });
                Ok(())
            }
            Ok(()) => Ok(()),
        }
    }

    fn compare(&mut self, file: &mut PlannedFile) -> Result<()> {
        let manifest = self.manifest;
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
        file.state = if file.what == What::Marker {
            State::Identical
        } else if found.is_dir() {
            State::Conflicting
        } else if let Owner::App(entry) =
            manifest.owner(&file.path, &place, &found, self.progress)?
        {
            if entry.made_from == file.made_from {
                file.size = entry.size;
                State::Identical
            } else {
                State::Updated
            }
        } else {
            let shown = self.show(file.path.clone(), &place, &found, &mut file.shown)?;
            if is_same(file, &shown) { State::Identical } else { State::Conflicting }
        };
        file.reason = (file.state == State::Conflicting).then(|| match found.is_dir() {
            true => Reason::FolderThere,
            false => Reason::ChangedThere,
        });
        Ok(())
    }

    /// Finds the files that the device made out of our picture and shows instead of it. `copies`
    /// are their possible paths, the main one first.
    pub fn judge_copies(&mut self, file: &mut PlannedFile, copies: &[String]) -> Result<()> {
        let is_ours = matches!(file.state, State::New | State::Identical | State::Updated);
        let Some(newest) = self.manifest.newest(&file.path).filter(|_| is_ours) else {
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
        let manifest = self.manifest;
        if !matches!(file.state, State::New | State::Identical) {
            return Ok(());
        }
        for other in others.iter().filter(|other| **other != file.path) {
            let Some((place, found)) = self.look(other)? else { continue };
            if found.is_dir() {
                continue;
            }
            let owner = manifest.owner(other, &place, &found, self.progress)?;
            match owner {
                // An export stopped before it could remove the older one.
                Owner::App(_) if file.state == State::Identical => {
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
                Owner::App(_) => {
                    file.old_size = found.len();
                    file.replaces = Some(other.clone());
                    file.state = State::Updated;
                }
                Owner::Someone => {
                    file.old_size = found.len();
                    file.replaces = Some(other.clone());
                    file.state = State::Conflicting;
                    file.reason = Some(Reason::ChangedThere);
                    self.show(other.clone(), &place, &found, &mut file.shown)?;
                }
            }
            return Ok(());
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

/// A file that has the name of `folder`, or of one above it.
pub(super) fn file_instead(root: &Path, folder: &str) -> Option<String> {
    let ends = folder.match_indices('/').map(|(end, _)| end).chain([folder.len()]);
    ends.map(|end| &folder[..end]).find(|part| root.join(part).is_file()).map(String::from)
}

/// What the app can't replace: a file where a folder is needed, or the other way round.
pub(super) fn in_the_way(root: &Path, path: &str) -> Option<Reason> {
    match file_instead(root, parent(path)) {
        Some(name) => Some(Reason::FileThere { name }),
        None => root.join(path).is_dir().then_some(Reason::FolderThere),
    }
}
