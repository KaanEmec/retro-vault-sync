//! Gives every file its path at the destination.

use super::apps::{self, OtherApps};
use super::gather::Draft;
use super::layout::{self, split_type};
use super::media::{Choice, expected_size, is_picture, paths};
use super::places::{OnDrive, Places};
use super::{PlannedFile, Reason, Source, State, What, artwork};
use crate::Result;
use crate::catalog::files::{Status, StoredFile};
use crate::drive::file_fits;
use crate::file_names::{self, FileSystem, Planned, key};
use crate::hash::sha256_of;
use crate::vault::Vault;
use formats::descriptors::{self, Kind};
use formats::paths::{file_name, parent};
use formats::rules::Target;
use formats::write::place;
use std::collections::{HashMap, HashSet};

/// Larger ones are something else with the wrong name.
const LARGEST_LIST: u64 = 1 << 20;

pub(super) struct Assigner<'a> {
    pub vault: &'a Vault,
    pub target: &'a Target,
    /// The folders of the export and the drives they are on.
    there: (&'a Places, &'a [OnDrive]),
    /// What a name has to follow to be good in every place.
    pub rules: &'a [FileSystem],
    /// What takes each path: a fingerprint of the bytes, and the game's title.
    taken: HashMap<String, (String, String)>,
    /// Folders above the files in `taken`.
    folders: HashSet<String>,
    /// What the apps before this one at the destination put there.
    others: &'a OtherApps,
}

/// A picture that may be there under another file type.
pub(super) struct Rivals {
    /// Position in the files.
    pub file: usize,
    pub paths: Vec<String>,
    /// Those of them that the device makes out of our picture.
    pub copies: Vec<String>,
}

impl<'a> Assigner<'a> {
    pub fn new(
        vault: &'a Vault,
        target: &'a Target,
        there: (&'a Places, &'a [OnDrive]),
        rules: &'a [FileSystem],
        others: &'a OtherApps,
    ) -> Self {
        let (taken, folders) = (HashMap::new(), HashSet::new());
        Assigner { vault, target, there, rules, taken, folders, others }
    }

    fn fits(&self, file: &PlannedFile) -> bool {
        let (places, drives) = self.there;
        file_fits(&drives[places.split(&file.path).0].file_system, file.size)
    }

    /// Adds the files of all games. A game whose files can't all go is left out as a whole.
    /// Returns, for each game, the names in its playlists that lead nowhere.
    pub fn games(
        &mut self,
        drafts: &mut [Draft],
        files: &mut Vec<PlannedFile>,
    ) -> Result<Vec<Vec<String>>> {
        let mut planned = Vec::new();
        for draft in drafts.iter().filter(|draft| draft.goes_along()) {
            let base = place(self.target, &self.target.roms.path, &draft.game.listed);
            let made = draft.placed.playlist.iter().map(|(path, _)| path);
            let paths = draft.placed.files.iter().map(|(_, path)| path).chain(made);
            planned.extend(
                paths.map(|path| Planned { path: format!("{base}/{path}"), locked: draft.locked }),
            );
        }
        let names = file_names::plan(&planned, self.rules);
        let refused: HashSet<usize> = names.refused.into_iter().collect();
        let mut lost_names = Vec::new();
        let mut start = 0;
        for (index, draft) in drafts.iter_mut().enumerate() {
            let mut lost = Vec::new();
            if draft.goes_along() {
                let count = draft.placed.files.len() + draft.placed.playlist.iter().count();
                let range = start..start + count;
                start = range.end;
                let is_refused = range.clone().any(|at| refused.contains(&at));
                draft.game.excluded = if self.adopt(index, draft, files) {
                    None
                } else if is_refused {
                    Some(Reason::NameRefused)
                } else {
                    let (old, new) = (&planned[range.clone()], &names.paths[range]);
                    self.game(index, draft, old, new, files, &mut lost)?
                };
            }
            lost_names.push(lost);
        }
        Ok(lost_names)
    }

