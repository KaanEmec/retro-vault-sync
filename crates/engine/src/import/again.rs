//! What the vault has already of a source: games that came in before, and what is new to them.
//! Titles are never compared, because two editions of a game often share one.

use super::known::{Held, KnownFiles};
use super::match_certainty::title_of;
use super::source::{FoundGame, FoundPart, Source, SourceFile};
use crate::Result;
use crate::catalog::Catalog;
use crate::catalog::edits::Imported;
use crate::catalog::files::Status;
use crate::catalog::questions::{NewQuestion, Proposal, UNMATCHED};
use crate::catalog::releases::{NewMedia, NewPart, Release, ReleaseKind, Role};
use crate::catalog::sources;
use crate::export::own::OwnCard;
use crate::progress::Progress;
use crate::vault::Vault;
use formats::arcade::has_sets;
use formats::model::{Field, MediaType};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// What a plan needs to know about the vault. It stays true until the vault changes.
#[derive(Debug, Default)]
pub struct Compared {
    pub(super) games: Vec<ComparedGame>,
    /// Artwork, system files and settings whose bytes are in the vault, by their place in the
    /// source. Also pictures that the app itself made from one in the vault.
    pub(super) files: HashSet<PathBuf>,
    /// Files of the source whose copy in the vault is missing or changed, with its place in
    /// the vault. An import puts them back.
    pub(super) lost: HashMap<PathBuf, String>,
}

#[derive(Debug, Default, Clone)]
pub(super) struct ComparedGame {
    /// The release that this very entry became.
    pub known: Option<i64>,
    /// Consoles for which the vault has a game with these files.
    pub systems: Vec<String>,
    /// For each of the game's files, whether its bytes are in the vault and in order.
    pub parts: Vec<bool>,
    /// The source says something else than at the last import.
    pub is_changed: bool,
    /// Consoles for which the vault has a game with the same title, whatever its files.
    pub same_title: Vec<String>,
}

impl ComparedGame {
    pub fn is_in_vault(&self, system: Option<&str>) -> bool {
        self.known.is_some()
            || system.is_some_and(|system| self.systems.iter().any(|s| s == system))
    }

    /// The vault has a game of this system with the same title but other files: it may be
    /// one of them, which only Check matches can tell.
    pub fn looks_familiar(&self, system: Option<&str>) -> bool {
        !self.is_in_vault(system)
            && system.is_some_and(|system| self.same_title.iter().any(|s| s == system))
    }
}

/// Compares a source with the vault. Files are judged by their size and a few samples, so
/// this is quick. The import itself compares all bytes of files that came from elsewhere.
pub fn compare(source: &Source, vault: &Vault, progress: &dyn Progress) -> Result<Compared> {
    let own = own_card(source)?;
    compare_with(source, vault, &mut KnownFiles::new(source, vault)?, own.as_ref(), progress)
}

/// Set when the app has exported to the source.
pub(super) fn own_card(source: &Source) -> Result<Option<OwnCard>> {
    let root = source.root();
    let games = source.games.iter().flat_map(|game| {
        game.files().map(|(_, file)| file).chain(game.media.iter().map(|media| &media.file))
    });
    let files = games.chain(source.loose.iter().map(|loose| &loose.file));
    let mut folders: BTreeSet<&Path> = files.filter_map(|file| file.path.parent()).collect();
    folders.insert(Path::new(&root));
    OwnCard::find(&folders, &source.library.product)
}

