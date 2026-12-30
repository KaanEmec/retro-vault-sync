//! Asking sites online for artwork and details (E22), following the client rules of
//! `files/retro-gaming/providers.md`. A site is asked only after the person agreed to what it is
//! sent. Keys come from the computer's key store. The site's answers set the pace, and when it
//! asks to wait, nothing is sent until then. Games wait in one queue per site.
//!
//! The person's answers and the waits belong to this computer and its connection, so they stay
//! in `online-sources.json` in the app's settings folder: a vault gets copied and shared. The
//! queues and the misses name games of a vault, so they are in its catalog and move with it.

mod keys;
#[cfg(test)]
mod tests;

pub use keys::{Keys, SystemKeys};

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use formats::model::{Provided, utc};
use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::error::IoPath;
use crate::progress::Progress;
use crate::reference::database_download::agent;
use crate::{Error, Result};

/// Each console's ids at the sites, checked against their lists by `data/build/online_ids.py`.
const IDS: &str = include_str!("../../../data/online-ids.tsv");

/// Larger answers are refused. Far above a picture at its original size.
const MAX_ANSWER: u64 = 64 << 20;

/// How long a site that asks to wait without saying how long is left alone, in seconds.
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
    /// site, if they gave one) and `app-version`. Never a path or the names of the person or the
    /// computer.
    pub sends: &'static [&'static str],
    /// Goes with every value from the site.
    pub licence: &'static str,
    /// Parameters of the person's own login, from the key store. Left out when not given.
    pub keys: &'static [&'static str],
    /// Parameters of the app's developer login, from the environment of the build. The public
    /// code has none, and without them the site is off.
    pub developer: &'static [(&'static str, Option<&'static str>)],
}

pub const LIBRETRO_THUMBNAILS: Site = Site {
    id: "libretro-thumbnails",
    name: "libretro thumbnails",
    sends: &["game-names", "consoles", "app-version"],
    licence: "No licence stated. The pictures are scans of covers and screens, whose copyright \
              stays with their owners.",
    keys: &[],
    developer: &[],
};

pub const SCREENSCRAPER: Site = Site {
    id: "screenscraper",
    name: "ScreenScraper",
    sends: &[
        "checksums",
        "sizes",
        "file-names",
        "game-names",
        "consoles",
        "account",
        "app-version",
    ],
    licence: "CC BY-NC-SA 4.0, by ScreenScraper and its contributors. Pictures keep the \
              copyright of their owners.",
    keys: &["ssid", "sspassword"],
    developer: &[
        ("devid", option_env!("RVS_SCREENSCRAPER_DEVID")),
        ("devpassword", option_env!("RVS_SCREENSCRAPER_DEVPASSWORD")),
    ],
};

pub const SITES: [&Site; 2] = [&LIBRETRO_THUMBNAILS, &SCREENSCRAPER];

