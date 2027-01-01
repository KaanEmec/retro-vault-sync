//! Looking up games at ScreenScraper (J22.2). A game is asked about by its checksums, and only
//! when ScreenScraper doesn't know them, by its file name in a second request, so that the app
//! knows how it was found. A match by checksum brings details and media by the rules of an
//! import, which never replace an edit or a picture the person chose. What a match by name would
//! bring waits as questions in Needs attention, and only what another edition may give (D-52).
//! The person's own limits, which every answer repeats, set the pace and end the day.

use std::collections::HashSet;
use std::fs;
use std::io::Write;

use formats::model::{Field, MediaType, SourceEntry, SourceMedia};
use formats::paths::{file_name, file_stem};
use formats::screenscraper::{self, Game, Media, region_codes, region_name};

use super::{Online, Outcome, Reply, Site, seconds, work_through};
use crate::catalog::edits::Imported;
use crate::catalog::files::FileKind;
use crate::catalog::questions::{NewQuestion, Proposal, QuestionState};
use crate::catalog::releases::{NewMedia, Release};
use crate::catalog::undo::ImportChanges;
use crate::error::IoPath;
use crate::hash::{RAW, sha256_of};
use crate::import::Overwrite;
use crate::import::enrich::{Change, Settle, had, look};
use crate::progress::Progress;
use crate::vault::{Vault, media_folder};
use crate::{Error, Result, copy, hash, media};

/// Where ScreenScraper's API is.
pub const BASE: &str = "https://api.screenscraper.fr/api2";

pub use crate::catalog::questions::NAME_MATCH;

/// Where fetched pictures wait for a question, in the vault's rebuildable cache.
const WAITING: &str = "cache/online";

/// The app's name for ScreenScraper, without anything of the person.
const SOFTNAME: &str = concat!("RetroVaultSync ", env!("CARGO_PKG_VERSION"));

/// A game that it didn't know isn't asked about again for weeks, as the site asks.
const MISS_DAYS: u32 = 28;

/// How long it is left alone, in seconds, when its API is closed to everybody (423).
const CLOSED: u64 = 3600;

/// How a game was found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Found {
    /// By its checksums. What it brings came in by the rules.
    Checksum,
    /// By its file name. What it would bring is asked.
    Name,
    Nothing,
    /// ScreenScraper has no id of its console, or its own list doesn't have that id.
    NoConsole,
}

/// How a run through the queue went.
#[derive(Debug, Default, PartialEq)]
pub struct Run {
    pub outcome: Outcome,
    pub found: Vec<(i64, Found)>,
    /// Consoles whose id isn't in ScreenScraper's own list, with that id. Their games aren't
    /// asked about.
    pub unknown_consoles: Vec<(&'static str, &'static str)>,
}

/// Looks up the games in ScreenScraper's queue.
pub struct ScreenScraper<'a> {
    pub vault: &'a Vault,
    pub online: &'a Online,
    /// [`super::SCREENSCRAPER`], or in tests a copy with an invented developer login.
    pub site: &'a Site,
    /// [`BASE`], or in tests a pretend server.
    pub base: &'a str,
    /// What may replace what a game has, as in an import. The usual Fill gaps fills only gaps.
    pub rules: &'a Overwrite,
}

