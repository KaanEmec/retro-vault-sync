//! How sure it is that a game of a source is a game of the vault with the same title, when the
//! import didn't find its file in the vault. The checksums decide first, then the game
//! database. A name alone never makes a match right, and two systems never share a game.

use super::again::{Compared, looks_of, own_card};
use super::enrich::{Had, Look, had_for};
use super::plan::Choices;
use super::recognise::forms;
use super::source::{FoundGame, Source};
use crate::catalog::Catalog;
use crate::catalog::files::FileHash;
use crate::catalog::releases::{Release, ReleaseKind, Role};
use crate::group::discs::is_descriptor;
use crate::hash::RAW;
use crate::identify::types;
use crate::progress::Progress;
use crate::reference::{Fingerprint, Match, Reference};
use crate::vault::Vault;
use crate::{Error, Result, hash};
use formats::arcade::has_sets;
use formats::model::{Field, MediaType, SourceEntry};
use formats::names::{self, title_key};
use formats::paths::{file_name, file_stem};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;

/// One of the two games, as far as comparing them goes.
#[derive(Debug, Clone, Default)]
pub struct Side {
    pub system: String,
    /// The name of the file that is started, such as `Star Hopper (Europe).sfc`.
    pub name: String,
    /// The checksums of its game file in every form, or those that its list holds.
    pub prints: Vec<Fingerprint>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// The checksums are equal.
    SameFile,
    /// The game database knows both files as one game. The regions are those it names.
    AnotherEdition { ours: Option<String>, theirs: Option<String> },
    /// The game database doesn't know both files. When it knows both, but from two lists,
    /// `ours` and `theirs` of the suggestion name them: it can't compare those.
    CantTell(Likeness),
    /// The game database knows both files as two games that only share a name.
    DifferentGame,
    /// Never the same game, whatever the name. It is shown so that nobody wonders.
    OtherSystem { ours: String, theirs: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Likeness {
    /// The whole name is the same, and it names a region. Case and spaces don't count.
    FullName,
    /// The title is the same, and the region or another tag isn't, or there is none.
    TitleOnly,
}

/// What speaks for a match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fact {
    Title,
    Region,
    /// The whole file name, every tag included. Case and spaces don't count.
    Name,
    Size,
}

impl Verdict {
    /// Whether the person may say that both are the same game.
    pub fn may_be_accepted(&self) -> bool {
        matches!(self, Verdict::AnotherEdition { .. } | Verdict::CantTell(_))
    }

    /// Whether Accept all takes it together with the others of its system. A match by the
    /// title alone is answered one by one.
    pub fn is_in_accept_all(&self) -> bool {
        matches!(self, Verdict::AnotherEdition { .. } | Verdict::CantTell(Likeness::FullName))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    /// The game in the vault.
    pub release: i64,
    pub verdict: Verdict,
    /// What the game database says about the file in the vault, and about the other one.
    pub ours: Option<Match>,
    pub theirs: Option<Match>,
    pub agrees: Vec<Fact>,
}

/// Whether another edition of a game may give this detail. All its media may come, and its
/// description. Title, region, language, release date and the rest belong to that edition.
pub fn takes_from_another_edition(field: Field) -> bool {
    field == Field::Description
}

/// The games of a vault by the title in the names of their files. Made once for all the games
/// of a source.
pub struct Matcher<'a> {
    catalog: &'a Catalog,
    reference: &'a Reference,
    /// Games and their systems.
    by_title: HashMap<String, Vec<(i64, String)>>,
    /// Games that the person called "Not the same" as some file.
    answered: HashSet<i64>,
}

impl<'a> Matcher<'a> {
    pub fn new(catalog: &'a Catalog, reference: &'a Reference) -> Result<Matcher<'a>> {
        let mut by_title: HashMap<String, Vec<(i64, String)>> = HashMap::new();
        for (release, system, name) in catalog.game_names()? {
            // Arcade sets are known by their names and their files, which the import compares.
            if !has_sets(&system) {
                by_title.entry(title_of(&name)).or_default().push((release, system));
            }
        }
        let answered = catalog.not_same_releases()?;
        Ok(Matcher { catalog, reference, by_title, answered })
    }