impl Site {
    /// Whether this copy of the app can ask the site at all.
    pub fn is_available(&self) -> bool {
        self.developer.iter().all(|(_, value)| value.is_some())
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
    /// When each site was last asked, for the pace.
    last: Mutex<HashMap<&'static str, Instant>>,
}

impl Online {
    /// `settings` is the app's settings folder on this computer.
    pub fn new(settings: &Path, keys: Box<dyn Keys>) -> Online {
        Online {
            file: settings.join("online-sources.json"),
            keys,
            writing: Mutex::default(),
            last: Mutex::default(),
        }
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

    /// Until when, in seconds since 1970, the site asked not to be asked.
    pub fn waits_until(&self, site: &Site) -> Result<Option<u64>> {
        let until = self.state(site)?.wait_until;
        Ok((until > seconds(SystemTime::now())).then_some(until))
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

    /// Asks the site with a GET of `url` and `query`, to which the keys are added. Refused before
    /// the person agreed, while the site asked to wait, and for a value that holds a path or the
    /// name of the person or the computer. When the site answers that it is asked too often, it
    /// is left alone as long as it says, and the error is [`Error::Wait`].
    pub fn get(&self, site: &Site, url: &str, query: &[(&str, &str)]) -> Result<Reply> {
        if !site.is_available() {
            let why = format!("This copy of the app has no developer login for {}.", site.name);
            return Err(Error::Refused(why));
        }
        if self.asked(site)? != Some(true) {
            let why = format!("{} is asked only after you agree to what it is sent.", site.name);
            return Err(Error::Refused(why));
        }
        check_private(site, url, query)?;
        let secrets = self.secrets(site)?;
        let mut last = lock(&self.last);
        if let Some(until) = self.waits_until(site)? {
            return Err(Error::Wait { site: site.name.into(), until });
        }
        let pace = self.state(site)?.per_minute.filter(|n| *n > 0);
        if let (Some(per_minute), Some(last)) = (pace, last.get(site.id)) {
            std::thread::sleep(
                (Duration::from_secs(60) / per_minute).saturating_sub(last.elapsed()),
            );
        }
        let mut request = agent(url)?.get(url);
        let keys = secrets.iter().map(|(name, value)| (*name, value.as_str()));
        for (name, value) in query.iter().copied().chain(keys) {
            request = request.query(name, value);
        }
        let sent = request.config().http_status_as_error(false).build().call();
        last.insert(site.id, Instant::now());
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
        let body = response.body_mut().with_config().limit(MAX_ANSWER).read_to_vec();
        let body = body.map_err(|e| unreachable(&e))?;
        Ok(Reply { status, body: hide(&body, &secrets) })
    }

    /// The developer login and the person's keys, as query parameters.
    fn secrets(&self, site: &Site) -> Result<Vec<(&'static str, String)>> {
        let developer = site.developer.iter();
        let mut secrets: Vec<_> = developer
            .filter_map(|(name, value)| Some((*name, value.as_ref()?.to_string())))
            .collect();
        for name in site.keys {
            if let Some(value) = self.keys.get(site.id, name)? {
                secrets.push((*name, value));
            }
        }
        Ok(secrets)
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
#[derive(Debug, PartialEq)]
pub enum Finished {
    All,
    /// The site asked not to be asked before this, in seconds since 1970. The rest waits.
    WaitsUntil(u64),
}

/// Looks up the games in a site's queue, oldest first, with `look_up`. A game leaves the queue
/// when `look_up` succeeds. The run ends early when the site asks to wait; the game that it was
/// asked about stays first.
pub fn work_through(
    catalog: &Catalog,
    online: &Online,
    site: &Site,
    progress: &dyn Progress,
    mut look_up: impl FnMut(i64) -> Result<()>,
) -> Result<Finished> {
    let queued = catalog.queued_lookups(site.id)?;
    for (done, release) in queued.iter().enumerate() {
        progress.check()?;
        if let Some(until) = online.waits_until(site)? {
            return Ok(Finished::WaitsUntil(until));
        }
        progress.report("lookup", done as u64, queued.len() as u64, "");
        match look_up(*release) {
            Ok(()) => catalog.finish_lookup(site.id, *release)?,
            Err(Error::Wait { until, .. }) => return Ok(Finished::WaitsUntil(until)),
            Err(error) => return Err(error),
        }
    }
    Ok(Finished::All)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whole seconds since 1970, rounded up, so that a wait is never cut short.
fn seconds(time: SystemTime) -> u64 {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    since.as_secs() + u64::from(since.subsec_nanos() > 0)
}

/// Refuses a request with a path in a value, or with the home folder, the person's user name or
/// the computer's name anywhere in it.
fn check_private(site: &Site, url: &str, query: &[(&str, &str)]) -> Result<()> {
    let values = || query.iter().map(|(_, value)| value.to_lowercase());
    let address = decoded(url).to_lowercase();
    let home = std::env::home_dir().map(|home| home.to_string_lossy().to_lowercase());
    let personal = personal_names();
    let path = values().any(|value| value.contains(['/', '\\']))
        || home.is_some_and(|home| home.len() > 1 && address.contains(&home));
    let named = std::iter::once(address)
        .chain(values())
        .any(|text| personal.iter().any(|name| names(&text, name)));
    if path || named {
        return Err(Error::Refused(format!(
            "A request to {} would have sent a path, your user name or the computer's name, \
             so it wasn't sent.",
            site.name
        )));
    }
    Ok(())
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

/// Whether `text` has `name` with no letter or digit right before or after it.
fn names(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + name.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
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

/// Takes the keys out of an answer or a message, because a server may repeat the request in it.
/// A user name is taken out only where it follows its parameter, as in `ssid=name`, so that a
/// title with the same word stays whole.
fn hide(text: &[u8], secrets: &[(&str, String)]) -> Vec<u8> {
    let mut text = text.to_vec();
    for (name, value) in secrets.iter().filter(|(_, value)| !value.is_empty()) {
        for value in [value.clone(), encoded(value)] {
            let hidden = format!("{name}=(hidden)");
            text = replace(&text, format!("{name}={value}").as_bytes(), hidden.as_bytes());
            if name.contains("password") {
                text = replace(&text, value.as_bytes(), b"(hidden)");
            }
        }
    }
    text
}

/// As a URL carries it: every byte but letters, digits and `-._~` as `%XX`.
fn encoded(text: &str) -> String {
    let keep = |byte: &u8| byte.is_ascii_alphanumeric() || b"-._~".contains(byte);
    text.bytes()
        .map(|byte| if keep(&byte) { (byte as char).to_string() } else { format!("%{byte:02X}") })
        .collect()
}

fn replace(text: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        if text[at..].starts_with(from) {
            out.extend_from_slice(to);
            at += from.len();
        } else {
            out.push(text[at]);
            at += 1;
        }
    }
    out
}
