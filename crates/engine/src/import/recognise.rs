//! Recognises games by their bytes. That reads every file once, so it runs after the import,
//! in the background, and goes on where it stopped.

use super::arcade;
use crate::arcade_list;
use crate::catalog::Catalog;
use crate::catalog::edits::Imported;
use crate::catalog::files::{FileHash, StoredFile, members};
use crate::catalog::matches::{ANSWER, Match};
use crate::catalog::questions::{DATABASE_UPDATE, NewQuestion, Proposal};
use crate::catalog::releases::{Part, Release, Role};
use crate::catalog::search::{Filter, Sort};
use crate::group::discs::is_descriptor;
use crate::hash::{self, HEADERLESS, RAW};
use crate::identify::content::sniff;
use crate::identify::types;
use crate::progress::Progress;
use crate::reference::{self, Evidence, Fingerprint, Reference};
use crate::scan::{FoundFile, archive};
use crate::vault::Vault;
use crate::{Error, Result};
use formats::arcade::{Differences, Entry, SetList, has_sets};
use formats::model::{Field, Fields};
use formats::names::title_key;
use formats::paths::file_stem;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};

const STEP: usize = 64;
/// How long finished work may wait before it is stored. Storing takes longer than reading a
/// small file.
const PAUSE: Duration = Duration::from_secs(1);

/// Reads the game files whose hashes aren't complete yet, and looks up their games. Call it
/// after an import, when the app starts, and after the game database changed. It returns
/// `Error::Cancelled` when it was stopped; what it did so far is kept.
pub fn recognise(vault: &Vault, reference: &Reference, progress: &dyn Progress) -> Result<()> {
    let catalog = &vault.catalog;
    let databases = ids(vault, reference)?;
    look_up_again(vault, reference, progress)?;
    let mut after = 0;
    loop {
        let files = catalog.files_without_hashes(after, STEP)?;
        let Some(last) = files.last() else { return Ok(()) };
        after = last.id;
        let mut read = Vec::new();
        let mut since = Instant::now();
        let mut result = Ok(());
        for file in &files {
            match progress.check().and_then(|()| hashes(vault, file, progress)) {
                Ok(Some(hashes)) => read.push((file.id, hashes)),
                // A file that is gone or broken is the health check's matter.
                Ok(None) => {}
                Err(stop) => {
                    result = Err(stop);
                    break;
                }
            }
            if since.elapsed() > PAUSE {
                keep(vault, reference, &databases, &std::mem::take(&mut read))?;
                since = Instant::now();
            }
        }
        keep(vault, reference, &databases, &read)?;
        result?;
    }
}

/// Looks up the games that weren't looked up in every database yet, without reading files.
/// Right after a database was added or updated, this says which games it would match
/// differently, as questions of [`DATABASE_UPDATE`].
pub fn look_up_again(vault: &Vault, reference: &Reference, progress: &dyn Progress) -> Result<()> {
    let catalog = &vault.catalog;
    let databases = ids(vault, reference)?;
    let releases =
        if databases.is_empty() { Vec::new() } else { catalog.releases_to_look_up(&databases)? };
    for (index, chunk) in releases.chunks(STEP).enumerate() {
        progress.check()?;
        progress.report("recognise", (index * STEP) as u64, releases.len() as u64, "");
        catalog.batch(|| look_up(vault, reference, &databases, chunk))?;
    }
    Ok(())
}

/// One for each database, and one for the arcade list that the person chose.
fn ids(vault: &Vault, reference: &Reference) -> Result<Vec<String>> {
    let mut ids = reference.ids()?;
    ids.extend(arcade_list::id(&vault.catalog)?);
    Ok(ids)
}

/// Stores the hashes of files, and looks up the games that use them.
fn keep(
    vault: &Vault,
    reference: &Reference,
    databases: &[String],
    read: &[(i64, Vec<FileHash>)],
) -> Result<()> {
    let catalog = &vault.catalog;
    catalog.batch(|| {
        for (file, hashes) in read {
            catalog.set_hashes(*file, hashes)?;
        }
        let files: Vec<i64> = read.iter().map(|(file, _)| *file).collect();
        let users = catalog.releases_with_files(&files)?;
        let users: BTreeSet<i64> = users.into_iter().map(|(_, release)| release).collect();
        look_up(vault, reference, databases, &Vec::from_iter(users))
    })
}

