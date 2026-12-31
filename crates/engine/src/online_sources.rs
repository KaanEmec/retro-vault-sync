//! Asking sites online for artwork and details (E22), following the client rules of
//! `files/retro-gaming/providers.md`. A site is asked only after the person agreed to what it is
//! sent. Keys come from the computer's key store. The site's answers set the pace, and when it
//! asks to wait, nothing is sent until then. Games wait in one queue per site.
//!
//! The person's answers and the waits belong to this computer and its connection, so they stay
//! in `online-sources.json` in the app's settings folder: a vault gets copied and shared. The
//! queues and the misses name games of a vault, so they are in its catalog and move with it.

mod keys;
pub mod screenscraper;
#[cfg(test)]
mod tests;
pub(crate) mod thumbnails;

pub use keys::{Keys, SystemKeys};
pub use thumbnails::{SERVER as THUMBNAILS_SERVER, cover_request, find_thumbnails};

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use formats::model::{Provided, utc};
use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::error::IoPath;
use crate::progress::Progress;
use crate::reference::database_download::{agent, is_secure};
use crate::{Error, Result};

/// Each console's ids at the sites, checked against their lists by `data/build/online_ids.py`.
const IDS: &str = include_str!("../../../data/online-ids.tsv");

/// Larger answers are refused. Far above a picture at its original size.
const MAX_ANSWER: u64 = 64 << 20;

/// How long a site that asks to wait without saying how long is left alone, in seconds. A
/// `Retry-After` with a date instead of seconds counts as unsaid.
const WAIT_UNSAID: u64 = 60;

/// A longer wait than a week is a mistake of the site.
const WAIT_LONGEST: u64 = 7 * 86_400;

/// A site that the app asks online.
pub struct Site {
    /// Names the site in [`Provided::by`], the key store and the catalog.
    pub id: &'static str,
    pub name: &'static str,
    /// What leaves the computer, for the question before the first request: `checksums` and
    /// `sizes` of game files, `file-names` without their folders, `game-names` (from the game
    /// database, or else from the file name), `consoles`, `account` (the person's login at the
    /// site, if they gave one) and `app`: the app's name and version, its developer login, and
    /// the site's own ids and options. Never a path, and the names of the person or the computer
    /// only where a title holds them.
    pub sends: &'static [&'static str],
    /// The query parameters that requests may have, with what each of them sends. Another one is
    /// refused, so that nothing leaves that the person wasn't asked about.
    pub params: &'static [(&'static str, &'static str)],
    /// Goes with every value from the site.
    pub licence: &'static str,
    /// Parameters of the person's own login, from the key store. Left out when not given.
    pub keys: &'static [&'static str],
    /// Parameters of the app's developer login, from the environment of the build. The public
    /// code has none, and without them the site is off.
    pub developer: &'static [(&'static str, Option<&'static str>)],
    /// Requests a minute until the site's answers set a pace. `None` for no wait.
    pub pace: Option<u32>,
}

pub const LIBRETRO_THUMBNAILS: Site = Site {
    id: "libretro-thumbnails",
    name: "libretro thumbnails",
    sends: &["game-names", "consoles", "app"],
    // The console and the game's name are in the path. The site has no parameters.
    params: &[],
    licence: "No licence stated. The pictures are scans of covers and screens, whose copyright \
              stays with their owners.",
    keys: &[],
    developer: &[],
    // It states no limit and asks for polite downloads in small numbers
    // (`files/retro-gaming/providers.md`): one request a second, as one person browsing.
    pace: Some(60),
};