    /// Takes the copy of a game on several files that an app before this one put in the same
    /// console's folder, when this launcher starts each game by its whole path. Then both apps
    /// share it, whatever the names that this launcher would give it.
    fn adopt(&mut self, index: usize, draft: &mut Draft, files: &mut Vec<PlannedFile>) -> bool {
        if !apps::by_whole_path(self.target) {
            return false;
        }
        let Some((entry, copy)) = self.others.copy_of(draft.game.release) else { return false };
        let base = place(self.target, &self.target.roms.path, &draft.game.listed);
        let folder = format!("{}/", apps::whole(self.there.0, &base));
        let below = |path: &str| path.strip_prefix(&folder).map(String::from);
        let paths: Option<Vec<String>> = copy.iter().map(|file| below(&file.path)).collect();
        let (Some(entry), Some(paths)) = (below(entry), paths) else { return false };
        for (path, other) in paths.into_iter().zip(copy) {
            let path = format!("{base}/{path}");
            let file = PlannedFile {
                size: other.size,
                game: Some(index),
                source: other.source.clone(),
                made_from: other.made_from.clone(),
                ..PlannedFile::new(&path, What::Game)
            };
            if self.take(&file, &draft.game.title) {
                files.push(file);
            } else {
                draft.game.shared.push(file.path);
            }
        }
        draft.game.listed.entry = entry;
        true
    }

    /// `old` and `new` are the wanted and the final paths of the game's files, in the order of
    /// `Placed::files` and then the new playlist.
    fn game(
        &mut self,
        index: usize,
        draft: &mut Draft,
        old: &[Planned],
        new: &[String],
        files: &mut Vec<PlannedFile>,
        lost: &mut Vec<String>,
    ) -> Result<Option<Reason>> {
        let base = place(self.target, &self.target.roms.path, &draft.game.listed);
        let depth = base.split('/').count();
        let below: Vec<&str> =
            new.iter().filter_map(|path| path.splitn(depth + 1, '/').nth(depth)).collect();
        let own = match self.content(draft, new, &below, lost)? {
            Ok(own) => own,
            Err(reason) => return Ok(Some(reason)),
        };
        if own.iter().any(|(_, file)| !self.fits(file)) {
            return Ok(Some(Reason::TooLarge));
        }
        // Two games can share a file, but not a name. Two files of one game can get the same
        // name when the drive refuses their real ones.
        let mut names = HashSet::new();
        for (_, file) in &own {
            if !names.insert(key(&file.path, self.rules)) {
                return Ok(Some(Reason::NameTaken { by: draft.game.title.clone() }));
            }
            if let Some(by) = self.holder(file) {
                return Ok(Some(Reason::NameTaken { by }));
            }
        }
        for (at, mut file) in own {
            if !self.take(&file, &draft.game.title) {
                draft.game.shared.push(file.path);
                continue;
            }
            file.game = Some(index);
            let old = file_name(&old[at].path);
            let numbered = draft.placed.renamed_from.as_deref();
            let old = numbered.filter(|_| old == file_name(&draft.placed.entry)).unwrap_or(old);
            file.renamed_from = (old != file_name(&new[at])).then(|| old.to_string());
            files.push(file);
        }
        let final_path = |path: &str| {
            let at = draft.placed.files.iter().position(|(_, planned)| planned == path);
            at.map(|at| below[at].to_string())
        };
        let depth = draft.placed.entry.split('/').count();
        draft.game.listed.entry = match (&draft.placed.playlist, final_path(&draft.placed.entry)) {
            (Some(_), _) => below[draft.placed.files.len()].to_string(),
            (None, Some(path)) => path,
            // A folder, which has the name that its files got.
            (None, None) => below[0].split('/').take(depth).collect::<Vec<_>>().join("/"),
        };
        if let Some(starts) = &mut draft.game.listed.starts
            && let Some(path) = final_path(starts)
        {
            *starts = path;
        }
        if self.target.roms.hide_discs {
            let inside = format!("{}/", draft.placed.entry);
            let is_listed = |path: &&str| {
                let kind = split_type(file_name(path)).1;
                let shown = draft.folder.is_some_and(|folder| folder.accepts(kind));
                // The launcher never lists a file below a folder whose name starts with a dot.
                let is_seen = !path.split('/').any(|part| part.starts_with('.'));
                !kind.is_empty() && shown && is_seen && !path.starts_with(&inside)
            };
            let others = draft.placed.files.iter().map(|(_, path)| path.as_str());
            let is_started = |path: &&str| {
                *path == draft.placed.entry || draft.placed.single_discs.iter().any(|d| d == path)
            };
            let others = others.filter(|path| !is_started(path)).filter(is_listed);
            draft.game.hidden = others.filter_map(final_path).collect();
        }
        Ok(None)
    }

