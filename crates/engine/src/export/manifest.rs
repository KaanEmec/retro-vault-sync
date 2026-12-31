//! The app's own record at a destination: which files it wrote, and what was in them.
//!
//! A text file with one line per file. A line is added just before a file gets its name, so a
//! stop at any moment leaves at most one unfinished copy, and the last line names it. Later
//! lines for the same path count as well, because the stop may have come before the rename.
//!
//! Its first line names the vault that wrote last and the token of that export, so a card that
//! was copied before a later export is told apart.

use super::Reason;
use crate::Result;
use crate::drive::within;
use crate::error::IoPath;
use crate::file_names::{FileSystem, key};
use crate::hash::{self, sha256_of};
use crate::identify::types::type_of;
use crate::progress::Progress;
use formats::paths::parent;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File, Metadata};
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Everything the app keeps for itself at a destination.
pub(super) const FOLDER: &str = ".retro-vault-sync";
const NAME: &str = "manifest.tsv";
const HEADER: &str = "retro-vault-sync manifest 3";
/// Its lines don't say which apps need a file.
const HEADER_2: &str = "retro-vault-sync manifest 2\t";
/// Its lines don't say which games a file is for either.
const OLD_HEADER: &str = "retro-vault-sync manifest 1\t";

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Entry {
    pub path: String,
    pub sha256: String,
    pub size: u64,
    /// Nanoseconds since 1970, or 0 when the file was not finished.
    pub mtime: u128,
    /// Fingerprint of what the bytes were made from.
    pub made_from: String,
    /// The games that the file is for, as in [`PlannedFile::games`](super::PlannedFile). Empty
    /// for a file without a game, and in older records.
    pub games: String,
    /// The ids of the apps at the destination that need the file, with a space between them.
    /// Empty in older records, where it can be any of them.
    pub apps: String,
}

impl Entry {
    /// Whether a file for these games may take the place of this one without a question. The app
    /// can have written it for another game, or out of another vault.
    pub fn is_for(&self, games: &str) -> bool {
        let is_known = |game| self.games.split(' ').any(|known| known == game);
        self.games.is_empty() || games.is_empty() || games.split(' ').any(is_known)
    }

    /// The apps that need the file. `None` when the record doesn't say.
    pub fn apps(&self) -> Option<impl Iterator<Item = &str> + Clone> {
        (!self.apps.is_empty()).then(|| self.apps.split(' '))
    }

    /// Whether this app may take the file as its own. Unknown counts as yes.
    pub fn serves(&self, app: &str) -> bool {
        self.apps().is_none_or(|mut apps| apps.any(|one| one == app))
    }
}

/// `apps` with `app` as well, in order. Unknown stays unknown, as any app can need the file.
pub(super) fn with_app(apps: &str, app: &str) -> String {
    if apps.is_empty() {
        return String::new();
    }
    let mut all: Vec<&str> = apps.split(' ').filter(|one| !one.is_empty()).collect();
    all.push(app);
    all.sort_unstable();
    all.dedup();
    all.join(" ")
}

pub(super) struct Manifest {
    path: PathBuf,
    root: PathBuf,
    rules: Vec<FileSystem>,
    entries: HashMap<String, Vec<Entry>>,
    last: Option<String>,
    log: Option<File>,
    /// Of the export that wrote last. Records of earlier versions have none.
    token: Option<String>,
}

/// The first line of the app's record at a destination.
#[derive(Debug, PartialEq)]
pub(super) enum Header {
    Missing,
    Unreadable,
    Written { vault: String, token: Option<String> },
}

/// Reads only the first line, because a record can have a million.
pub(super) fn header(root: &Path) -> Header {
    let Ok(path) = within(root, FOLDER).map(|folder| folder.join(NAME)) else {
        return Header::Unreadable;
    };
    let file = match File::open(&path) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Header::Missing,
        Err(_) => return Header::Unreadable,
    };
    let mut line = String::new();
    match BufReader::new(file.take(4096)).read_line(&mut line) {
        Ok(_) if line.ends_with('\n') => parse_header(line.trim_end_matches('\n')),
        _ => Header::Unreadable,
    }
}