pub const SCREENSCRAPER: Site = Site {
    id: "screenscraper",
    name: "ScreenScraper",
    sends: &["checksums", "sizes", "file-names", "game-names", "consoles", "account", "app"],
    // From the reference of its API.
    params: &[
        ("devid", "app"),
        ("devpassword", "app"),
        ("softname", "app"),
        ("output", "app"),
        ("romtype", "app"),
        ("gameid", "app"),
        ("jeuid", "app"),
        ("media", "app"),
        ("ssid", "account"),
        ("sspassword", "account"),
        ("crc", "checksums"),
        ("md5", "checksums"),
        ("sha1", "checksums"),
        ("romtaille", "sizes"),
        ("romnom", "file-names"),
        ("recherche", "game-names"),
        ("systemeid", "consoles"),
    ],
    licence: "CC BY-NC-SA 4.0, by ScreenScraper and its contributors. Pictures keep the \
              copyright of their owners.",
    keys: &["ssid", "sspassword"],
    developer: &[
        ("devid", option_env!("RVS_SCREENSCRAPER_DEVID")),
        ("devpassword", option_env!("RVS_SCREENSCRAPER_DEVPASSWORD")),
    ],
    // Its answers give the account's limits (J22.2).
    pace: None,
};

pub const SITES: [&Site; 2] = [&LIBRETRO_THUMBNAILS, &SCREENSCRAPER];

impl Site {
    /// Whether this copy of the app can ask the site at all.
    pub fn is_available(&self) -> bool {
        self.developer.iter().all(|(_, value)| value.is_some())
    }

    /// What the query parameter `name` sends, if the site lists it.
    fn param(&self, name: &str) -> Option<&'static str> {
        self.params.iter().find(|(param, _)| *param == name).map(|(_, sent)| *sent)
    }

    /// Where a value fetched now came from: the site, its own id of the game or picture, and
    /// its licence.
    pub fn provided(&self, id: &str) -> Provided {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        Provided {
            by: self.id.into(),
            at: Some(utc(now.as_millis() as u64)),
            id: Some(id.into()),
            licence: Some(self.licence.into()),
        }
    }

    /// The console's ids at this site, best first. Empty when the site doesn't have it.
    pub fn ids_of(&self, system: &str) -> Vec<&'static str> {
        self.ids().find(|(id, _)| *id == system).map(|(_, ids)| ids).unwrap_or_default()
    }

    /// The consoles whose id isn't in the site's own list, with that id. A site's list can
    /// change, so it is read again when the site is asked.
    pub fn missing_from(&self, list: &[&str]) -> Vec<(&'static str, &'static str)> {
        let missing =
            self.ids().flat_map(|(system, ids)| ids.into_iter().map(move |id| (system, id)));
        missing.filter(|(_, id)| !list.contains(id)).collect()
    }

    /// `(console, its ids here)` for every console that the site has.
    fn ids(&self) -> impl Iterator<Item = (&'static str, Vec<&'static str>)> {
        let mut lines = IDS.lines();
        let column = self.id.replace('-', "_");
        let at = lines.next().unwrap_or_default().split('\t').position(|name| name == column);
        lines.filter_map(move |line| {
            let cells: Vec<&'static str> = line.split('\t').collect();
            let ids: Vec<_> = cells.get(at?)?.split("; ").filter(|id| !id.is_empty()).collect();
            (!ids.is_empty()).then(|| (cells[0], ids))
        })
    }
}

/// What a site answered, with every key taken out.
#[derive(Debug)]
pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
    /// Whether the answer may be kept as it is, such as in the vault. Not when a password could
    /// still be in it: one shorter than 8 bytes inside a longer number, as `1234` in `12345`, or
    /// one with a `"` that hiding would have broken the text for.
    pub keep: bool,
}

/// What this computer keeps about one site.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct SiteState {
    /// The person's answer, to the list of what is sent in `agreed`.
    answer: Option<bool>,
    agreed: Vec<String>,
    /// Seconds since 1970 before which the site asked not to be asked.
    wait_until: u64,
    /// Requests the site allows in a minute, from its answers.
    per_minute: Option<u32>,
}

/// The sites as this computer asks them.
pub struct Online {
    file: PathBuf,
    keys: Box<dyn Keys>,
    writing: Mutex<()>,
    lines: Mutex<HashMap<&'static str, Arc<Mutex<Line>>>>,
    /// Said once: the key store didn't answer.
    notice: Mutex<Option<String>>,
    noticed: AtomicBool,
}