impl ScreenScraper<'_> {
    /// Looks up the queued games, oldest first, as [`work_through`] does. ScreenScraper's own
    /// list of consoles is read first, so that a console id that it doesn't have is found.
    pub fn run(&self, progress: &dyn Progress) -> Result<Run> {
        let mut run = Run::default();
        forget_waiting(self.vault)?;
        if self.vault.catalog.queued_lookups(self.site.id)?.is_empty() {
            return Ok(run);
        }
        let list = match self
            .ask("systemesListe.php", &[("output", "json"), ("softname", SOFTNAME)])
        {
            Ok(Some(reply)) => screenscraper::systems(&reply.body).map_err(Error::Invalid)?,
            Ok(None) => return Err(Error::Invalid(format!("{} has no consoles", self.site.name))),
            Err(Error::Wait { until, .. }) => {
                run.outcome.waits_until = Some(until);
                return Ok(run);
            }
            Err(error) => return Err(error),
        };
        let list: Vec<&str> = list.iter().map(String::as_str).collect();
        let unknown = self.site.missing_from(&list);
        let mut found = Vec::new();
        let catalog = &self.vault.catalog;
        let outcome = work_through(catalog, self.online, self.site, progress, |release| {
            found.push((release, self.look_up(release, &unknown, progress)?));
            Ok(())
        })?;
        Ok(Run { outcome, found, unknown_consoles: unknown })
    }

    /// Asks by checksum, then by name. Each miss is remembered.
    fn look_up(
        &self,
        release: i64,
        unknown: &[(&str, &str)],
        progress: &dyn Progress,
    ) -> Result<Found> {
        let catalog = &self.vault.catalog;
        let Some(game) = catalog.releases(&[release])?.pop() else { return Ok(Found::Nothing) };
        let system = self.site.ids_of(&game.system).into_iter().next();
        let Some(system) = system.filter(|id| !unknown.iter().any(|(_, gone)| gone == id)) else {
            return Ok(Found::NoConsole);
        };
        // The largest file is the game, not its playlist or cue sheet.
        let file = game.parts.iter().filter_map(|part| part.file.as_ref()).max_by_key(|f| f.size);
        let hashes = match file {
            Some(file) => catalog.hashes(&[file.id])?.remove(&file.id).unwrap_or_default(),
            None => Vec::new(),
        };
        let size = file.map(|file| file.size.to_string());
        let mut query = vec![
            ("output", "json"),
            ("softname", SOFTNAME),
            ("romtype", "rom"),
            ("systemeid", system),
        ];
        query.extend(size.as_deref().map(|size| ("romtaille", size)));
        let sums: Vec<(&str, &str)> = [("crc", "crc32"), ("md5", "md5"), ("sha1", "sha1")]
            .into_iter()
            .filter_map(|(param, algo)| {
                let hash = hashes.iter().find(|h| h.scope == RAW && h.algo == algo)?;
                Some((param, hash.value.as_str()))
            })
            .collect();
        let entry = game.entry().or(game.parts.first());
        let name = entry.map(|part| file_name(&part.name)).unwrap_or_default();
        // The strongest checksum names the miss.
        let by_sums = sums.last().map(|(param, value)| (format!("{param}:{value}"), sums.clone()));
        let by_name =
            (!name.is_empty()).then(|| (format!("name:{system}:{name}"), vec![("romnom", name)]));
        let regions = region_codes(game.shown(Field::Region).unwrap_or_default());
        for (how, asked) in [(Found::Checksum, by_sums), (Found::Name, by_name)] {
            let Some((miss, asked)) = asked else { continue };
            if catalog.is_miss(self.site.id, &miss)? {
                continue;
            }
            let Some(reply) = self.ask("jeuInfos.php", &[query.as_slice(), &asked].concat())?
            else {
                catalog.remember_miss(self.site.id, &miss, MISS_DAYS)?;
                continue;
            };
            let found = screenscraper::game(&reply.body, &regions).map_err(Error::Unusable)?;
            // It knows the file, as no game: its name would find nothing better.
            let Some(found) = found else {
                catalog.remember_miss(self.site.id, &miss, MISS_DAYS)?;
                return Ok(Found::Nothing);
            };
            // Checksums of the matched file that differ from the game's make it a match by name.
            let rom = [("crc", &found.rom.crc), ("md5", &found.rom.md5), ("sha1", &found.rom.sha1)];
            let differs = rom.iter().any(|(param, theirs)| {
                let ours = sums.iter().find(|(sent, _)| sent == param);
                matches!((ours, theirs), (Some((_, ours)), Some(theirs)) if !ours.eq_ignore_ascii_case(theirs))
            });
            let how = if differs && how == Found::Checksum { Found::Name } else { how };
            self.take(&game, found, how == Found::Name, system, progress)?;
            return Ok(how);
        }
        Ok(Found::Nothing)
    }

    /// Brings what ScreenScraper has to a game: by the rules, or for a match by name as
    /// questions. Its pictures are fetched first, so that no change of the catalog waits for the
    /// network. The answer is kept with the site, its id of the game, the date and the licence.
    fn take(
        &self,
        game: &Release,
        found: Game,
        by_name: bool,
        system: &str,
        progress: &dyn Progress,
    ) -> Result<()> {
        let catalog = &self.vault.catalog;
        let key = format!("{}/{}", game.system, game.id);
        let answers = self.rules.answers();
        let settle = Settle { overwrite: self.rules, answers: &answers, game: &key };
        let had = had(game);
        let mut fetched = Vec::new();
        for wanted in &found.media {
            let had = had.get(&wanted.kind).copied().unwrap_or_default();
            // A match by name asks only about kinds that the game lacks, under every rule.
            let wanted_here = if by_name { !had.any } else { settle.takes_media(wanted.kind, had) };
            if !wanted_here {
                continue;
            }
            if let Some(path) = self.fetch(&found.id, system, wanted)? {
                fetched.push((wanted, path));
            }
        }
        let source = catalog.add_source(self.site.id, None, "")?;
        let provided = self.site.provided(&found.id);
        let region =
            |wanted: &Media| wanted.region.as_deref().and_then(region_name).map(String::from);
        // A match by checksum stores its pictures in the vault. Those of a match by name wait in
        // the cache until the person says yes.
        let mut media = Vec::new();
        if !by_name {
            for (wanted, path) in &fetched {
                media.push(NewMedia {
                    file: store(self.vault, game, wanted.kind, path, progress)?,
                    kind: wanted.kind,
                    region: region(wanted),
                    language: None,
                    disc: None,
                    source: Some(source),
                    smaller: false,
                });
            }
        }
        let record = SourceEntry {
            key: key.clone(),
            folder: game.system.clone(),
            path: format!("https://www.screenscraper.fr/gameinfos.php?gameid={}", found.id).into(),
            fields: found.fields.clone(),
            raw: found.raw.clone(),
            media: (fetched.iter())
                .map(|(wanted, _)| SourceMedia {
                    kind: wanted.kind,
                    path: self.address(system, &found.id, wanted).into(),
                    guessed: false,
                    smaller: false,
                    provided: Some(provided.clone()),
                    region: None,
                })
                .collect(),
            provided: found.fields.keys().map(|field| (*field, provided.clone())).collect(),
            ..SourceEntry::default()
        };
        catalog.batch(|| {
            if by_name {
                let ask = |what: &str, proposal| {
                    let subject =
                        format!("{NAME_MATCH}:{}:{}:{}:{what}", game.id, self.site.id, found.id);
                    let group = NAME_MATCH.into();
                    catalog.ask(&NewQuestion { group, subject, release: Some(game.id), proposal })
                };
                if let Some(value) = found.fields.get(&Field::Description) {
                    let current = catalog.field(game.id, Field::Description)?;
                    let change = settle.change(Field::Description, look(&current, value), true);
                    if !matches!(change, Change::Leave | Change::Kept) {
                        let value = value.clone();
                        let field = Field::Description;
                        let (raw, source, matched) = (None, Some(source), None);
                        ask("description", Proposal::Field { field, value, raw, source, matched })?;
                    }
                }
                for (wanted, path) in &fetched {
                    let (path, kind) = (path.clone(), wanted.kind);
                    let (region, source) = (region(wanted), Some(source));
                    ask(kind.as_str(), Proposal::Fetched { path, kind, region, source })?;
                }
            } else {
                let details = Imported {
                    source: Some(source),
                    values: found.fields.clone(),
                    raw: found.raw.clone(),
                };
                // Undo of a lookup belongs to the window that starts it (J22.5).
                let mut changes = ImportChanges::default();
                settle.details(catalog, game.id, &details, false, &mut changes)?;
                settle.media(catalog, game, &media, &mut changes)?;
            }
            // A match by name belongs to no game until the person says so.
            catalog.keep_record(source, (!by_name).then_some(game.id), &record)
        })?;
        // The stored pictures no longer wait.
        forget_waiting(self.vault)
    }

    /// Downloads one picture, video or manual of a game at its original size into the vault's
    /// cache, as `cache/online/<SHA-256>.<type>`. `None` when ScreenScraper has none after all,
    /// or sent something else.
    fn fetch(&self, id: &str, system: &str, wanted: &Media) -> Result<Option<String>> {
        let asked = wanted.asked();
        let query =
            [("softname", SOFTNAME), ("systemeid", system), ("jeuid", id), ("media", &asked)];
        let Some(reply) = self.ask(page(wanted.kind), &query)? else { return Ok(None) };
        // An answer that may still hold a password isn't kept.
        if !reply.keep || reply.body.starts_with(b"NOMEDIA") {
            return Ok(None);
        }
        wait(self.vault, &reply.body, wanted.kind)
    }

    /// Where a file of a game is, without any key, for its record.
    fn address(&self, system: &str, id: &str, wanted: &Media) -> String {
        let (page, asked) = (page(wanted.kind), wanted.asked());
        format!("{}/{page}?systemeid={system}&jeuid={id}&media={asked}", self.base)
    }

    /// Asks ScreenScraper, and does what its answer says besides: `None` when it knows nothing.
    /// The day's limits wait until midnight in Paris, also after a restart.
    fn ask(&self, page: &str, query: &[(&str, &str)]) -> Result<Option<Reply>> {
        let reply = self.online.get(self.site, &format!("{}/{page}", self.base), query)?;
        let now = seconds(std::time::SystemTime::now());
        let name = self.site.name;
        let refused = |why: &str| Err(Error::Refused(format!("{name} {why}")));
        match reply.status {
            200 => {}
            404 => return Ok(None),
            // The day's requests, or the day's files that it didn't know, are used up.
            430 | 431 => return self.wait_until(next_midnight_in_paris(now)),
            423 => return self.wait_until(now + CLOSED),
            401 if matches!(self.online.keys.get(self.site.id, "ssid"), Ok(Some(_))) => {
                return refused("is open only to some of its members just now. Try again later.");
            }
            401 => {
                return refused(
                    "is open only to its members just now. Sign in with your own ScreenScraper \
                     account, or try again later.",
                );
            }
            400 => {
                let why = format!("{name} refused the request about this game as faulty.");
                return Err(Error::Unusable(why));
            }
            403 => return refused("refused the app's developer login."),
            426 => return refused("no longer accepts this version of the app. Update the app."),
            status => return Err(Error::Invalid(format!("{name} answered {status}."))),
        }
        let account = reply.body.starts_with(b"{").then(|| screenscraper::account(&reply.body));
        if let Some(account) = account.flatten() {
            if let Some(per_minute) = account.per_minute.filter(|n| *n > 0) {
                self.online.set_pace(self.site, per_minute)?;
            }
            if account.is_used_up() {
                self.online.wait(self.site, next_midnight_in_paris(now))?;
            }
        }
        Ok(Some(reply))
    }

    fn wait_until<T>(&self, until: u64) -> Result<T> {
        self.online.wait(self.site, until)?;
        Err(Error::Wait { site: self.site.name.into(), until })
    }
}

