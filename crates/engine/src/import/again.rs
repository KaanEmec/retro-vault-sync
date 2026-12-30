//! What the vault has already: files with the same bytes, and games that came in before.
//! Titles are never compared, because two editions of a game often share one.

use super::arcade::is_arcade;
use super::source::{FoundGame, FoundPart, Source, SourceFile};
use super::stage::Ready;
use crate::catalog::Catalog;
use crate::catalog::edits::Imported;
use crate::catalog::files::StoredFile;
use crate::catalog::questions::{NewQuestion, Proposal};
use crate::catalog::releases::{NewMedia, NewPart, Release, ReleaseKind, Role};
use crate::hash;
use crate::health::MTIME_TOLERANCE;
use crate::progress::Progress;
use crate::vault::Vault;
use crate::{Error, Result};
use formats::model::{Field, Fields, MediaType};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// What a plan needs to know about the vault. It stays true until the vault changes.
#[derive(Debug, Default)]
pub struct Compared {
    pub(super) games: Vec<ComparedGame>,
    /// Artwork, system files and settings whose bytes are in the vault, by their place in the
    /// source.
    pub(super) files: HashSet<PathBuf>,
}

#[derive(Debug, Default, Clone)]
pub(super) struct ComparedGame {
    /// The release that this very entry became.
    pub known: Option<i64>,
    /// Consoles for which the vault has a game with these files.
    pub systems: Vec<String>,
    /// For each of the game's files, whether its bytes are in the vault.
    pub parts: Vec<bool>,
    /// The source says something else than at the last import.
    pub is_changed: bool,
}

impl ComparedGame {
    pub fn is_in_vault(&self, system: Option<&str>) -> bool {
        self.known.is_some()
            || system.is_some_and(|system| self.systems.iter().any(|s| s == system))
    }
}