/// The connection to one site. Its requests go one after another, at its pace.
#[derive(Default)]
struct Line {
    last: Option<Instant>,
    /// The client, and whether it is for HTTPS.
    agent: Option<(bool, ureq::Agent)>,
}

impl Online {
    /// `settings` is the app's settings folder on this computer.
    pub fn new(settings: &Path, keys: Box<dyn Keys>) -> Online {
        Online {
            file: settings.join("online-sources.json"),
            keys,
            writing: Mutex::default(),
            lines: Mutex::default(),
            notice: Mutex::default(),
            noticed: AtomicBool::new(false),
        }
    }

    /// What the person should know once, such as a key store that didn't answer.
    pub fn notice(&self) -> Option<String> {
        lock(&self.notice).take()
    }

    /// The person's answer to what the site is sent. `None` until they answered, and again when
    /// the site is sent something else than they agreed to.
    pub fn asked(&self, site: &Site) -> Result<Option<bool>> {
        let state = self.state(site)?;
        let mut agreed: Vec<&str> = state.agreed.iter().map(String::as_str).collect();
        let mut sends = site.sends.to_vec();
        agreed.sort_unstable();
        sends.sort_unstable();
        Ok(state.answer.filter(|_| agreed == sends))
    }

    pub fn answer(&self, site: &Site, yes: bool) -> Result<()> {
        self.change(site, |state| {
            state.answer = Some(yes);
            state.agreed = site.sends.iter().map(|sent| sent.to_string()).collect();
        })
    }

    /// Keeps one of the person's keys for the site in the computer's key store.
    pub fn set_key(&self, site: &Site, name: &str, value: &str) -> Result<()> {
        if !site.keys.contains(&name) {
            return Err(Error::Invalid(format!("{} has no key {name}", site.name)));
        }
        self.keys.set(site.id, name, value)
    }

    pub fn forget_keys(&self, site: &Site) -> Result<()> {
        site.keys.iter().try_for_each(|name| self.keys.delete(site.id, name))
    }

    /// Until when, in seconds since 1970, the site asked not to be asked. Never more than
    /// [`WAIT_LONGEST`] from now, also when the computer's clock was set back.
    pub fn waits_until(&self, site: &Site) -> Result<Option<u64>> {
        let now = seconds(SystemTime::now());
        let until = self.state(site)?.wait_until.min(now + WAIT_LONGEST);
        Ok((until > now).then_some(until))
    }

    /// Leaves the site alone until `until`, in seconds since 1970, also after a restart. For
    /// answers that only the site's own code understands, such as a daily limit.
    pub fn wait(&self, site: &Site, until: u64) -> Result<()> {
        self.change(site, |state| state.wait_until = state.wait_until.max(until))
    }

    /// Asks the site no more than `per_minute` times a minute, as its answers say.
    pub fn set_pace(&self, site: &Site, per_minute: u32) -> Result<()> {
        self.change(site, |state| state.per_minute = Some(per_minute))
    }

    /// Whether the site may be asked at all: this copy has its developer login, and the person
    /// agreed to what it is sent.
    pub fn may_ask(&self, site: &Site) -> Result<()> {
        if !site.is_available() {
            let why = format!("This copy of the app has no developer login for {}.", site.name);
            return Err(Error::Refused(why));
        }
        if self.asked(site)? != Some(true) {
            let why = format!("{} is asked only after you agree to what it is sent.", site.name);
            return Err(Error::Refused(why));
        }
        Ok(())
    }