/// Answers questions, as [`crate::catalog::Catalog::answer`] does. A picture that waits in the
/// cache goes into the vault on yes. One that no open or ignored question shows any more is
/// deleted, so that nothing of it stays.
pub fn answer(
    vault: &Vault,
    questions: &[i64],
    answer: QuestionState,
    progress: &dyn Progress,
) -> Result<()> {
    let catalog = &vault.catalog;
    for id in questions.iter().filter(|_| answer == QuestionState::Accepted) {
        let Some(question) = catalog.question(*id)? else { continue };
        let Proposal::Fetched { path, kind, region, source } = question.proposal else { continue };
        let Some(game) = question.release.and_then(|id| catalog.releases(&[id]).ok()?.pop()) else {
            continue;
        };
        // The cache may be cleared at any time. Then the game is looked up again.
        if !vault.resolve(&path)?.is_file() {
            let sources = catalog.sources()?;
            let site = sources.iter().find(|known| Some(known.id) == source);
            if let Some(site) = site {
                catalog.queue_lookups(&site.product, &[game.id])?;
            }
            catalog.forget_question(question.id)?;
            continue;
        }
        let file = store(vault, &game, kind, &path, progress)?;
        let (language, disc, smaller) = (None, None, false);
        let media = NewMedia { file, kind, region, language, disc, source, smaller };
        catalog.set_proposal(question.id, &Proposal::Media(media))?;
    }
    catalog.answer(questions, answer)?;
    forget_waiting(vault)
}