/// Compares a source with the vault. Files are judged by their size and a few samples, so
/// this is quick. The import itself compares all bytes.
pub fn compare(source: &Source, vault: &Vault, progress: &dyn Progress) -> Result<Compared> {
    let known = known_entries(source, vault)?;
    let mut files = KnownFiles::new(source, vault)?;
    let mut compared = Compared::default();
    let total = source.games.len() as u64;
    for game in &source.games {
        progress.check()?;
        progress.report("compare", compared.games.len() as u64, total, &game.name);
        let before = entry_release(game, &known, &vault.catalog)?;
        let mut found = Vec::new();
        for (part, file) in game.files() {
            let same = before.as_ref().and_then(|release| unchanged(release, part, file));
            found.push(same.or_else(|| files.likely(file).map(|stored| stored.id)));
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
        let is_there = |((part, _), file): ((&FoundPart, _), &Option<i64>)| {
            file.is_some() || (!same.is_empty() && names_files(part))
        };
        let parts = game.files().zip(&found).map(is_there).collect();
        compared.games.push(ComparedGame {
            known: known.map(|release| release.id),
            systems: same.into_iter().map(|release| release.system).collect(),
            parts,
            is_changed,
        });
        for media in &game.media {
            if files.likely(&media.file).is_some() {
                compared.files.insert(media.file.path.clone());
            }
        }
    }
    for loose in &source.loose {
        if files.likely(&loose.file).is_some() {
            compared.files.insert(loose.file.path.clone());
        }
    }
    let system = &source.system;
    let files = system.files.iter().map(|file| (&file.sha256, &file.path));
    let all: Vec<_> =
        files.chain(system.settings.iter().map(|one| (&one.sha256, &one.path))).collect();
    let hashes: Vec<String> = all.iter().map(|(sha256, _)| sha256.to_string()).collect();
    let stored = vault.catalog.files_with_sha256(&hashes)?;
    let known_files = all.iter().filter(|(sha256, _)| stored.contains_key(*sha256));
    compared.files.extend(known_files.map(|(_, path)| path.to_path_buf()));
    Ok(compared)
}

/// Releases by entry key, from earlier imports of the same source.
pub(super) fn known_entries(source: &Source, vault: &Vault) -> Result<HashMap<String, i64>> {
    let root = source.root();
    let sources = vault.catalog.sources()?;
    let before = sources.iter().find(|s| s.product == source.library.product && s.root == root);
    let Some(before) = before else { return Ok(HashMap::new()) };
    let entries = vault.catalog.known_entries(before.id)?;
    Ok(entries.into_iter().filter_map(|(key, release)| Some((key, release?))).collect())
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

/// The file of a part that has the size and time of the last import. It isn't read again.
pub(super) fn unchanged(release: &Release, part: &FoundPart, file: &SourceFile) -> Option<i64> {
    let stored = release.parts.iter().find(|p| p.name == part.name)?.file.as_ref()?;
    let same_time = (stored.mtime - seconds(file.modified)).abs() <= MTIME_TOLERANCE;
    (stored.size == file.size && same_time).then_some(stored.id)
}

fn seconds(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_secs() as i64,
        Err(before) => -(before.duration().as_secs() as i64),
    }
}

/// Whether the entry still leads to the same game. More parts are fine, other bytes are not:
/// then it is another game, and the old one stays. `files` belong to `game.files()`.
pub(super) fn continues(release: &Release, game: &FoundGame, files: &[Option<i64>]) -> bool {
    let mut same = 0;
    for ((part, _), found) in game.files().zip(files) {
        let stored = release.parts.iter().find(|p| p.name == part.name);
        match stored.and_then(|part| part.file.as_ref()) {
            Some(stored) if Some(stored.id) == *found => same += 1,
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
    files: &[Option<i64>],
    catalog: &Catalog,
) -> Result<Vec<Release>> {
    let content = || game.files().zip(files).filter(|((part, _), _)| !names_files(part));
    let ids: HashSet<i64> = match content().next() {
        Some(_) => content().filter_map(|(_, file)| *file).collect(),
        None => files.iter().flatten().copied().collect(),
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
        let by_entry = is_small || is_arcade(&release.system) || game.kind != ReleaseKind::Game;
        let same_entry = || {
            let theirs = release.entry()?;
            let ((ours, _), file) = entry.as_ref()?;
            let same_file = theirs.file.as_ref().map(|f| f.id) == **file;
            Some(same_file && theirs.name.eq_ignore_ascii_case(&ours.name))
        };
        !by_entry || same_entry().unwrap_or(false)
    };
    Ok(catalog.releases(&complete)?.into_iter().filter(fits).collect())
}

/// Files of the vault that could have the bytes of a file in the source.
pub(super) struct KnownFiles<'a> {
    vault: &'a Vault,
    by_size: HashMap<u64, Vec<Candidate>>,
}

struct Candidate {
    file: StoredFile,
    /// Taken on first use. `None` also when the file is gone: it can't stand for another one.
    sample: Option<Sample>,
    is_sampled: bool,
}

type Sample = [u8; 32];

impl<'a> KnownFiles<'a> {
    pub fn new(source: &Source, vault: &'a Vault) -> Result<KnownFiles<'a>> {
        let parts = source.games.iter().flat_map(FoundGame::files).map(|(_, file)| file.size);
        let media = source.games.iter().flat_map(|game| &game.media).map(|m| m.file.size);
        let loose = source.loose.iter().map(|loose| loose.file.size);
        let sizes: HashSet<u64> = parts.chain(media).chain(loose).collect();
        let mut files = KnownFiles { vault, by_size: HashMap::new() };
        files.add(vault.catalog.files_with_sizes(&Vec::from_iter(sizes))?);
        Ok(files)
    }

    pub fn add(&mut self, files: Vec<StoredFile>) {
        for file in files {
            let candidate = Candidate { file, sample: None, is_sampled: false };
            self.by_size.entry(candidate.file.size).or_default().push(candidate);
        }
    }

    /// A file with the same size and the same samples.
    pub fn likely(&mut self, file: &SourceFile) -> Option<&StoredFile> {
        let candidates = self.by_size.get_mut(&file.size)?;
        let wanted = sample(&file.path, file.size).ok()?;
        for candidate in candidates.iter_mut().filter(|candidate| !candidate.is_sampled) {
            let path = self.vault.root().join(&candidate.file.path);
            candidate.sample = sample(&path, file.size).ok();
            candidate.is_sampled = true;
        }
        candidates.iter().find(|c| c.sample == Some(wanted)).map(|c| &c.file)
    }

    /// A file with the same bytes.
    pub fn same(&mut self, file: &SourceFile, progress: &dyn Progress) -> Result<Option<i64>> {
        let Some(likely) = self.likely(file) else { return Ok(None) };
        match hash::sha256(&file.path, progress) {
            Ok(sha256) => Ok((likely.sha256 == Some(sha256)).then_some(likely.id)),
            Err(Error::Cancelled) => Err(Error::Cancelled),
            // Copying it says what is wrong.
            Err(_) => Ok(None),
        }
    }
}

/// Whether a copy that isn't in the catalog yet could have the bytes of this file.
pub(super) fn is_among(file: &SourceFile, copies: &[&Ready]) -> bool {
    let mut same_size = copies.iter().filter(|copy| copy.file.size == file.size).peekable();
    if same_size.peek().is_none() {
        return false;
    }
    let wanted = sample(&file.path, file.size).ok();
    wanted.is_some() && same_size.any(|copy| sample(&copy.temp, file.size).ok() == wanted)
}

/// Start, middle and end of a file. Headers and checksums make these differ between games.
fn sample(path: &Path, size: u64) -> std::io::Result<Sample> {
    const LEN: u64 = 16 * 1024;
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut data = Vec::new();
    for start in [0, size / 2, size.saturating_sub(LEN)] {
        file.seek(SeekFrom::Start(start))?;
        data.clear();
        (&mut file).take(LEN).read_to_end(&mut data)?;
        hasher.update(&data);
    }
    Ok(hasher.finalize().into())
}

/// A game of the source with its files in the vault.
pub(super) struct Incoming {
    pub source: i64,
    pub fields: Fields,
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

    let source = Some(incoming.source);
    let mut asked = 0;
    let details = Imported { source, values: incoming.fields.clone(), raw: Fields::new() };
    for conflict in catalog.merge_fields(release.id, &details)? {
        if is_counter(conflict.field) {
            continue;
        }
        asked += usize::from(catalog.ask(&NewQuestion {
            group: format!("field:{}", conflict.field),
            subject: format!("field:{}:{}:{}", release.id, conflict.field, conflict.incoming),
            release: Some(release.id),
            proposal: Proposal::Field {
                field: conflict.field,
                value: conflict.incoming,
                raw: None,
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
            asked +=
                usize::from(ask_media(catalog, media.file, media.kind, Some(release.id), source)?);
        } else {
            catalog.add_media(release.id, media)?;
        }
    }
    Ok(asked)
}

/// Asks whether a picture belongs to a game. The same picture is asked about once, whatever
/// the answer was. Returns whether the question is new.
pub(super) fn ask_media(
    catalog: &Catalog,
    file: i64,
    kind: MediaType,
    release: Option<i64>,
    source: Option<i64>,
) -> Result<bool> {
    // The id stands for the bytes: the vault keeps each content once.
    let (group, subject) = match release {
        Some(release) => (format!("media:{kind}"), format!("media:{release}:{kind}:{file}")),
        None => ("unmatched-media".to_string(), format!("unmatched-media:{file}")),
    };
    catalog.ask(&NewQuestion {
        group,
        subject,
        release,
        proposal: Proposal::Media { file, media: kind, source },
    })
}

/// These go up by playing. A lower or higher number is nothing to ask about.
fn is_counter(field: Field) -> bool {
    matches!(field, Field::PlayCount | Field::PlayTime | Field::LastPlayed)
}