fn hashes(
    vault: &Vault,
    file: &StoredFile,
    progress: &dyn Progress,
) -> Result<Option<Vec<FileHash>>> {
    let Ok(path) = vault.resolve(&file.path) else { return Ok(None) };
    let Ok(about) = fs::metadata(&path) else { return Ok(None) };
    let is_archive = archive::is_archive(&file.path);
    let scanned = FoundFile {
        path: file.path.clone(),
        size: about.len(),
        modified: about.modified().unwrap_or(UNIX_EPOCH),
        link_to: None,
        members: is_archive.then(|| archive::list(&path).ok()).flatten(),
    };
    match hash::full(&path, &scanned, progress) {
        Ok(hashes) => Ok(Some(hashes)),
        Err(Error::Cancelled) => Err(Error::Cancelled),
        Err(_) => Ok(None),
    }
}

/// Looks for the games in the game database: by content, by the serial on a disc, then by
/// name. A similar name is only worth a question. Each game is looked up once in the
/// `databases`, and again when one is added.
fn look_up(
    vault: &Vault,
    reference: &Reference,
    databases: &[String],
    releases: &[i64],
) -> Result<()> {
    let catalog = &vault.catalog;
    if databases.is_empty() {
        return Ok(());
    }
    let known = catalog.matches(releases)?;
    // Looked up before in other databases, or other versions: a database changed.
    let seen = catalog.looked_up(releases)?;
    let releases = catalog.releases(releases)?;
    let is_known = |id: i64| known.get(&id).is_some_and(|found| found.verified);
    // This changes no title and no detail, so nobody is asked.
    let sets = releases.iter().filter(|r| has_sets(&r.system) && !is_known(r.id)).collect();
    for (release, found) in arcade_sets(vault, reference, true, sets)? {
        if known.get(&release) != Some(&found) {
            catalog.set_match(release, &found)?;
        }
    }
    for release in releases {
        if is_known(release.id) || has_sets(&release.system) {
            catalog.set_looked_up(release.id, databases)?;
            continue;
        }
        let Some(hashes) = read_hashes(catalog, &release)? else { continue };
        let found = find(vault, reference, &release, &hashes)?;
        let stored = known.get(&release.id);
        if seen.contains(&release.id) {
            catalog.forget_database_updates(release.id)?;
        }
        match found {
            // After a database changed, nothing changes before the person's yes, which Settings
            // asks for, also for a match that the person chose (D-103, D-104).
            Some(found)
                if seen.contains(&release.id)
                    && stored.is_none_or(|stored| !is_entry(stored, &found)) =>
            {
                ask_update(catalog, release.id, &found)?;
            }
            // A database sets the title only while it is the guess from the file name. Another
            // match, or an answer of the person, is never replaced without a yes.
            Some(found) if stored.is_none() && !catalog.answered_title(release.id)? => {
                store(catalog, release.id, &found)?;
            }
            Some(found) if title_key(release.title()) == title_key(&found.title) => {
                // The person's yes to this entry stays until its content proves it.
                let answered = stored.is_some_and(|stored| {
                    stored.algo == ANSWER && is_entry(stored, &found) && found.by == Evidence::Name
                });
                if stored.is_none_or(|stored| !stored.verified) && !answered {
                    catalog.set_match(release.id, &match_of(&found))?;
                }
            }
            Some(found) if stored.is_some_and(|stored| is_entry(stored, &found)) => {}
            Some(found) => ask_title(catalog, &release, &found, DATABASE_MATCH)?,
            None => {
                let similar = reference.similar(&release.system, name_of(&release))?;
                if let Some((similar, _)) = similar.first() {
                    ask_title(catalog, &release, similar, FILE_NAME_MATCH)?;
                }
            }
        }
        catalog.set_looked_up(release.id, databases)?;
    }
    Ok(())
}

