//! Recognises games by their bytes. That reads every file once, so it runs after the import,
//! in the background, and goes on where it stopped.

use super::arcade::is_arcade;
use crate::catalog::Catalog;
use crate::catalog::edits::Imported;
use crate::catalog::files::{FileHash, StoredFile};
use crate::catalog::questions::{NewQuestion, Proposal};
use crate::catalog::releases::{Match, Part, Release, Role};
use crate::hash::{self, HEADERLESS, RAW};
use crate::identify::content::sniff;
use crate::progress::Progress;
use crate::reference::{self, Evidence, Fingerprint, Reference};
use crate::scan::{FoundFile, archive, file_name, stem};
use crate::vault::Vault;
use crate::{Error, Result};
use formats::model::{Field, Fields};
use formats::names::title_key;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::time::UNIX_EPOCH;

const STEP: usize = 64;

/// Reads the game files whose hashes aren't complete yet, and looks up their games. Call it
/// after an import, when the app starts, and after the game database changed. It returns
/// `Error::Cancelled` when it was stopped; what it did so far is kept.
pub fn recognise(vault: &Vault, reference: &Reference, progress: &dyn Progress) -> Result<()> {
    let catalog = &vault.catalog;
    if reference.is_available() {
        look_up_rest(vault, reference, progress)?;
    } else {
        // Files that are read now won't be looked up, so the next database starts over.
        catalog.look_up_all_again()?;
    }
    let mut after = 0;
    loop {
        let files = catalog.files_without_hashes(after, STEP)?;
        let Some(last) = files.last() else { return Ok(()) };
        after = last.id;
        for file in &files {
            progress.check()?;
            // A file that is gone or broken is the health check's matter.
            let Some(hashes) = hashes(vault, file, progress)? else { continue };
            // Together, because a file that has its hashes is never looked at again.
            catalog.batch(|| {
                catalog.set_hashes(file.id, &hashes)?;
                let users = catalog.releases_with_files(&[file.id])?;
                let users: Vec<i64> = users.into_iter().map(|(_, release)| release).collect();
                look_up(vault, reference, &users)
            })?;
        }
    }
}

/// Looks up all games that weren't looked up in this database yet. Games whose files are still
/// to be read get their turn after that.
fn look_up_rest(vault: &Vault, reference: &Reference, progress: &dyn Progress) -> Result<()> {
    let catalog = &vault.catalog;
    let database = fingerprint(reference)?;
    let releases = catalog.all_releases()?;
    loop {
        progress.check()?;
        // In one transaction, because the person may change these games meanwhile.
        let is_done = catalog.batch(|| {
            let start = catalog.looked_up(&database)?;
            let start = releases.partition_point(|id| *id <= start);
            let chunk = &releases[start..releases.len().min(start + STEP)];
            let Some(last) = chunk.last() else { return Ok(true) };
            progress.report("recognise", start as u64, releases.len() as u64, "");
            look_up(vault, reference, chunk)?;
            catalog.set_looked_up(&database, *last)?;
            Ok(false)
        })?;
        if is_done {
            return Ok(());
        }
    }
}

/// Another one for every database, and for every version of the app, which may look better.
fn fingerprint(reference: &Reference) -> Result<String> {
    let lists = reference.lists()?;
    let lists =
        lists.iter().map(|list| [&list.source, &list.name, &list.version].map(String::as_str));
    let text: Vec<String> = lists.map(|list| list.join("\t")).collect();
    Ok(hash::hex(&Sha256::digest(format!("{}\n{}", crate::VERSION, text.join("\n")))))
}