fn parse_header(line: &str) -> Header {
    let rest = line.strip_prefix(&format!("{HEADER}\t"));
    let rest =
        rest.or_else(|| line.strip_prefix(HEADER_2)).or_else(|| line.strip_prefix(OLD_HEADER));
    let Some(rest) = rest else { return Header::Unreadable };
    let mut fields = rest.split('\t').map(String::from);
    let vault = fields.next().unwrap_or_default();
    Header::Written { vault, token: fields.next().filter(|token| !token.is_empty()) }
}

#[derive(Debug, PartialEq)]
pub(super) enum Owner<'a> {
    /// The app wrote these bytes.
    App(&'a Entry),
    /// Not ours, or changed since.
    Someone,
}

impl Owner<'_> {
    /// Why this file stays until the person says otherwise.
    pub fn reason(&self) -> Reason {
        match self {
            Owner::App(_) => Reason::OtherGame,
            Owner::Someone => Reason::ChangedThere,
        }
    }
}

impl Manifest {
    pub fn load(root: &Path, rules: &[FileSystem]) -> Result<Manifest> {
        let path = within(root, FOLDER)?.join(NAME);
        let text = match fs::read(&path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e).at(path),
        };
        let mut manifest = Manifest {
            path,
            root: root.to_path_buf(),
            rules: rules.to_vec(),
            entries: HashMap::new(),
            last: None,
            log: None,
            token: None,
        };
        // A line without its end was cut by a stop, and its file was never started.
        let complete = text.rfind('\n').map_or("", |end| &text[..end]);
        let version = match complete {
            _ if complete.starts_with(OLD_HEADER) => 1,
            _ if complete.starts_with(HEADER_2) => 2,
            _ => 3,
        };
        if let Some(Header::Written { token, .. }) = complete.lines().next().map(parse_header) {
            manifest.token = token;
        }
        for entry in complete.lines().skip(1).filter_map(|line| parse(line, version)) {
            manifest.add(entry);
        }
        Ok(manifest)
    }

    fn add(&mut self, entry: Entry) {
        self.last = Some(entry.path.clone());
        self.entries.entry(key(&entry.path, &self.rules)).or_default().push(entry);
    }

    /// Whether the file that is there now has bytes from the app. The time and size are
    /// enough when both are as they were left. Otherwise the file is read.
    pub fn owner(
        &self,
        path: &str,
        place: &Path,
        found: &Metadata,
        progress: &dyn Progress,
    ) -> Result<Owner<'_>> {
        let Some(entries) = self.entries.get(&key(path, &self.rules)) else {
            return Ok(Owner::Someone);
        };
        let time = mtime(found);
        let same_size = || entries.iter().rev().filter(|entry| entry.size == found.len());
        if let Some(entry) = same_size().find(|entry| entry.mtime != 0 && entry.mtime == time) {
            return Ok(Owner::App(entry));
        }
        if same_size().next().is_none() {
            return Ok(Owner::Someone);
        }
        let sha256 = hash::sha256(place, progress)?;
        Ok(same_size().find(|entry| entry.sha256 == sha256).map_or(Owner::Someone, Owner::App))
    }

    /// The newest file that the app put at this path, whatever became of it.
    pub fn newest_of_all(&self) -> impl Iterator<Item = &Entry> {
        self.entries.values().filter_map(|entries| entries.last())
    }

    pub fn newest(&self, path: &str) -> Option<&Entry> {
        self.entries.get(&key(path, &self.rules))?.last()
    }

    /// How many of these games also have a file from the app beside the one at their path, with the
    /// same type. An export under a new name leaves the older file there.
    pub fn games_under_other_names(&self, games: &[(&str, &str)]) -> usize {
        if self.entries.is_empty() {
            return 0;
        }
        let place = |path: &str| (key(parent(path), &self.rules), type_of(path));
        let names: HashSet<String> = games.iter().map(|(_, path)| key(path, &self.rules)).collect();
        let games: HashMap<&str, _> =
            games.iter().map(|(game, path)| (*game, place(path))).collect();
        let older = self.entries.iter().filter(|(name, _)| !names.contains(*name));
        let mut found = HashSet::new();
        for entry in older.filter_map(|(_, entries)| entries.last()) {
            let is_beside =
                |game: &&str| games.get(game).is_some_and(|at| *at == place(&entry.path));
            let beside: Vec<&str> = entry.games.split(' ').filter(is_beside).collect();
            let is_there = || {
                let file = fs::metadata(self.root.join(&entry.path));
                file.is_ok_and(|file| file.is_file() && file.len() == entry.size)
            };
            if !beside.is_empty() && is_there() {
                found.extend(beside);
            }
        }
        found.len()
    }

    /// Starts adding lines. Another vault may have written here before, and its lines stay.
    /// `token` is that of this export.
    pub fn open(&mut self, vault: &str, token: Option<&str>) -> Result<()> {
        self.remove_unfinished()?;
        self.token = token.filter(|token| !token.is_empty()).map(String::from);
        let folder = within(&self.root, FOLDER)?;
        create_folders(&folder)?;
        // Without half a line at the end, and with this vault's name.
        self.save(vault)?;
        self.log = Some(File::options().append(true).open(&self.path).at(&self.path)?);
        Ok(())
    }

    /// Notes what a file is about to become.
    pub fn intend(&mut self, entry: Entry) -> Result<()> {
        if let Some(log) = &mut self.log {
            log.write_all(line(&entry).as_bytes()).at(&self.path)?;
        }
        self.add(entry);
        Ok(())
    }

    /// Notes that the person gave up a file for these games. It goes like one of the app's own,
    /// also when the export stops before that, and stays if anyone changes it until then.
    pub fn adopt(&mut self, path: &str, place: &Path, games: &str, app: &str) -> Result<()> {
        let Ok(found) = fs::metadata(place) else { return Ok(()) };
        let (size, mtime) = (found.len(), mtime(&found));
        let (sha256, made_from) = (String::new(), String::new());
        let (games, apps) = (games.into(), app.into());
        self.intend(Entry { path: path.into(), sha256, size, mtime, made_from, games, apps })
    }

    /// Notes that this app needs the file that the app put at this path, too.
    pub fn note_app(&mut self, path: &str, app: &str) {
        let newest = self.entries.get_mut(&key(path, &self.rules)).and_then(|all| all.last_mut());
        if let Some(entry) = newest.filter(|entry| !entry.serves(app)) {
            entry.apps = with_app(&entry.apps, app);
        }
    }

    /// The file is in place. Only the newest line still counts.
    pub fn finished(&mut self, path: &str, found: &Metadata) {
        if let Some(entries) = self.entries.get_mut(&key(path, &self.rules)) {
            entries.drain(..entries.len().saturating_sub(1));
            entries.iter_mut().for_each(|entry| entry.mtime = mtime(found));
        }
    }

    /// Makes the drive keep everything it was given, this record with the rest.
    pub fn sync(&self) -> Result<()> {
        self.log.as_ref().map_or(Ok(()), |log| log.sync_all().at(&self.path))
    }

    /// Whether the app itself put a file at this place, whatever became of it.
    pub fn has(&self, place: &Path) -> bool {
        self.relative(place).is_some_and(|path| self.entries.contains_key(&key(&path, &self.rules)))
    }

    /// The path of a file below the destination, as the record has it.
    pub fn relative(&self, place: &Path) -> Option<String> {
        Some(place.strip_prefix(&self.root).ok()?.to_str()?.replace('\\', "/"))
    }

    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    pub fn forget(&mut self, path: &str) {
        self.entries.remove(&key(path, &self.rules));
    }

    /// Writes the whole record again, without lines that no longer count, and ends adding lines.
    pub fn save(&mut self, vault: &str) -> Result<()> {
        let mut entries: Vec<&Entry> = self.entries.values().flatten().collect();
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        let lines: String = entries.into_iter().map(line).collect();
        let new = self.path.with_extension("new");
        let mut file = create(&new)?;
        let token = self.token.as_ref().map(|token| format!("\t{token}")).unwrap_or_default();
        file.write_all(format!("{HEADER}\t{vault}{token}\n{lines}").as_bytes()).at(&new)?;
        file.sync_all().at(&new)?;
        remove_companion(&new);
        // On FAT32 and exFAT, Windows replaces no file that is open.
        self.log = None;
        fs::rename(&new, &self.path).at(&self.path)
    }

    /// The copy that a stop left behind, if there is one.
    pub fn unfinished(&self) -> Result<Option<(PathBuf, u64)>> {
        let Some(path) = &self.last else { return Ok(None) };
        let copy = temporary(&within(&self.root, path)?, path);
        Ok(fs::symlink_metadata(&copy).ok().map(|found| (copy, found.len())))
    }

    pub fn remove_unfinished(&self) -> Result<()> {
        match self.unfinished()? {
            Some((copy, _)) => fs::remove_file(&copy).at(copy),
            None => Ok(()),
        }
    }
}