/// What the arcade lists say of arcade games, by the checksums that the catalog has of the files
/// in each archive. A game whose archive wasn't read or can't be read is known by its name, and
/// so is one that is a disk image. With `chosen`, the list that the person chose goes first.
fn arcade_sets(
    vault: &Vault,
    reference: &Reference,
    chosen: bool,
    games: Vec<&Release>,
) -> Result<Vec<(i64, Match)>> {
    if games.is_empty() {
        return Ok(Vec::new());
    }
    let compared = Compared::read(vault, reference, chosen, games)?;
    let lists = compared.lists();
    let sets = compared.sets.iter();
    Ok(sets
        .filter_map(|(game, set, files)| Some((*game, arcade::compare(&lists, set, files)?)))
        .collect())
}

/// What the archive of an arcade game lacks of the set that it is named like. `None` when no list
/// can tell, such as one that an earlier version of the app read.
pub fn set_differences(
    vault: &Vault,
    reference: &Reference,
    game: &Release,
) -> Result<Option<Differences>> {
    let compared = Compared::read(vault, reference, true, vec![game])?;
    let Some((_, set, files)) = compared.sets.first() else { return Ok(None) };
    Ok(arcade::differences(&compared.lists(), set, files))
}

/// Arcade games with the lists that know them.
struct Compared {
    chosen: Option<Arc<SetList>>,
    databases: Vec<SetList>,
    /// Each game, the name of its set and the files in its archive.
    sets: Vec<(i64, String, Vec<Entry>)>,
}

impl Compared {
    fn read(
        vault: &Vault,
        reference: &Reference,
        chosen: bool,
        games: Vec<&Release>,
    ) -> Result<Compared> {
        let entry = |game: &Release| game.entry().or(game.parts.first()).cloned();
        let parts: Vec<(i64, Part)> =
            games.into_iter().filter_map(|game| Some((game.id, entry(game)?))).collect();
        let files: Vec<i64> = parts.iter().filter_map(|(_, p)| Some(p.file.as_ref()?.id)).collect();
        let hashes = vault.catalog.hashes(&files)?;
        let sets: Vec<(i64, String, Vec<Entry>)> = parts
            .into_iter()
            .map(|(game, part)| {
                let hashes = part.file.and_then(|file| hashes.get(&file.id));
                let files = hashes.map(|hashes| members(hashes)).unwrap_or_default();
                (game, file_stem(&part.name).to_lowercase(), files)
            })
            .collect();
        let names: Vec<String> = sets.iter().map(|(_, set, _)| set.clone()).collect();
        let chosen = if chosen { arcade_list::of(&vault.catalog)? } else { None };
        Ok(Compared { chosen, databases: reference.arcade_lists(&names)?, sets })
    }

    fn lists(&self) -> Vec<&SetList> {
        self.chosen.as_deref().into_iter().chain(&self.databases).collect()
    }
}

/// How many games of the vault a database knows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Known {
    pub games: usize,
    /// Those of them that it knows by their file name only.
    pub by_name: usize,
}

/// What the databases in `reference` know of the vault, whatever its games are matched with.
/// Nothing is stored. Games whose files weren't read yet count only by an arcade name.
pub fn count_known(vault: &Vault, reference: &Reference) -> Result<Known> {
    let catalog = &vault.catalog;
    let mut known = Known::default();
    let games = catalog.list_ids(&Filter::default(), Sort::Title, false)?;
    for chunk in games.chunks(STEP) {
        let (sets, games): (Vec<Release>, Vec<Release>) =
            catalog.releases(chunk)?.into_iter().partition(|game| has_sets(&game.system));
        let sets = arcade_sets(vault, reference, false, sets.iter().collect())?;
        let mut found: Vec<bool> = sets.iter().map(|(_, set)| !set.verified).collect();
        for game in games {
            let Some(hashes) = read_hashes(catalog, &game)? else { continue };
            let by = find(vault, reference, &game, &hashes)?.map(|found| found.by);
            found.extend(by.map(|by| by == Evidence::Name));
        }
        known.games += found.len();
        known.by_name += found.into_iter().filter(|by_name| *by_name).count();
    }
    Ok(known)
}