    /// The systems for which the vault has a game with the title of this one that the person
    /// didn't call "Not the same". The file is read only when one of them was answered so.
    pub(super) fn same_title(
        &self,
        found: &FoundGame,
        progress: &dyn Progress,
    ) -> Result<Vec<String>> {
        let Some(releases) = self.by_title.get(&title_of(&found.name)) else {
            return Ok(Vec::new());
        };
        let mut systems: Vec<String> = Vec::new();
        let mut identity: Option<Option<Vec<String>>> = None;
        for (release, system) in releases {
            if self.answered.contains(release) {
                if identity.is_none() {
                    let side = self.side_of_found(found, system, progress)?;
                    identity = Some(side.map(|side| side.identity()));
                }
                if let Some(Some(other)) = &identity
                    && self.catalog.is_not_same(*release, other)?
                {
                    continue;
                }
            }
            if !systems.contains(system) {
                systems.push(system.clone());
            }
        }
        Ok(systems)
    }

    /// A game of the source as a comparison sees it. `None` when it isn't imported, when the
    /// vault has no game with its title, then its file isn't read, or when the vault has its
    /// file already. A file is only read.
    pub fn side(
        &self,
        source: &Source,
        game: usize,
        choices: &Choices,
        progress: &dyn Progress,
    ) -> Result<Option<Side>> {
        let Some(found) = source.games.get(game) else { return Ok(None) };
        // A game that only comes along is an arcade set, which is never compared by name.
        if choices.picked.as_ref().is_some_and(|picked| !picked.contains(found.key())) {
            return Ok(None);
        }
        match choices.of(&source.groups[found.group]) {
            (true, Some(system)) => self.side_of_found(found, system, progress),
            _ => Ok(None),
        }
    }

    pub(super) fn side_of_found(
        &self,
        found: &FoundGame,
        system: &str,
        progress: &dyn Progress,
    ) -> Result<Option<Side>> {
        if has_sets(system) || !self.by_title.contains_key(&title_of(&found.name)) {
            return Ok(None);
        }
        let files = found.parts.iter().filter(|part| is_content(part.role));
        let files = files.filter_map(|part| Some((part.file.as_ref()?, part.scanned.as_ref()?)));
        let prints = match files.max_by_key(|(file, _)| file.size) {
            Some((file, scanned)) => match hash::full(&file.path, scanned, progress) {
                Ok(hashes) => {
                    let sha256 = hashes.iter().find(|h| h.scope == RAW && h.algo == "sha256");
                    let sha256: Vec<String> = sha256.map(|h| h.value.clone()).into_iter().collect();
                    if !self.catalog.files_with_sha256(&sha256)?.is_empty() {
                        return Ok(None);
                    }
                    prints(&hashes)
                }
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                // Without checksums it is a match by name.
                Err(_) => Vec::new(),
            },
            None => listed(&found.entries),
        };
        Ok(Some(Side { system: system.into(), name: found.name.clone(), prints }))
    }

    /// The games of the vault that this one may be, with how sure each is. Those of another
    /// system are among them, to say why they aren't. Pairs that the person called "Not the
    /// same" are left out.
    pub fn suggest(&self, theirs: &Side) -> Result<Vec<Suggestion>> {
        let Some(releases) = self.by_title.get(&title_of(&theirs.name)) else {
            return Ok(Vec::new());
        };
        let ids: Vec<i64> = releases.iter().map(|(release, _)| *release).collect();
        let other = theirs.identity();
        let mut suggestions = Vec::new();
        for game in self.catalog.releases(&ids)? {
            if !self.catalog.is_not_same(game.id, &other)? {
                suggestions.push(self.judge(&game, theirs)?);
            }
        }
        Ok(suggestions)
    }