    /// Asks the site with a GET of `url` and `query`, to which the keys are added. Refused before
    /// the person agreed, while the site asked to wait, for a parameter that the site doesn't
    /// list, and for a value that looks like a path. When the site answers that it is asked too
    /// often (429, or 503 while busy), it is left alone as long as it says, and the error is
    /// [`Error::Wait`]. Other answers go to the site's own code, such as
    /// [`screenscraper::ScreenScraper`] for ScreenScraper's 430, 431 and 401.
    pub fn get(&self, site: &Site, url: &str, query: &[(&str, &str)]) -> Result<Reply> {
        self.may_ask(site)?;
        // A mistake of the app's own code, not of the game: it stops the run.
        if let Some((name, _)) = query.iter().find(|(name, _)| site.param(name).is_none()) {
            return Err(Error::Invalid(format!(
                "The app would have sent {name} to {}, which you weren't asked about.",
                site.name
            )));
        }
        check_private(site, url, query, &personal_names())?;
        let secrets = self.secrets(site);
        let line = lock(&self.lines).entry(site.id).or_default().clone();
        let mut line = lock(&line);
        if let Some(until) = self.waits_until(site)? {
            return Err(Error::Wait { site: site.name.into(), until });
        }
        let pace = self.state(site)?.per_minute.or(site.pace).filter(|n| *n > 0);
        if let (Some(per_minute), Some(last)) = (pace, line.last) {
            std::thread::sleep(
                (Duration::from_secs(60) / per_minute).saturating_sub(last.elapsed()),
            );
        }
        let secure = is_secure(url)?;
        let agent = match &line.agent {
            Some((was, agent)) if *was == secure => agent.clone(),
            _ => line.agent.insert((secure, agent(url)?)).1.clone(),
        };
        let mut request = agent.get(url);
        for (name, value) in query {
            request = request.query(name, value);
        }
        // Encoded here, so that what is sent and what is taken out of answers are the same.
        for (name, value) in &secrets {
            request = request.query_raw(name, encoded(value));
        }
        let sent = request.config().http_status_as_error(false).build().call();
        line.last = Some(Instant::now());
        let unreachable = |why: &dyn std::fmt::Display| {
            let why = hide(why.to_string().as_bytes(), &secrets);
            let why = String::from_utf8_lossy(&why);
            Error::Invalid(format!("{} could not be asked: {why}", site.name))
        };
        let mut response = sent.map_err(|e| unreachable(&e))?;
        let status = response.status().as_u16();
        if matches!(status, 429 | 503) {
            let said = response.headers().get("retry-after").and_then(|v| v.to_str().ok());
            let wait =
                said.and_then(|v| v.trim().parse().ok()).unwrap_or(WAIT_UNSAID).min(WAIT_LONGEST);
            let until = seconds(SystemTime::now() + Duration::from_secs(wait));
            self.wait(site, until)?;
            return Err(Error::Wait { site: site.name.into(), until });
        }
        let body = match response.body_mut().with_config().limit(MAX_ANSWER).read_to_vec() {
            Err(ureq::Error::BodyExceedsLimit(_)) => {
                let why = format!("{} sent more than {} MiB.", site.name, MAX_ANSWER >> 20);
                return Err(Error::Unusable(why));
            }
            body => body.map_err(|e| unreachable(&e))?,
        };
        // A picture, video or manual doesn't repeat the request, and hiding would change it.
        if is_media(&body) {
            return Ok(Reply { status, body, keep: true });
        }
        let body = hide(&body, &secrets);
        let keep = !holds_password(&body, &secrets);
        Ok(Reply { status, body, keep })
    }

    /// The developer login and the person's keys, as query parameters. Without an answer from
    /// the key store the site is asked without the person's login, and the person is told once
    /// (D-85).
    fn secrets(&self, site: &Site) -> Vec<(&'static str, String)> {
        let developer = site.developer.iter();
        let mut secrets: Vec<_> = developer
            .filter_map(|(name, value)| Some((*name, value.as_ref()?.to_string())))
            .collect();
        for name in site.keys {
            match self.keys.get(site.id, name) {
                Ok(Some(value)) => secrets.push((*name, value)),
                Ok(None) => {}
                Err(error) if !self.noticed.swap(true, Ordering::Relaxed) => {
                    let text = format!("{error} {} is asked without your account.", site.name);
                    *lock(&self.notice) = Some(text);
                }
                Err(_) => {}
            }
        }
        secrets
    }