/// The name of a file while it is copied. It lies in the same folder, so that giving it its
/// real name is one step on every drive.
pub(super) fn temporary(place: &Path, path: &str) -> PathBuf {
    let name = &sha256_of(path)[..16];
    place.with_file_name(format!(".rvs-{name}.part"))
}

/// Opens an empty file under a name that only the app uses. What a stop left there goes first.
/// A link that someone put there would lead the bytes to another file.
pub(super) fn create(path: &Path) -> Result<File> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e).at(path),
        _ => File::create_new(path).at(path),
    }
}

/// On FAT32 and exFAT, macOS keeps what it notes about a file or folder in a second file, and
/// handhelds list that as a game.
fn companion(place: &Path) -> PathBuf {
    let name = place.file_name().unwrap_or_default().to_string_lossy();
    place.with_file_name(format!("._{name}"))
}

/// Call this while our file still has its temporary name. So the companion of someone's file is
/// never touched.
pub(super) fn remove_companion(copy: &Path) {
    if cfg!(target_os = "macos") {
        let _ = fs::remove_file(companion(copy));
    }
}

pub(super) fn create_folders(folder: &Path) -> Result<()> {
    let is_new = |folder: &&Path| !folder.exists();
    let mut new: Vec<&Path> = folder.ancestors().take_while(is_new).collect();
    new.retain(|folder| !companion(folder).exists());
    fs::create_dir_all(folder).at(folder)?;
    new.into_iter().for_each(remove_companion);
    Ok(())
}