/// Keeps a fetched file of a kind in the vault's cache until its question is answered, as
/// `cache/online/<SHA-256>.<type>`, and returns that path. `None` when it isn't of the kind.
pub(super) fn wait(vault: &Vault, bytes: &[u8], kind: MediaType) -> Result<Option<String>> {
    let folder = vault.resolve(WAITING)?;
    fs::create_dir_all(&folder).at(&folder)?;
    let mut file = tempfile::NamedTempFile::new_in(&folder).at(&folder)?;
    file.write_all(bytes).at(file.path())?;
    let Some(extension) = media::content_type(file.path(), kind)? else { return Ok(None) };
    let path = format!("{WAITING}/{}.{extension}", sha256_of(bytes));
    let place = vault.resolve(&path)?;
    file.persist(&place).map_err(|e| e.error).at(&place)?;
    Ok(Some(path))
}

/// Deletes the pictures in the cache that no open or ignored question shows, such as those of a
/// question that was answered or a game that was removed.
pub fn forget_waiting(vault: &Vault) -> Result<()> {
    let mut shown = HashSet::new();
    for state in [QuestionState::Open, QuestionState::Ignored] {
        for question in vault.catalog.questions(state)? {
            if let Proposal::Fetched { path, .. } = question.proposal {
                shown.insert(vault.resolve(&path)?);
            }
        }
    }
    let folder = vault.resolve(WAITING)?;
    let entries = match fs::read_dir(&folder) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        entries => entries.at(&folder)?,
    };
    for entry in entries {
        let path = entry.at(&folder)?.path();
        if !shown.contains(&path) {
            fs::remove_file(&path).at(&path)?;
        }
    }
    Ok(())
}