    fn state(&self, site: &Site) -> Result<SiteState> {
        Ok(self.read()?.remove(site.id).unwrap_or_default())
    }

    fn read(&self) -> Result<BTreeMap<String, SiteState>> {
        match fs::read(&self.file) {
            // A damaged file is as good as none: the person is asked again.
            Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_default()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(error) => Err(error).at(&self.file),
        }
    }

    fn change(&self, site: &Site, change: impl FnOnce(&mut SiteState)) -> Result<()> {
        let _writing = lock(&self.writing);
        let mut all = self.read()?;
        change(all.entry(site.id.into()).or_default());
        let text = serde_json::to_vec_pretty(&all).map_err(|e| Error::Invalid(e.to_string()))?;
        if let Some(folder) = self.file.parent() {
            fs::create_dir_all(folder).at(folder)?;
        }
        let part = self.file.with_extension("json.part");
        fs::write(&part, text).at(&part)?;
        fs::rename(&part, &self.file).at(&self.file)
    }
}

/// How a run through a site's queue ended.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    /// The site asked not to be asked before this, in seconds since 1970. The rest waits.
    pub waits_until: Option<u64>,
    /// Games that left the queue without an answer, and why, such as a file name that looks
    /// like a path.
    pub refused: Vec<(i64, String)>,
}

/// Looks up the games in a site's queue, oldest first, with `look_up`. A game leaves the queue
/// when `look_up` succeeds, and with the reason when its request would have sent a path
/// ([`Error::Private`]) or the site's answer about it can't be used ([`Error::Unusable`]). The run ends early when the site asks to wait; the game that it was asked
/// about stays first. Another error, such as consent taken back, ends it as well, and the game
/// stays.
pub fn work_through(
    catalog: &Catalog,
    online: &Online,
    site: &Site,
    progress: &dyn Progress,
    mut look_up: impl FnMut(i64) -> Result<()>,
) -> Result<Outcome> {
    // Otherwise every game would be refused for the same reason.
    online.may_ask(site)?;
    let mut outcome = Outcome::default();
    let queued = catalog.queued_lookups(site.id)?;
    for (done, release) in queued.iter().enumerate() {
        progress.check()?;
        outcome.waits_until = online.waits_until(site)?;
        if outcome.waits_until.is_some() {
            return Ok(outcome);
        }
        progress.report("lookup", done as u64, queued.len() as u64, "");
        match look_up(*release) {
            Ok(()) => catalog.finish_lookup(site.id, *release)?,
            Err(Error::Private(why) | Error::Unusable(why)) => {
                catalog.finish_lookup(site.id, *release)?;
                outcome.refused.push((*release, why));
            }
            Err(Error::Wait { until, .. }) => {
                outcome.waits_until = Some(until);
                return Ok(outcome);
            }
            // The person deleted the game while it was looked up: nothing can be noted for it.
            Err(_) if catalog.still_there(&[*release])?.is_empty() => {}
            Err(error) => return Err(error),
        }
    }
    Ok(outcome)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether an answer is a picture, video or manual by its first bytes: PNG, JPEG, GIF, WebP,
/// BMP, PDF, MP4, Matroska, AVI or a comic book in a zip.
fn is_media(body: &[u8]) -> bool {
    let starts = [
        &b"\x89PNG"[..],
        b"\xff\xd8\xff",
        b"GIF8",
        b"BM",
        b"%PDF",
        b"\x1a\x45\xdf\xa3",
        b"PK\x03\x04",
    ];
    let riff = body.starts_with(b"RIFF") && matches!(body.get(8..12), Some(b"WEBP" | b"AVI "));
    starts.iter().any(|start| body.starts_with(start)) || riff || body.get(4..8) == Some(b"ftyp")
}

/// Whole seconds since 1970, rounded up, so that a wait is never cut short.
fn seconds(time: SystemTime) -> u64 {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    since.as_secs() + u64::from(since.subsec_nanos() > 0)
}

/// Refuses a request with a value that looks like a path, with the home folder anywhere, or with
/// a folder of the address named like the person or the computer (`personal`). A name in a
/// title, such as Max in "Max Payne", is what the person agreed to send.
fn check_private(
    site: &Site,
    url: &str,
    query: &[(&str, &str)],
    personal: &[String],
) -> Result<()> {
    let address = decoded(url).to_lowercase();
    let home = std::env::home_dir().map(|home| home.to_string_lossy().to_lowercase());
    let in_home =
        |text: &str| home.as_ref().is_some_and(|home| home.len() > 1 && text.contains(home));
    let path = query.iter().any(|(name, value)| {
        looks_like_path(value, site.param(name).unwrap_or_default())
            || in_home(&value.to_lowercase())
    });
    let mut folders = address.split(['/', '\\']);
    let named = folders.any(|folder| personal.iter().any(|name| name == folder));
    if path || in_home(&address) || named {
        return Err(Error::Private(format!(
            "A request to {} would have sent a path, your user name or the computer's name, \
             so it wasn't sent.",
            site.name
        )));
    }
    Ok(())
}

/// Whether a value that sends `sent` looks like a path: a backslash, a leading `/` or `~`, or
/// a drive such as `C:/`. A file name has no `/` either, but "AC/DC" and "Ranma 1/2" are titles.
fn looks_like_path(value: &str, sent: &str) -> bool {
    let bytes = value.as_bytes();
    let drive = bytes.len() > 2
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'/' | b'\\');
    value.contains('\\')
        || value.starts_with(['/', '~'])
        || drive
        || sent == "file-names" && value.contains('/')
}

