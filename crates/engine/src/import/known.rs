//! Files of the vault with the same bytes as those of a source, found without reading more than
//! needed.

use super::source::{FoundGame, Source, SourceFile};
use super::stage::Ready;
use crate::catalog::files::{Status, StoredFile};
use crate::hash;
use crate::health::{MTIME_TOLERANCE, seconds};
use crate::progress::Progress;
use crate::vault::Vault;
use crate::{Error, Result};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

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