pub(super) fn mtime(found: &Metadata) -> u128 {
    let time = found.modified().ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    time.map_or(0, |time| time.as_nanos())
}

fn line(entry: &Entry) -> String {
    let Entry { path, sha256, size, mtime, made_from, games, apps } = entry;
    format!("{sha256}\t{size}\t{mtime}\t{made_from}\t{games}\t{apps}\t{path}\n")
}

/// A line of a record of this version.
fn parse(line: &str, version: u8) -> Option<Entry> {
    let mut cells = line.splitn(4 + usize::from(version), '\t');
    let mut newer = |since: u8| match version >= since {
        true => cells.next().map(String::from),
        false => Some(String::new()),
    };
    Some(Entry {
        sha256: newer(1)?,
        size: newer(1)?.parse().ok()?,
        mtime: newer(1)?.parse().ok()?,
        made_from: newer(1)?,
        games: newer(2)?,
        apps: newer(3)?,
        path: newer(1).filter(|path| !path.is_empty())?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_only_free_for_the_games_that_it_was_written_for() {
        let (kite, orbit) = ("vault/1/2026-12-30T01:02:03Z", "vault/2/2026-12-30T01:02:03Z");
        let both = format!("{kite} {orbit}");
        let of = |games: &str| Entry {
            path: "Orbit.png".into(),
            sha256: String::new(),
            size: 0,
            mtime: 0,
            made_from: String::new(),
            games: games.into(),
            apps: String::new(),
        };
        assert!(of(kite).is_for(kite) && of(&both).is_for(orbit) && of(kite).is_for(&both));
        // The id was used again after a restore from a backup, or in another vault.
        let others = ["vault/1/2026-12-31T01:02:03Z", "other/1/2026-12-30T01:02:03Z", orbit];
        others.iter().for_each(|other| assert!(!of(kite).is_for(other), "{other}"));
        // A file without a game, and one from an older record.
        assert!(of(kite).is_for("") && of("").is_for(kite));
    }

    #[test]
    fn an_older_record_is_read_and_written_again_with_all_its_files() {
        let card = tempfile::tempdir().unwrap();
        let old = "retro-vault-sync manifest 1\tvault\naa\t5\t7\tbb\tROMs/gba/Orbit.gba\n";
        fixtures::write(card.path(), ".retro-vault-sync/manifest.tsv", old.as_bytes());
        for _ in 0..2 {
            let mut manifest = Manifest::load(card.path(), &[]).unwrap();
            let entry = manifest.newest("ROMs/gba/Orbit.gba").unwrap();
            assert_eq!((entry.size, &*entry.made_from, &*entry.games), (5, "bb", ""));
            manifest.open("vault", Some("token")).unwrap();
        }
        assert_eq!(Manifest::load(card.path(), &[]).unwrap().token(), Some("token"));
        let written = Header::Written { vault: "vault".into(), token: Some("token".into()) };
        assert_eq!(header(card.path()), written);
    }

    #[test]
    fn a_record_of_the_last_version_is_read_and_its_files_stay_those_of_any_app() {
        let card = tempfile::tempdir().unwrap();
        let game = "vault/1/2026-12-30T01:02:03Z";
        // The last line is that of a file whose name Windows can look for, as it does when the
        // record is opened.
        let old = format!(
            "retro-vault-sync manifest 2\tvault\n\
             aa\t5\t7\tbb\t{game}\tA\tb.gba\n\
             cc\t5\t7\tdd\t{game}\tC.gba\n"
        );
        fixtures::write(card.path(), ".retro-vault-sync/manifest.tsv", old.as_bytes());
        let mut manifest = Manifest::load(card.path(), &[]).unwrap();
        let entry = manifest.newest("A\tb.gba").unwrap();
        assert_eq!((&*entry.games, entry.apps().is_none()), (game, true));
        assert!(entry.serves("es-de-linux") && entry.serves("retroarch-linux"));
        manifest.note_app("A\tb.gba", "retroarch-linux");
        manifest.note_app("A\tb.gba", "es-de-linux");
        manifest.note_app("A\tb.gba", "retroarch-linux");
        manifest.open("vault", None).unwrap();
        let manifest = Manifest::load(card.path(), &[]).unwrap();
        let entry = manifest.newest("A\tb.gba").unwrap();
        // Any app can need it still.
        assert_eq!((&*entry.games, &*entry.apps), (game, ""));
        assert!(entry.serves("batocera"));
        assert_eq!(with_app("", "batocera"), "");
        assert_eq!(with_app("retroarch-linux", "batocera"), "batocera retroarch-linux");
    }

    #[test]
    fn a_header_is_read_only_as_the_app_writes_it() {
        let old = Header::Written { vault: "vault".into(), token: None };
        assert_eq!(parse_header("retro-vault-sync manifest 1\tvault"), old);
        assert_eq!(parse_header("retro-vault-sync manifest 2\tvault\t"), old);
        assert_eq!(parse_header("retro-vault-sync manifest 20\tvault\tx"), Header::Unreadable);
        let card = tempfile::tempdir().unwrap();
        assert_eq!(header(card.path()), Header::Missing);
        fixtures::write(card.path(), ".retro-vault-sync/manifest.tsv", b"\xff\xfe\n");
        assert_eq!(header(card.path()), Header::Unreadable);
    }
}