/// The entry of a game by its content, else by its name.
fn find(
    vault: &Vault,
    reference: &Reference,
    release: &Release,
    hashes: &HashMap<i64, Vec<FileHash>>,
) -> Result<Option<reference::Match>> {
    match by_content(vault, reference, release, hashes)? {
        Some(found) => Ok(Some(found)),
        None => reference.name(&release.system, name_of(release)),
    }
}

/// The name of the started file, without its type.
fn name_of(release: &Release) -> &str {
    file_stem(&release.entry().unwrap_or(&release.parts[0]).name)
}

/// The hashes of a game's files, `None` while some of them are still to be read.
fn read_hashes(
    catalog: &Catalog,
    release: &Release,
) -> Result<Option<HashMap<i64, Vec<FileHash>>>> {
    let files: Vec<i64> = release.parts.iter().filter_map(|p| Some(p.file.as_ref()?.id)).collect();
    let hashes = catalog.hashes(&files)?;
    let is_read = !files.is_empty() && files.iter().all(|file| is_read(hashes.get(file)));
    Ok(is_read.then_some(hashes))
}

fn is_read(hashes: Option<&Vec<FileHash>>) -> bool {
    hashes.is_some_and(|all| all.iter().any(|hash| hash.scope == RAW && hash.algo == "sha1"))
}

fn by_content(
    vault: &Vault,
    reference: &Reference,
    release: &Release,
    hashes: &HashMap<i64, Vec<FileHash>>,
) -> Result<Option<reference::Match>> {
    let system = Some(release.system.as_str());
    let files = || release.parts.iter().filter_map(|part| Some((part, part.file.as_ref()?)));
    if let [part] = &release.parts[..] {
        let hashes = part.file.as_ref().and_then(|file| hashes.get(&file.id));
        let forms = forms(hashes.map(Vec::as_slice).unwrap_or_default());
        if let Some(found) = reference.file(system, &both(&forms, RAW, HEADERLESS))? {
            return Ok(Some(found));
        }
        if let Some(found) = by_members(reference, system, &forms)? {
            return Ok(Some(found));
        }
    }
    let disc = files().filter_map(|(part, _)| part.disc).min();
    let on_disc = |part: &Part| part.disc == disc;
    let tracks: Vec<Fingerprint> = files()
        .filter(|(part, _)| on_disc(part) && part.role == Role::Track)
        .filter_map(|(_, file)| forms(&hashes[&file.id]).remove(RAW))
        .collect();
    let serial =
        files().filter(|(part, _)| on_disc(part)).find_map(|(_, file)| serial(vault, file));
    reference.disc(system, &tracks, serial.as_deref())
}

/// The game in an archive. Every file inside that could be a game must lead to the same one:
/// an archive with several games is none of them.
fn by_members(
    reference: &Reference,
    system: Option<&str>,
    forms: &BTreeMap<&str, Fingerprint>,
) -> Result<Option<reference::Match>> {
    let mut game: Option<reference::Match> = None;
    for name in forms.keys().filter_map(|scope| scope.strip_prefix("member:")) {
        let of_file = both(forms, &format!("member:{name}"), &format!("member-headerless:{name}"));
        match (reference.file(system, &of_file)?, &mut game) {
            (Some(found), None) => game = Some(found),
            (Some(found), Some(game)) if same_entry(&found, game) => {
                game.verified &= found.verified;
            }
            // Notes, pictures and cue sheets come along with a game.
            (None, _) if !types::is_game(&types::type_of(name)) || is_descriptor(name) => {}
            _ => return Ok(None),
        }
    }
    Ok(game)
}

fn same_entry(a: &reference::Match, b: &reference::Match) -> bool {
    (&a.source, &a.list, &a.entry) == (&b.source, &b.list, &b.entry)
}