/// The person's user name and the computer's name, in lower case. Shorter names than three
/// letters are ordinary words.
fn personal_names() -> Vec<String> {
    let home = std::env::home_dir();
    let user = home.as_deref().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned());
    let computer = computer_name().map(|name| name.split('.').next().unwrap_or_default().into());
    let names = [user, std::env::var("USER").ok(), std::env::var("USERNAME").ok(), computer];
    let names = names.into_iter().flatten().map(|name| name.to_lowercase());
    names.filter(|name| name.chars().count() >= 3).collect()
}

#[cfg(unix)]
fn computer_name() -> Option<String> {
    let mut buffer = [0u8; 256];
    // SAFETY: the buffer is writable for the whole length that is passed.
    if unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) } != 0 {
        return None;
    }
    let end = buffer.iter().position(|b| *b == 0).unwrap_or(buffer.len());
    Some(String::from_utf8_lossy(&buffer[..end]).into_owned())
}

#[cfg(windows)]
fn computer_name() -> Option<String> {
    std::env::var("COMPUTERNAME").ok()
}

/// `%20` and the like as the characters they stand for.
fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes.get(at + 1..at + 3).and_then(|hex| std::str::from_utf8(hex).ok());
        match (bytes[at], hex.and_then(|hex| u8::from_str_radix(hex, 16).ok())) {
            (b'%', Some(byte)) => {
                out.push(byte);
                at += 3;
            }
            (byte, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Takes the keys out of an answer or a message, because a server may repeat the request in it,
/// encoded in any way. A user name is taken out only where it follows its parameter, as in
/// `ssid=name`, so that a title with the same word stays whole. A password is also taken out
/// where it stands alone, but a short one not from inside a longer word or number, where
/// taking it out would break the text, as `1234` in `12345`.
fn hide(text: &[u8], secrets: &[(&str, String)]) -> Vec<u8> {
    let secrets: Vec<_> = secrets
        .iter()
        .filter(|(_, value)| !value.is_empty())
        .map(|(name, value)| (format!("{name}="), name.contains("password"), value.as_bytes()))
        .collect();
    let word = |at: Option<&u8>| at.is_some_and(u8::is_ascii_alphanumeric);
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    'text: while at < text.len() {
        for (named, password, value) in &secrets {
            let skip = match text[at..].starts_with(named.as_bytes()) {
                true => named.len(),
                false if *password => 0,
                false => continue,
            };
            let Some(length) = repeats(&text[at + skip..], value) else { continue };
            let end = at + skip + length;
            let alone = skip > 0
                || value.len() >= 8
                || !word(at.checked_sub(1).map(|before| &text[before])) && !word(text.get(end));
            if alone {
                out.extend_from_slice(&text[at..at + skip]);
                out.extend_from_slice(b"(hidden)");
                at = end;
                continue 'text;
            }
        }
        out.push(text[at]);
        at += 1;
    }
    out
}

/// Whether a password is still somewhere in `text`, in any encoding.
fn holds_password(text: &[u8], secrets: &[(&str, String)]) -> bool {
    let mut passwords =
        secrets.iter().filter(|(name, value)| name.contains("password") && !value.is_empty());
    passwords
        .any(|(_, value)| (0..text.len()).any(|at| repeats_quoted(&text[at..], value.as_bytes())))
}

/// How many bytes at the start of `text` say `value`, read as a URL or JSON would write it:
/// `%xx` in either case, `+` for a space, and `\/`, `\\`, `\"` and `\u00e9`.
/// A literal `"` is never taken, because it may end a JSON string.
fn repeats(text: &[u8], value: &[u8]) -> Option<usize> {
    repeats_with(text, value, false)
}

/// Whether `text` starts with `value`, also with a literal `"`.
fn repeats_quoted(text: &[u8], value: &[u8]) -> bool {
    repeats_with(text, value, true).is_some()
}

fn repeats_with(text: &[u8], value: &[u8], quotes: bool) -> Option<usize> {
    let (mut at, mut matched) = (0, 0);
    while matched < value.len() {
        let rest = &value[matched..];
        let (said, length) = unit(&text[at..])?;
        let (said, length) = match said {
            Some(said) if rest.starts_with(&said) => (said, length),
            _ if text[at] == b'+' && rest[0] == b' ' => (vec![b' '], 1),
            _ if text[at] == rest[0] && (quotes || rest[0] != b'"') => (vec![rest[0]], 1),
            _ => return None,
        };
        matched += said.len();
        at += length;
    }
    Some(at)
}

/// The bytes that an escape at the start of `text` stands for, and its length; `None` for a
/// byte that is no escape. Nothing at all at the end of `text`.
fn unit(text: &[u8]) -> Option<(Option<Vec<u8>>, usize)> {
    let hex = |from: usize, digits: usize| {
        let digits = std::str::from_utf8(text.get(from..from + digits)?).ok()?;
        u32::from_str_radix(digits, 16).ok()
    };
    let escape = match text.first()? {
        b'%' => hex(1, 2).map(|byte| (vec![byte as u8], 3)),
        b'\\' => match text.get(1) {
            Some(c @ (b'/' | b'\\' | b'"')) => Some((vec![*c], 2)),
            Some(b'u') => hex(2, 4).and_then(|unit| {
                let low = hex(8, 4).filter(|_| text.get(6..8) == Some(b"\\u"));
                let (c, length) = match (unit, low) {
                    (0xD800..=0xDBFF, Some(low)) => {
                        (char::from_u32(0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00)), 12)
                    }
                    _ => (char::from_u32(unit), 6),
                };
                Some((c?.to_string().into_bytes(), length))
            }),
            _ => None,
        },
        _ => None,
    };
    Some(match escape {
        Some((bytes, length)) => (Some(bytes), length),
        None => (None, 1),
    })
}

/// As a URL carries it: every byte but letters, digits and `-._~` as `%XX`.
fn encoded(text: &str) -> String {
    let keep = |byte: &u8| byte.is_ascii_alphanumeric() || b"-._~".contains(byte);
    text.bytes()
        .map(|byte| if keep(&byte) { (byte as char).to_string() } else { format!("%{byte:02X}") })
        .collect()
}
