//! What the vault has already: files with the same bytes, and games that came in before.
//! Titles are never compared, because two editions of a game often share one.

use super::source::{FoundGame, FoundPart, Source, SourceFile};
use super::stage::Ready;
use crate::catalog::Catalog;
use crate::catalog::edits::Imported;
use crate::catalog::files::{Status, StoredFile};
use crate::catalog::questions::{NewQuestion, Proposal};
use crate::catalog::releases::{NewMedia, NewPart, Release, ReleaseKind, Role};
use crate::export::own::OwnCard;
use crate::hash;
use crate::health::MTIME_TOLERANCE;
use crate::progress::Progress;
use crate::vault::Vault;
use crate::{Error, Result};
use formats::arcade::has_sets;
use formats::model::{Field, MediaType};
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
}

impl ComparedGame {
    pub fn is_in_vault(&self, system: Option<&str>) -> bool {
        self.known.is_some()
            || system.is_some_and(|system| self.systems.iter().any(|s| s == system))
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
    OwnCard::find(Path::new(&source.root()), &source.library.product)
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

/// The file that a part had after the last import.
pub(super) fn file_of(release: &Release, part: &FoundPart) -> Option<i64> {
    Some(release.parts.iter().find(|p| p.name == part.name)?.file.as_ref()?.id)
}

fn seconds(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_secs() as i64,
        Err(before) => -(before.duration().as_secs() as i64),
    }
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

/// Files of the vault that could have the bytes of a file in the source.
pub(super) struct KnownFiles<'a> {
    vault: &'a Vault,
    by_size: HashMap<u64, Vec<Candidate>>,
}

struct Candidate {
    file: StoredFile,
    /// Taken on first use. `None` also when the file is lost: missing, or no longer as the
    /// catalog knows it.
    sample: Option<Sample>,
    is_sampled: bool,
}

/// A file of the vault that has, or should have, the bytes of one in the source.
#[derive(Debug)]
pub(super) struct Held {
    pub id: i64,
    pub path: String,
    /// The bytes must be put back.
    pub is_lost: bool,
}

impl Candidate {
    fn held(&self, is_lost: bool) -> Held {
        Held { id: self.file.id, path: self.file.path.clone(), is_lost }
    }

    fn has_time_of(&self, file: &SourceFile) -> bool {
        (self.file.mtime - seconds(file.modified)).abs() <= MTIME_TOLERANCE
    }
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

    /// Adds files, or looks at them anew.
    pub fn add(&mut self, files: Vec<StoredFile>) {
        for file in files {
            let candidates = self.by_size.entry(file.size).or_default();
            candidates.retain(|known| known.file.id != file.id);
            candidates.push(Candidate { file, sample: None, is_sampled: false });
        }
    }

    /// The sample of a file, and everything of its size in the vault.
    fn candidates(&mut self, file: &SourceFile) -> Option<(Sample, &[Candidate])> {
        let candidates = self.by_size.get_mut(&file.size)?;
        // Copying a file that can't be read says what is wrong.
        let wanted = sample(&file.path, file.size).ok()?;
        for candidate in candidates.iter_mut().filter(|candidate| !candidate.is_sampled) {
            candidate.sample = sample_of_stored(self.vault, &candidate.file);
            candidate.is_sampled = true;
        }
        Some((wanted, candidates))
    }

    /// The file with the same size and samples, for a plan. `last` is what the same part was
    /// at the last import.
    pub fn likely(
        &mut self,
        file: &SourceFile,
        last: Option<i64>,
        progress: &dyn Progress,
    ) -> Result<Option<Held>> {
        let Some((wanted, candidates)) = self.candidates(file) else { return Ok(None) };
        let is_last = |c: &Candidate| Some(c.file.id) == last;
        let same = candidates.iter().filter(|c| c.sample == Some(wanted));
        if let Some(found) = same.max_by_key(|c| is_last(c)) {
            return Ok(Some(found.held(false)));
        }
        let lost = candidates.iter().find(|c| is_last(c) && c.sample.is_none());
        if let Some(lost) = lost.filter(|lost| lost.has_time_of(file)) {
            return Ok(Some(lost.held(true)));
        }
        self.same(file, last, progress)
    }

    /// The file with the same bytes. `last` is what the same part was at the last import.
    ///
    /// A part that still has the size, the time and the samples of the last import isn't read
    /// as a whole, or adding a library of 100,000 known games again would take hours. Without
    /// the samples it wouldn't be safe: a card that was filled anew can have another game with
    /// the same name, size and time, and the identity of the card says nothing about that. The
    /// samples are 48 KB at most. They can only miss a change in the middle of a larger file by
    /// a tool that also sets the old time again.
    pub fn same(
        &mut self,
        file: &SourceFile,
        last: Option<i64>,
        progress: &dyn Progress,
    ) -> Result<Option<Held>> {
        let Some((wanted, candidates)) = self.candidates(file) else { return Ok(None) };
        let is_last = |c: &Candidate| Some(c.file.id) == last;
        let same = |c: &Candidate| c.sample == Some(wanted);
        if let Some(found) =
            candidates.iter().find(|c| is_last(c) && same(c) && c.has_time_of(file))
        {
            return Ok(Some(found.held(false)));
        }
        // The last one counts whatever its samples are: it may have been damaged in the vault.
        if !candidates.iter().any(|c| same(c) || c.sample.is_none() || is_last(c)) {
            return Ok(None);
        }
        let sha256 = match hash::sha256(&file.path, progress) {
            Ok(sha256) => Some(sha256),
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(_) => return Ok(None),
        };
        // The bytes can be there twice, and one of the two can be lost.
        let equal = candidates.iter().filter(|c| c.file.sha256 == sha256);
        Ok(equal.max_by_key(|c| (is_last(c), same(c))).map(|c| c.held(!same(c))))
    }
}

/// `None` for a file that isn't there as the catalog knows it.
fn sample_of_stored(vault: &Vault, file: &StoredFile) -> Option<Sample> {
    if matches!(file.status, Status::Missing | Status::Changed) {
        return None;
    }
    let path = vault.resolve(&file.path).ok()?;
    let is_whole = std::fs::metadata(&path).is_ok_and(|about| about.len() == file.size);
    if is_whole { sample(&path, file.size).ok() } else { None }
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

/// Start, middle and end of a file, or all of a small one. Headers and checksums make these
/// differ between games.
fn sample(path: &Path, size: u64) -> std::io::Result<Sample> {
    const LEN: u64 = 16 * 1024;
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut data = Vec::new();
    let starts = if size <= 3 * LEN { [0, LEN, 2 * LEN] } else { [0, size / 2, size - LEN] };
    for start in starts {
        file.seek(SeekFrom::Start(start))?;
        data.clear();
        (&mut file).take(LEN).read_to_end(&mut data)?;
        hasher.update(&data);
    }
    Ok(hasher.finalize().into())
}

/// A game of the source with its files in the vault.
pub(super) struct Incoming {
    pub details: Imported,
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
    let mut asked = 0;
    for conflict in catalog.merge_fields(release.id, &incoming.details)? {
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
                raw: incoming.details.raw.get(&conflict.field).cloned(),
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