/// The digests of a file and of the files in it, by scope.
pub(super) fn forms(hashes: &[FileHash]) -> BTreeMap<&str, Fingerprint> {
    let mut forms: BTreeMap<&str, Fingerprint> = BTreeMap::new();
    for hash in hashes {
        let form = forms.entry(&hash.scope).or_default();
        form.size = hash.size;
        match hash.algo.as_str() {
            "crc32" => form.crc32 = Some(hash.value.clone()),
            "md5" => form.md5 = Some(hash.value.clone()),
            "sha1" => form.sha1 = Some(hash.value.clone()),
            _ => {}
        }
    }
    forms
}

/// The stored bytes first, then the content as databases list it.
fn both(forms: &BTreeMap<&str, Fingerprint>, raw: &str, headerless: &str) -> Vec<Fingerprint> {
    [raw, headerless].iter().filter_map(|scope| forms.get(scope).cloned()).collect()
}

fn serial(vault: &Vault, file: &StoredFile) -> Option<String> {
    let mut content = fs::File::open(vault.resolve(&file.path).ok()?).ok()?;
    sniff(&mut content, file.size, &file.path)?.serial
}

/// A title that a similar file name suggests.
pub const FILE_NAME_MATCH: &str = "file-name-match";
/// Another title for a game that has one from a database or from the person's answer.
pub const DATABASE_MATCH: &str = "database-match";

fn is_entry(stored: &Match, found: &reference::Match) -> bool {
    (&stored.database, &stored.list, &stored.entry) == (&found.source, &found.list, &found.entry)
}

fn match_of(found: &reference::Match) -> Match {
    Match {
        database: found.source.clone(),
        list: found.list.clone(),
        version: found.version.clone(),
        entry: found.entry.clone(),
        algo: found.by.as_str().into(),
        verified: found.verified && !matches!(found.by, Evidence::Name | Evidence::Serial),
    }
}

/// The title, region and revision that a match gives.
fn guesses(found: &reference::Match) -> Fields {
    let guesses = [
        (Field::Title, Some(&found.title)),
        (Field::Region, found.region.as_ref()),
        (Field::Revision, found.revision.as_ref()),
    ];
    guesses.into_iter().filter_map(|(field, value)| Some((field, value?.clone()))).collect()
}

fn store(catalog: &Catalog, release: i64, found: &reference::Match) -> Result<()> {
    let values = guesses(found);
    catalog.batch(|| {
        catalog.set_match(release, &match_of(found))?;
        catalog.merge_fields(release, &Imported { source: None, values, raw: Fields::new() })?;
        Ok(())
    })
}

/// The same entry is asked about once, whatever the answer was: kept matches stay kept.
fn ask_update(catalog: &Catalog, release: i64, found: &reference::Match) -> Result<()> {
    let (source, list, entry) = (&found.source, &found.list, &found.entry);
    catalog.ask(&NewQuestion {
        group: DATABASE_UPDATE.into(),
        subject: format!("{DATABASE_UPDATE}:{release}:{source}:{list}:{entry}"),
        release: Some(release),
        proposal: Proposal::Match { matched: match_of(found), values: guesses(found) },
    })?;
    Ok(())
}

fn ask_title(
    catalog: &Catalog,
    release: &Release,
    similar: &reference::Match,
    group: &str,
) -> Result<()> {
    if title_key(release.title()) == title_key(&similar.title) {
        return Ok(());
    }
    let subject = match group {
        FILE_NAME_MATCH => format!("{group}:{}:{}", release.id, similar.entry),
        _ => format!("{group}:{}:{}:{}", release.id, similar.source, similar.entry),
    };
    catalog.ask(&NewQuestion {
        group: group.into(),
        subject,
        release: Some(release.id),
        proposal: Proposal::Field {
            field: Field::Title,
            value: similar.title.clone(),
            raw: None,
            source: None,
            matched: (group == DATABASE_MATCH).then(|| match_of(similar)),
        },
    })?;
    Ok(())
}