    /// Remembers that the game of the vault and the other file are not the same, so that the
    /// two are never suggested again.
    pub fn not_the_same(&self, release: i64, theirs: &Side) -> Result<()> {
        self.catalog.set_not_same(release, &theirs.identity())
    }

    fn judge(&self, game: &Release, theirs: &Side) -> Result<Suggestion> {
        let ours = side_of(self.catalog, game)?;
        let (a, b) = (names::parse(&ours.name, false), names::parse(&theirs.name, false));
        let is_same_name = whole(&ours.name) == whole(&theirs.name);
        // The parser knows `(Japan)`, not `(japan)`, so one region is enough in one name.
        let names_region = !a.regions.is_empty() || !b.regions.is_empty();
        let is_same_region = names_region && (is_same_name || a.regions == b.regions);
        let sizes = |side: &Side| side.prints.iter().filter_map(|print| print.size).max();
        let agrees = [
            (Fact::Title, title_key(&a.title) == title_key(&b.title)),
            (Fact::Region, is_same_region),
            (Fact::Name, is_same_name),
            (Fact::Size, sizes(&ours).is_some() && sizes(&ours) == sizes(theirs)),
        ];
        let agrees = agrees.into_iter().filter(|(_, agrees)| *agrees).map(|(fact, _)| fact);
        let mut suggestion = Suggestion {
            release: game.id,
            verdict: Verdict::SameFile,
            ours: None,
            theirs: None,
            agrees: agrees.collect(),
        };
        if ours.system != theirs.system {
            let (ours, theirs) = (ours.system, theirs.system.clone());
            suggestion.verdict = Verdict::OtherSystem { ours, theirs };
            return Ok(suggestion);
        }
        if ours.prints.iter().any(|a| theirs.prints.iter().any(|b| is_same(a, b))) {
            return Ok(suggestion);
        }
        // By content only: a name says nothing about a file.
        let known = self.reference.file(Some(&ours.system), &ours.prints)?;
        let other = self.reference.file(Some(&theirs.system), &theirs.prints)?;
        suggestion.verdict = match (&known, &other) {
            // Entries of one list with the same parent are editions of one game. It may also
            // be the very entry, when one of the files is a bad dump.
            (Some(x), Some(y)) if (&x.source, &x.list) == (&y.source, &y.list) => {
                if x.parent == y.parent {
                    let (ours, theirs) = (x.region.clone(), y.region.clone());
                    Verdict::AnotherEdition { ours, theirs }
                } else {
                    Verdict::DifferentGame
                }
            }
            // A beta, a second disc or another revision may be anything.
            _ if is_same_name && is_same_region => Verdict::CantTell(Likeness::FullName),
            _ => Verdict::CantTell(Likeness::TitleOnly),
        };
        (suggestion.ours, suggestion.theirs) = (known, other);
        Ok(suggestion)
    }
}

/// A game of the vault as a comparison sees it, with the checksums that the background reading
/// stored. Until then it has none.
pub fn side_of(catalog: &Catalog, game: &Release) -> Result<Side> {
    let entry = game.entry().or(game.parts.first());
    let name = entry.map(|part| file_name(&part.name).to_string()).unwrap_or_default();
    let files = game.parts.iter().filter(|part| is_content(part.role));
    let file = files.filter_map(|part| part.file.as_ref()).max_by_key(|file| file.size);
    let hashes = match file {
        Some(file) => catalog.hashes(&[file.id])?.remove(&file.id),
        None => None,
    };
    let prints = hashes.map(|hashes| prints(&hashes)).unwrap_or_default();
    Ok(Side { system: game.system.clone(), name, prints })
}