fn hashes(
    vault: &Vault,
    file: &StoredFile,
    progress: &dyn Progress,
) -> Result<Option<Vec<FileHash>>> {
    let path = vault.resolve(&file.path)?;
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
/// name. A similar name is only worth a question.
fn look_up(vault: &Vault, reference: &Reference, releases: &[i64]) -> Result<()> {
    let catalog = &vault.catalog;
    if !reference.is_available() {
        return Ok(());
    }
    let known = catalog.matches(releases)?;
    for release in catalog.releases(releases)? {
        let is_known = known.get(&release.id).is_some_and(|found| found.verified);
        // Arcade sets are known by their lists of files, which the import compares.
        if is_known || is_arcade(&release.system) {
            continue;
        }
        let files: Vec<i64> =
            release.parts.iter().filter_map(|p| Some(p.file.as_ref()?.id)).collect();
        let hashes = catalog.hashes(&files)?;
        // The rest of the game is still to be read.
        if files.is_empty() || !files.iter().all(|file| is_read(hashes.get(file))) {
            continue;
        }
        let name = stem(file_name(&release.entry().unwrap_or(&release.parts[0]).name));
        let found = match by_content(vault, reference, &release, &hashes)? {
            Some(found) => Some(found),
            None => reference.name(&release.system, name)?,
        };
        if let Some(found) = found {
            store(catalog, release.id, &found)?;
        } else if let Some((similar, _)) = reference.similar(&release.system, name)?.first() {
            ask_title(catalog, &release, similar)?;
        }
    }
    Ok(())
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
        let forms = part.file.as_ref().and_then(|file| hashes.get(&file.id)).map(|all| forms(all));
        if let Some(found) = reference.file(system, &forms.unwrap_or_default())? {
            return Ok(Some(found));
        }
    }
    let disc = files().filter_map(|(part, _)| part.disc).min();
    let on_disc = |part: &Part| part.disc == disc;
    let tracks: Vec<Fingerprint> = files()
        .filter(|(part, _)| on_disc(part) && part.role == Role::Track)
        .filter_map(|(_, file)| forms(&hashes[&file.id]).into_iter().next())
        .collect();
    let serial =
        files().filter(|(part, _)| on_disc(part)).find_map(|(_, file)| serial(vault, file));
    reference.disc(system, &tracks, serial.as_deref())
}

/// The digests of every form of a file. The stored bytes come first.
fn forms(hashes: &[FileHash]) -> Vec<Fingerprint> {
    let mut forms: BTreeMap<(bool, &str), Fingerprint> = BTreeMap::new();
    let is_form = |scope: &str| scope == RAW || scope == HEADERLESS || scope.starts_with("member");
    for hash in hashes.iter().filter(|hash| is_form(&hash.scope)) {
        let form = forms.entry((hash.scope != RAW, &hash.scope)).or_default();
        form.size = hash.size;
        match hash.algo.as_str() {
            "crc32" => form.crc32 = hash.value.clone(),
            "md5" => form.md5 = hash.value.clone(),
            "sha1" => form.sha1 = hash.value.clone(),
            _ => {}
        }
    }
    forms.into_values().collect()
}

fn serial(vault: &Vault, file: &StoredFile) -> Option<String> {
    let mut content = fs::File::open(vault.resolve(&file.path).ok()?).ok()?;
    sniff(&mut content, file.size, &file.path)?.serial
}

fn store(catalog: &Catalog, release: i64, found: &reference::Match) -> Result<()> {
    let guesses = [
        (Field::Title, Some(&found.title)),
        (Field::Region, found.region.as_ref()),
        (Field::Revision, found.revision.as_ref()),
    ];
    let values: Fields =
        guesses.into_iter().filter_map(|(field, value)| Some((field, value?.clone()))).collect();
    catalog.batch(|| {
        catalog.set_match(
            release,
            &Match {
                database: found.source.clone(),
                list: found.list.clone(),
                version: found.version.clone(),
                entry: found.entry.clone(),
                algo: found.by.as_str().into(),
                verified: found.verified && !matches!(found.by, Evidence::Name | Evidence::Serial),
            },
        )?;
        catalog.merge_fields(release, &Imported { source: None, values, raw: Fields::new() })?;
        Ok(())
    })
}

fn ask_title(catalog: &Catalog, release: &Release, similar: &reference::Match) -> Result<()> {
    if title_key(release.title()) == title_key(&similar.title) {
        return Ok(());
    }
    catalog.ask(&NewQuestion {
        group: "file-name-match".into(),
        subject: format!("file-name-match:{}:{}", release.id, similar.entry),
        release: Some(release.id),
        proposal: Proposal::Field {
            field: Field::Title,
            value: similar.title.clone(),
            raw: None,
            source: None,
        },
    })?;
    Ok(())
}