    /// The game's files with their positions. Playlists and cue sheets get the new names.
    fn content(
        &self,
        draft: &Draft,
        new: &[String],
        below: &[&str],
        lost: &mut Vec<String>,
    ) -> Result<std::result::Result<Vec<(usize, PlannedFile)>, Reason>> {
        let placed = &draft.placed;
        let names = placed.files.iter().map(|(part, _)| draft.parts[*part].0.as_str());
        let moved: Vec<(&str, &str)> = names.zip(below.iter().copied()).collect();
        let mut own = Vec::new();
        for (at, (part, _)) in placed.files.iter().enumerate() {
            let (name, file) = &draft.parts[*part];
            let Some(file) = file.as_ref().filter(|file| file.status != Status::Missing) else {
                continue;
            };
            let mut planned = self.copy(&new[at], What::Game, file);
            if !placed.locked && lists_files(&file.path) && file.size <= LARGEST_LIST {
                let Ok(bytes) = std::fs::read(self.vault.resolve(&file.path)?) else {
                    self.vault.check_present()?;
                    return Ok(Err(Reason::MissingFile { name: name.clone() }));
                };
                // One that makes no sense goes as it is.
                if let Ok((text, unknown)) = layout::rewrite(&bytes, at, &moved) {
                    lost.extend(unknown);
                    if text != bytes {
                        set_bytes(&mut planned, text);
                    }
                }
            }
            own.push((at, planned));
        }
        if let Some((_, discs)) = &placed.playlist {
            let at = placed.files.len();
            let folder = parent(below[at]);
            let lines =
                placed.files.iter().zip(below).filter(|((part, _), _)| discs.contains(part));
            let lines = lines.map(|(_, path)| layout::relative(folder, path) + "\n");
            let mut file = PlannedFile::new(&new[at], What::Game);
            set_bytes(&mut file, lines.collect::<String>().into_bytes());
            own.push((at, file));
        }
        Ok(Ok(own))
    }

    /// Adds artwork, videos and manuals, named after the games' final names.
    pub fn media(&mut self, drafts: &mut [Draft], files: &mut Vec<PlannedFile>) -> Vec<Rivals> {
        let stem = |draft: &Draft| {
            let listed = &draft.game.listed;
            let stem = split_type(&listed.entry).0.to_lowercase();
            (listed.folder.clone(), stem)
        };
        let mut same_stem: HashMap<(String, String), usize> = HashMap::new();
        for draft in drafts.iter().filter(|draft| draft.game.excluded.is_none()) {
            *same_stem.entry(stem(draft)).or_default() += 1;
        }
        let mut rivals = Vec::new();
        for (index, draft) in drafts.iter_mut().enumerate() {
            if draft.game.excluded.is_some() || draft.game.needed {
                continue;
            }
            let shared = same_stem[&stem(draft)] > 1;
            let choices = draft.choices.iter().map(|choice| (choice, false));
            for (choice, left_out) in
                choices.chain(draft.left_out.iter().map(|choice| (choice, true)))
            {
                let (path, mut others, copies) =
                    paths(self.target, choice, &draft.game.listed, shared);
                others.extend(copies.first().cloned());
                let mut file = self.picture(&path, choice);
                file.game = Some(index);
                file.reason = if left_out {
                    Some(Reason::LeftOut)
                } else if !self.fits(&file) {
                    Some(Reason::TooLarge)
                } else {
                    self.holder(&file).map(|by| Reason::NameTaken { by })
                };
                if file.reason.is_some() {
                    file.state = State::Excluded;
                    files.push(file);
                    continue;
                }
                draft.game.listed.media.push((choice.kind, path));
                if self.take(&file, &draft.game.title) {
                    if !others.is_empty() {
                        rivals.push(Rivals { file: files.len(), paths: others, copies });
                    }
                    files.push(file);
                } else {
                    draft.game.shared.push(file.path);
                }
            }
        }
        rivals
    }