/// A game of the source that the vault may have with another file, with the games it may be.
#[derive(Debug, Clone)]
pub struct Candidate {
    /// Its position in the source.
    pub(super) game: usize,
    /// The key of its entry.
    pub key: String,
    /// `None` for a list entry without its file.
    pub file: Option<String>,
    pub bytes: Option<u64>,
    pub region: Option<String>,
    /// Its cover in the source.
    pub cover: Option<PathBuf>,
    pub theirs: Side,
    pub suggestions: Vec<Suggestion>,
    /// For each suggested game of its system, how its details stand to this one's, apart from
    /// the same ones, and what media it has: what a plan needs once the match is accepted.
    pub(super) looks: HashMap<i64, Vec<(Field, Look)>>,
    pub(super) had: HashMap<i64, HashMap<MediaType, Had>>,
}

/// The games of the source that the vault doesn't have by their files, but has a game with
/// their title, also on another system: what Check matches shows. The file of a game is read
/// only when the vault has its title on its own system. `choices` give the folders' systems.
pub fn candidates(
    vault: &Vault,
    source: &Source,
    compared: &Compared,
    choices: &Choices,
    reference: &Reference,
    progress: &dyn Progress,
) -> Result<Vec<Candidate>> {
    let matcher = Matcher::new(&vault.catalog, reference)?;
    let own = own_card(source)?;
    let total = source.games.len() as u64;
    let mut found = Vec::new();
    for (index, game) in source.games.iter().enumerate() {
        progress.check()?;
        let known = &compared.games[index];
        let Some(system) = choices.of(&source.groups[game.group]).1 else { continue };
        if game.kind == ReleaseKind::Needed
            || known.release(Some(system)).is_some()
            || known.same_title.is_empty()
        {
            continue;
        }
        progress.report("match", index as u64, total, &game.name);
        // Two systems never share a game, which needs no checksum to tell.
        let theirs = if known.same_title.iter().any(|other| other == system) {
            matcher.side_of_found(game, system, progress)?
        } else {
            let name = game.name.clone();
            (!has_sets(system)).then(|| Side { system: system.into(), name, prints: Vec::new() })
        };
        let Some(theirs) = theirs else { continue };
        let suggestions = matcher.suggest(&theirs)?;
        if suggestions.is_empty() {
            continue;
        }
        let ids: Vec<i64> = suggestions.iter().map(|found| found.release).collect();
        let (mut looks, mut has) = (HashMap::new(), HashMap::new());
        for release in vault.catalog.releases(&ids)?.iter().filter(|r| r.system == system) {
            looks.insert(release.id, looks_of(&vault.catalog, game, release, own.as_ref())?);
            has.insert(release.id, had_for(vault, release, game));
        }
        let files: Vec<_> = game.files().map(|(_, file)| file.size).collect();
        let fields = &game.entries[0].fields;
        let cover = game.media.iter();
        let cover = cover.clone().find(|m| choices.kind(source, m) == MediaType::Cover);
        found.push(Candidate {
            game: index,
            key: game.key().into(),
            file: (!files.is_empty()).then(|| game.name.clone()),
            bytes: (!files.is_empty()).then(|| files.iter().sum()),
            region: fields.get(&Field::Region).or(game.guesses.get(&Field::Region)).cloned(),
            cover: cover.map(|media| media.file.path.clone()),
            theirs,
            suggestions,
            looks,
            had: has,
        });
    }
    Ok(found)
}

/// The accepted matches that `candidates` call the very same file, for [`Choices::same_files`].
pub fn same_files(candidates: &[Candidate], matched: &BTreeMap<String, i64>) -> BTreeSet<String> {
    let same = |candidate: &Candidate| {
        let release = matched.get(&candidate.key)?;
        let found = candidate.suggestions.iter().find(|found| found.release == *release)?;
        (found.verdict == Verdict::SameFile).then(|| candidate.key.clone())
    };
    candidates.iter().filter_map(same).collect()
}