/// Puts a picture that waits in the cache into the vault, named after the game. A file with the
/// same bytes is stored once. The waiting copy stays for the other questions that show it, until
/// [`forget_waiting`].
fn store(
    vault: &Vault,
    game: &Release,
    kind: MediaType,
    path: &str,
    progress: &dyn Progress,
) -> Result<i64> {
    let waiting = vault.resolve(path)?;
    let extension = path.rsplit('.').next().unwrap_or_default();
    let entry = game.entry().or(game.parts.first());
    let stem = entry.map(|part| file_stem(file_name(&part.name))).unwrap_or(game.title());
    let stem = stem.replace(['/', '\\', ':'], "_");
    let place = format!("{}/{stem}.{extension}", media_folder(&game.system, kind));
    let sha256 = hash::sha256(&waiting, progress)?;
    copy::add(vault, &waiting, &sha256, FileKind::Media, &place, progress)
}

/// The page that sends a file of the kind.
fn page(kind: MediaType) -> &'static str {
    match kind {
        MediaType::Video => "mediaVideoJeu.php",
        MediaType::Manual => "mediaManuelJeu.php",
        _ => "mediaJeu.php",
    }
}

/// ScreenScraper's day ends at midnight Central European Time: 23:00 UTC, or an hour after
/// midnight in summer, which is never too early. In seconds since 1970, after `now`.
pub(super) fn next_midnight_in_paris(now: u64) -> u64 {
    const DAY: u64 = 86_400;
    ((now + 3600) / DAY + 1) * DAY - 3600
}