pub(super) fn compare_with(
    source: &Source,
    vault: &Vault,
    files: &mut KnownFiles,
    own: Option<&OwnCard>,
    progress: &dyn Progress,
) -> Result<Compared> {
    // Without its drive every file would look lost.
    vault.check_present()?;
    let known = known_entries(source, vault)?;
    let mut titles: HashMap<String, Vec<String>> = HashMap::new();
    for (_, system, name) in vault.catalog.game_names()? {
        // Arcade sets are known by their names and their files, as in `Matcher`.
        if !has_sets(&system) {
            let systems = titles.entry(title_of(&name)).or_default();
            if !systems.contains(&system) {
                systems.push(system);
            }
        }
    }
    let mut compared = Compared::default();
    let total = source.games.len() as u64;
    for (index, game) in source.games.iter().enumerate() {
        progress.check()?;
        progress.report("compare", index as u64, total, &game.name);
        let before = entry_release(game, &known, &vault.catalog)?;
        let mut found = Vec::new();
        for (part, file) in game.files() {
            let last = before.as_ref().and_then(|release| file_of(release, part));
            let held = files.likely(file, last, progress)?;
            compared.note_lost(file, held.as_ref());
            found.push(held);
        }
        let known = before.filter(|release| continues(release, game, &found));
        let is_changed = match &known {
            Some(release) => {
                let records = vault.catalog.records(release.id)?;
                game.entries.iter().any(|entry| !records.iter().any(|(_, old)| old == entry))
            }
            None => false,
        };
        let same = releases_with(game, &found, &vault.catalog)?;
        if let Some(own) = own {
            let loose = source.loose.iter().filter(|loose| loose.game == Some(index));
            let loose = loose.map(|loose| &loose.file.path);
            for picture in game.media.iter().map(|media| &media.file.path).chain(loose) {
                if known.iter().chain(&same).any(|release| own.is_copy(picture, release)) {
                    compared.files.insert(picture.clone());
                }
            }
        }
        let is_there = |((part, _), held): ((&FoundPart, _), &Option<Held>)| match held {
            Some(held) => !held.is_lost,
            None => !same.is_empty() && names_files(part),
        };
        let parts = game.files().zip(&found).map(is_there).collect();
        compared.games.push(ComparedGame {
            known: known.map(|release| release.id),
            systems: same.into_iter().map(|release| release.system).collect(),
            parts,
            is_changed,
            same_title: titles.get(&title_of(&game.name)).cloned().unwrap_or_default(),
        });
        for media in &game.media {
            compared.note(&media.file, files.likely(&media.file, None, progress)?);
        }
    }
    for loose in &source.loose {
        compared.note(&loose.file, files.likely(&loose.file, None, progress)?);
    }
    let system = &source.system;
    let files = system.files.iter().map(|file| (&file.sha256, &file.path));
    let all: Vec<_> =
        files.chain(system.settings.iter().map(|one| (&one.sha256, &one.path))).collect();
    let hashes: Vec<String> = all.iter().map(|(sha256, _)| sha256.to_string()).collect();
    let stored = vault.catalog.files_with_sha256(&hashes)?;
    for (sha256, path) in all {
        // `system_files::add` stores the bytes of a changed file once more, as a new file.
        let Some(file) = stored.get(sha256).filter(|file| file.status != Status::Changed) else {
            continue;
        };
        if vault.resolve(&file.path).is_ok_and(|path| path.is_file()) {
            compared.files.insert(path.clone());
        } else {
            compared.lost.insert(path.clone(), file.path.clone());
        }
    }
    Ok(compared)
}

impl Compared {
    fn note(&mut self, file: &SourceFile, held: Option<Held>) {
        if held.as_ref().is_some_and(|held| !held.is_lost) {
            self.files.insert(file.path.clone());
        }
        self.note_lost(file, held.as_ref());
    }

    fn note_lost(&mut self, file: &SourceFile, held: Option<&Held>) {
        if let Some(held) = held.filter(|held| held.is_lost) {
            self.lost.insert(file.path.clone(), held.path.clone());
        }
    }
}

/// Releases by entry key, from earlier imports of the same source.
pub(super) fn known_entries(source: &Source, vault: &Vault) -> Result<HashMap<String, i64>> {
    let Some(before) = same_source(source, vault)? else { return Ok(HashMap::new()) };
    let entries = vault.catalog.known_entries(before)?;
    Ok(entries.into_iter().filter_map(|(key, release)| Some((key, release?))).collect())
}