/// The suggestion that the person accepted for a game of the source, by its position, with its
/// candidate. Only the very file gives all of its details (D-52): the verdict Same file, which
/// for a list entry without its file the checksums that it holds decide.
pub(super) fn accepted(
    candidates: &[Candidate],
    game: usize,
    release: i64,
) -> Option<(&Candidate, &Suggestion)> {
    let at = candidates.binary_search_by_key(&game, |candidate| candidate.game).ok()?;
    let candidate = &candidates[at];
    let suggestion = candidate.suggestions.iter().find(|found| found.release == release)?;
    Some((candidate, suggestion))
}

impl Side {
    /// Names its file across imports: each of its checksums, or else its system and name.
    pub fn identity(&self) -> Vec<String> {
        let mut keys: Vec<String> = Vec::new();
        for print in &self.prints {
            for (algo, value) in
                [("sha1", &print.sha1), ("md5", &print.md5), ("crc32", &print.crc32)]
            {
                keys.extend(value.as_ref().map(|value| format!("{algo}:{}", value.to_lowercase())));
            }
        }
        keys.sort();
        keys.dedup();
        if keys.is_empty() {
            keys.push(format!("name:{}/{}", self.system, self.name));
        }
        keys
    }
}

/// The file name without its type, apart from case and spaces.
fn whole(name: &str) -> String {
    let words = file_stem(name).split_whitespace().collect::<Vec<_>>();
    words.join(" ").to_lowercase()
}

/// The key that finds games with the same title.
fn title_of(name: &str) -> String {
    title_key(&names::parse(file_name(name), false).title)
}

/// Cue sheets and playlists name other files and differ between copies of one game.
fn is_content(role: Role) -> bool {
    !matches!(role, Role::Playlist | Role::Descriptor)
}

/// The forms of a file, and of the games in it. A note, a picture or a cue sheet in an archive
/// can be in many others as well.
fn prints(hashes: &[FileHash]) -> Vec<Fingerprint> {
    let is_game = |scope: &str| match scope.split_once(':') {
        Some((_, name)) => types::is_game(&types::type_of(name)) && !is_descriptor(name),
        None => true,
    };
    let forms = forms(hashes).into_iter().filter(|(scope, _)| is_game(scope));
    forms.map(|(_, print)| print).collect()
}

/// Equal on every checksum that both have, and there is one.
fn is_same(a: &Fingerprint, b: &Fingerprint) -> bool {
    let pairs = [(&a.sha1, &b.sha1), (&a.md5, &b.md5), (&a.crc32, &b.crc32)];
    let both: Vec<_> = pairs.iter().filter_map(|(x, y)| Some((x.as_ref()?, y.as_ref()?))).collect();
    let is_other_size = a.size.is_some() && b.size.is_some() && a.size != b.size;
    !both.is_empty() && !is_other_size && both.iter().all(|(x, y)| x.eq_ignore_ascii_case(y))
}

/// The checksums that game lists hold, such as `<md5>` and `<crc32>` in those of Batocera, and
/// the SHA-1 of Skyscraper's cache. Only for a game without a file: a list can be older than
/// the file beside it.
pub(super) fn listed(entries: &[SourceEntry]) -> Vec<Fingerprint> {
    let value = |entry: &SourceEntry, tag: &str, len: usize| {
        let (_, value) = entry.extra.iter().find(|(name, _)| name.eq_ignore_ascii_case(tag))?;
        let value = value.trim().to_lowercase();
        let is_hex = value.len() == len && value.bytes().all(|b| b.is_ascii_hexdigit());
        // `00000000` stands for an unknown checksum.
        (is_hex && value.bytes().any(|b| b != b'0')).then_some(value)
    };
    let prints = entries.iter().map(|entry| Fingerprint {
        md5: value(entry, "md5", 32),
        crc32: value(entry, "crc32", 8),
        sha1: entry.sha1.clone(),
        ..Fingerprint::default()
    });
    prints
        .filter(|print| print.md5.is_some() || print.crc32.is_some() || print.sha1.is_some())
        .collect()
}