    fn picture(&self, path: &str, choice: &Choice) -> PlannedFile {
        let slot = &self.target.media[choice.slot];
        let mut file = PlannedFile::new(path, What::Media(choice.kind));
        file.size = expected_size(slot, choice);
        let (path, sha256) = (choice.path.clone(), choice.sha256.clone());
        if is_picture(choice.kind) {
            file.made_from = artwork::recipe(&choice.sha256, choice.kind, slot);
            file.source = Source::Picture { path, sha256, kind: choice.kind, slot: choice.slot };
        } else {
            file.made_from = choice.sha256.clone();
            file.source = Source::Vault { path, sha256 };
        }
        file
    }

    /// A file of the vault as it is.
    pub fn copy(&self, path: &str, what: What, stored: &StoredFile) -> PlannedFile {
        let sha256 = stored.sha256.clone().unwrap_or_default();
        PlannedFile {
            size: stored.size,
            made_from: match sha256.is_empty() {
                true => sha256_of(format!("{stored:?}").as_bytes()),
                false => sha256.clone(),
            },
            source: Source::Vault { path: stored.path.clone(), sha256 },
            ..PlannedFile::new(path, what)
        }
    }

    /// The game or app whose other file already has this path.
    fn holder(&self, file: &PlannedFile) -> Option<String> {
        let other_app = self.others.holder(self.there.0, &file.path, &file.made_from);
        if let Some(app) = other_app {
            return Some(app.to_string());
        }
        let key = key(&file.path, self.rules);
        if self.folders.contains(&key) {
            return Some("A folder".into());
        }
        let above = key.match_indices('/').map(|(end, _)| &key[..end]);
        let other = above.chain([key.as_str()]).find_map(|path| {
            let (bytes, title) = self.taken.get(path)?;
            (path != key || *bytes != file.made_from).then_some(title)
        });
        other.cloned()
    }

    /// Notes that the path is in use. False when the very same file is planned already.
    pub fn take(&mut self, file: &PlannedFile, title: &str) -> bool {
        let key = key(&file.path, self.rules);
        for (end, _) in key.match_indices('/') {
            if !self.folders.contains(&key[..end]) {
                self.folders.insert(key[..end].to_string());
            }
        }
        self.taken.insert(key, (file.made_from.clone(), title.to_string())).is_none()
    }
}

impl PlannedFile {
    pub(super) fn new(path: &str, what: What) -> PlannedFile {
        PlannedFile {
            path: path.into(),
            what,
            state: State::New,
            size: 0,
            game: None,
            games: String::new(),
            reason: None,
            renamed_from: None,
            source: Source::Bytes(Vec::new()),
            made_from: sha256_of(b""),
            shown: None,
            old_size: 0,
            planned_as: None,
            replaces: None,
            old_copies: Vec::new(),
        }
    }
}

pub(super) fn set_bytes(file: &mut PlannedFile, bytes: Vec<u8>) {
    file.size = bytes.len() as u64;
    file.made_from = sha256_of(&bytes);
    file.source = Source::Bytes(bytes);
}

fn lists_files(path: &str) -> bool {
    matches!(descriptors::kind_of(path), Some(Kind::M3u | Kind::Cue | Kind::Gdi))
}