/// The id of the source in the catalog, once it was imported.
pub(super) fn same_source(source: &Source, vault: &Vault) -> Result<Option<i64>> {
    let (product, root) = (&source.library.product, source.root());
    let is_same = |s: &sources::Source| {
        s.product == *product && s.volume.id == source.volume.id && s.root == root
    };
    Ok(vault.catalog.sources()?.into_iter().find(is_same).map(|s| s.id))
}

pub(super) fn entry_release(
    game: &FoundGame,
    known: &HashMap<String, i64>,
    catalog: &Catalog,
) -> Result<Option<Release>> {
    match known.get(game.key()) {
        Some(&id) => Ok(catalog.releases(&[id])?.pop()),
        None => Ok(None),
    }
}

/// The file that a part had after the last import.
pub(super) fn file_of(release: &Release, part: &FoundPart) -> Option<i64> {
    Some(release.parts.iter().find(|p| p.name == part.name)?.file.as_ref()?.id)
}

/// Whether the entry still leads to the same game. More parts are fine, other bytes are not:
/// then it is another game, and the old one stays. `files` belong to `game.files()`.
pub(super) fn continues(release: &Release, game: &FoundGame, files: &[Option<Held>]) -> bool {
    let mut same = 0;
    for ((part, _), found) in game.files().zip(files) {
        let stored = release.parts.iter().find(|p| p.name == part.name);
        match stored.and_then(|part| part.file.as_ref()) {
            Some(stored) if found.as_ref().is_some_and(|f| f.id == stored.id) => same += 1,
            Some(_) => return false,
            None => {}
        }
    }
    same > 0
}

/// Playlists and cue sheets. An export writes other paths into them, so on a card they have
/// other bytes than in the vault.
pub(super) fn names_files(part: &FoundPart) -> bool {
    matches!(part.role, Role::Playlist | Role::Descriptor)
}

/// Releases that hold all files of the game, wherever they came from.
pub(super) fn releases_with(
    game: &FoundGame,
    files: &[Option<Held>],
    catalog: &Catalog,
) -> Result<Vec<Release>> {
    let content = || game.files().zip(files).filter(|((part, _), _)| !names_files(part));
    let ids: HashSet<i64> = match content().next() {
        Some(_) => content().filter_map(|(_, file)| Some(file.as_ref()?.id)).collect(),
        None => files.iter().flatten().map(|file| file.id).collect(),
    };
    if ids.is_empty() || content().any(|(_, file)| file.is_none()) {
        return Ok(Vec::new());
    }
    let mut counts: HashMap<i64, usize> = HashMap::new();
    for (_, release) in catalog.releases_with_files(&Vec::from_iter(ids.iter().copied()))? {
        *counts.entry(release).or_default() += 1;
    }
    let mut complete: Vec<i64> =
        counts.into_iter().filter(|(_, count)| *count == ids.len()).map(|(id, _)| id).collect();
    complete.sort_unstable();
    let entry = game.files().zip(files).find(|((part, _), _)| part.is_entry);
    // Small files, such as pointers, often have the same bytes. There the name counts too.
    let is_small = game.files().map(|(_, file)| file.size).sum::<u64>() < 4096
        && !entry.is_some_and(|((part, _), _)| names_files(part));
    let fits = |release: &Release| {
        // An arcade game holds the archives of others, so it is the started one that counts.
        let by_entry = is_small || has_sets(&release.system) || game.kind != ReleaseKind::Game;
        let same_entry = || {
            let theirs = release.entry()?;
            let ((ours, _), file) = entry.as_ref()?;
            let same_file = theirs.file.as_ref().map(|f| f.id) == file.as_ref().map(|f| f.id);
            Some(same_file && theirs.name.eq_ignore_ascii_case(&ours.name))
        };
        !by_entry || same_entry().unwrap_or(false)
    };
    Ok(catalog.releases(&complete)?.into_iter().filter(fits).collect())
}

/// A game of the source with its files in the vault.
pub(super) struct Incoming {
    pub details: Imported,
    /// From a game that the person accepted as another edition of this one. Its details only
    /// fill gaps, even those of its own source.
    pub is_other_edition: bool,
    pub parts: Vec<NewPart>,
    pub media: Vec<NewMedia>,
}

/// Brings what is new to a game that the vault has. Whatever would replace something
/// becomes a question. Returns how many were asked.
pub(super) fn bring_up_to_date(
    catalog: &Catalog,
    release: &Release,
    incoming: &Incoming,
) -> Result<usize> {
    let mut added = Vec::new();
    for part in &incoming.parts {
        match (release.parts.iter().find(|p| p.name == part.name), part.file) {
            (None, _) => added.push(part.clone()),
            (Some(known), Some(file)) if known.file.is_none() => {
                catalog.set_part_file(release.id, &part.name, file)?;
            }
            _ => {}
        }
    }
    // Another source may give the parts other names. The files are all there already.
    let has = |file| release.parts.iter().any(|p| p.file.as_ref().map(|f| f.id) == Some(file));
    added.retain(|part| part.file.is_some_and(|file| !has(file)));
    if !added.is_empty() {
        catalog.add_parts(release.id, &added)?;
    }

    let source = incoming.details.source;
    let mut details = incoming.details.clone();
    let mut conflicts = Vec::new();
    if incoming.is_other_edition {
        for (field, value) in std::mem::take(&mut details.values) {
            let current = catalog.field(release.id, field)?;
            match current.shown() {
                None if !current.is_personal() => {
                    details.values.insert(field, value);
                }
                Some(shown) if shown == value => {}
                _ => conflicts.push((field, value)),
            }
        }
    }
    let merged = catalog.merge_fields(release.id, &details)?;
    conflicts.extend(merged.into_iter().map(|conflict| (conflict.field, conflict.incoming)));
    let mut asked = 0;
    for (field, value) in conflicts {
        if is_counter(field) {
            continue;
        }
        asked += usize::from(catalog.ask(&NewQuestion {
            group: format!("field:{field}"),
            subject: format!("field:{}:{field}:{value}", release.id),
            release: Some(release.id),
            proposal: Proposal::Field {
                field,
                value,
                raw: incoming.details.raw.get(&field).cloned(),
                source,
            },
        })?);
    }
    // Several new pictures of a kind the game had none of all come in.
    let had: HashSet<MediaType> = release.media.iter().map(|media| media.kind).collect();
    for media in &incoming.media {
        let is_linked =
            release.media.iter().any(|m| m.file.id == media.file && m.kind == media.kind);
        if is_linked {
            continue;
        }
        if had.contains(&media.kind) {
            asked += usize::from(ask_media(catalog, media.clone(), Some(release.id))?);
        } else {
            catalog.add_media(release.id, media)?;
        }
    }
    Ok(asked)
}

/// Asks whether a picture belongs to a game. The same picture is asked about once, whatever
/// the answer was. Returns whether the question is new.
pub(super) fn ask_media(catalog: &Catalog, media: NewMedia, release: Option<i64>) -> Result<bool> {
    // The id stands for the bytes: the vault keeps each content once.
    let NewMedia { file, kind, .. } = media;
    let (group, subject) = match release {
        Some(release) => (format!("media:{kind}"), format!("media:{release}:{kind}:{file}")),
        None => (UNMATCHED.to_string(), format!("{UNMATCHED}:{file}")),
    };
    catalog.ask(&NewQuestion { group, subject, release, proposal: Proposal::Media(media) })
}

/// These go up by playing. A lower or higher number is nothing to ask about.
fn is_counter(field: Field) -> bool {
    matches!(field, Field::PlayCount | Field::PlayTime | Field::LastPlayed)
}
