//! System files and settings of a source, and how they get into the vault.

use super::settings::{self, FoundSettings};
use crate::catalog::files::{FileHash, FileKind};
use crate::catalog::system::{SettingsUse, SystemGroup, SystemUse};
use crate::copy;
use crate::export::file_names::{self, FileSystem, Planned};
use crate::hash::{self, RAW};
use crate::progress::Progress;
use crate::scan::{self, FoundFile, Scan, file_name, note, parent, stem};
use crate::vault::Vault;
use crate::{Error, Result};
use formats::bios::{self, Known};
use formats::model::{Note, SettingsFile};
use formats::systems;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

/// What a source has to offer besides games.
#[derive(Debug, Clone, Default)]
pub struct Found {
    pub files: Vec<FoundSystemFile>,
    pub settings: Vec<FoundSettings>,
    /// What stays in the source, and why. A file that can hold a login has the code `login`.
    /// Only `personal-path` is about settings that come along.
    pub left_out: Vec<Note>,
}

/// A BIOS, firmware or support file, once for each content.
#[derive(Debug, Clone, PartialEq)]
pub struct FoundSystemFile {
    pub path: PathBuf,
    pub size: u64,
    pub sha256: String,
    pub hashes: Vec<FileHash>,
    /// The consoles that use it, the likeliest first.
    pub uses: Vec<SystemUse>,
}

/// Looks through the BIOS folders and settings that a reader named. `others` are folders where
/// system files can lie among other things, such as the games: there only the content counts.
pub fn find(
    system_paths: &[PathBuf],
    settings: &[SettingsFile],
    others: &[&Scan],
    progress: &dyn Progress,
) -> Result<Found> {
    let mut found = Found::default();
    for path in system_paths {
        if path.is_dir() {
            let scan = scan::scan(path, progress)?;
            progress.check()?;
            found.left_out.extend(scan.notes.iter().cloned());
            find_in(&scan, true, &mut found, progress)?;
        } else {
            let files = vec![scan::single(path)?];
            let root = path.parent().unwrap_or(path).to_path_buf();
            let scan = Scan { root, files, notes: Vec::new(), complete: true };
            find_in(&scan, true, &mut found, progress)?;
        }
    }
    for scan in others {
        find_in(scan, false, &mut found, progress)?;
    }
    for hint in settings {
        settings::collect(hint, &mut found, progress)?;
    }
    Ok(found)
}

fn find_in(
    scan: &Scan,
    is_system_folder: bool,
    found: &mut Found,
    progress: &dyn Progress,
) -> Result<()> {
    let mut unknown = Vec::new();
    for (i, file) in scan.files.iter().enumerate() {
        progress.check()?;
        progress.report("system files", i as u64, scan.files.len() as u64, &file.path);
        let name = file_name(&file.path);
        let path = scan.full_path(&file.path);
        if !bios::could_be(name, file.size) {
            unknown.push(name);
            continue;
        }
        if is_personal(name) {
            let text = "This file belongs to one device or person, so it was left out.";
            found.left_out.push(note("personal-file", path, text));
            continue;
        }
        let hashes = match hash::full(&path, file, progress) {
            Ok(hashes) => hashes,
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(e) => {
                found.left_out.push(note("unreadable", path, &e.to_string()));
                continue;
            }
        };
        let uses = uses_of(&file.path, &hashes, is_system_folder);
        if uses.is_empty() {
            unknown.push(name);
        } else {
            keep(found, path, file, hashes, uses);
        }
    }
    if is_system_folder && !unknown.is_empty() {
        let names = unknown.iter().take(3).copied().collect::<Vec<_>>().join(", ");
        let text = format!("{} files aren't known system files, such as {names}.", unknown.len());
        found.left_out.push(note("unknown-system-file", scan.root.clone(), &text));
    }
    Ok(())
}

/// The storage of one device, with its owner's data. It is never handled like a BIOS.
fn is_personal(name: &str) -> bool {
    let name = name.to_lowercase();
    ["nand", "sd_card", "eeprom", "_hdd"].iter().any(|part| name.contains(part))
}

fn keep(
    found: &mut Found,
    path: PathBuf,
    file: &FoundFile,
    hashes: Vec<FileHash>,
    uses: Vec<SystemUse>,
) {
    let sha256 = raw(&hashes, "sha256").to_string();
    match found.files.iter_mut().find(|known| known.sha256 == sha256) {
        Some(known) => {
            let new = uses.into_iter().filter(|use_| !known.uses.contains(use_));
            let new: Vec<_> = new.collect();
            known.uses.extend(new);
        }
        None => found.files.push(FoundSystemFile { path, size: file.size, sha256, hashes, uses }),
    }
}

pub(crate) fn raw<'a>(hashes: &'a [FileHash], algo: &str) -> &'a str {
    let hash = hashes.iter().find(|hash| hash.scope == RAW && hash.algo == algo);
    hash.and_then(|hash| hash.value.as_deref()).unwrap_or_default()
}

/// The same facts in the form that the BIOS rules compare.
pub(crate) fn facts(name: &str, hashes: &[FileHash]) -> bios::Found {
    let mut members: Vec<bios::Member> = Vec::new();
    for hash in hashes {
        let Some(name) = hash.scope.strip_prefix("member:") else { continue };
        let at = members.iter().position(|member| member.name == name).unwrap_or_else(|| {
            members.push(bios::Member { name: name.into(), ..bios::Member::default() });
            members.len() - 1
        });
        match (hash.algo.as_str(), &hash.value) {
            ("crc32", Some(value)) => members[at].crc32 = u32::from_str_radix(value, 16).ok(),
            ("md5", Some(value)) => members[at].md5.clone_from(value),
            _ => {}
        }
    }
    bios::Found {
        name: file_name(name).into(),
        size: hashes.iter().find(|hash| hash.scope == RAW).and_then(|hash| hash.size),
        md5: raw(hashes, "md5").into(),
        sha1: raw(hashes, "sha1").into(),
        crc32: u32::from_str_radix(raw(hashes, "crc32"), 16).ok(),
        members,
    }
}

/// The consoles that use a file, by its content. Its name only counts in a BIOS folder.
pub(crate) fn uses_of(path: &str, hashes: &[FileHash], by_name: bool) -> Vec<SystemUse> {
    let mut known = bios::recognise(&facts(path, hashes));
    if known.is_empty() && by_name {
        known = bios::named(path);
    }
    let mentions = |system: &str| known.iter().filter(|one| one.system == system).count();
    // What an emulator declares comes before the lists of distributions, whose paths can lead
    // out of their BIOS folder.
    let rank = |one: &Known| (one.list != "emulator", one.path.starts_with('/'));
    let mut best: Vec<&Known> = Vec::new();
    for one in &known {
        match best.iter_mut().find(|other| other.system == one.system) {
            Some(other) if rank(one) < rank(other) => *other = one,
            Some(_) => {}
            None => best.push(one),
        }
    }
    best.sort_by_key(|one| std::cmp::Reverse(mentions(one.system)));
    best.into_iter().map(|one| use_for(one.system, one.path)).collect()
}

pub(crate) fn use_for(system: &str, path: &str) -> SystemUse {
    let name = path.trim_start_matches('/').to_string();
    let lower = name.to_lowercase();
    // Program and data of a chip in a cartridge count as firmware, like the console's own.
    let is_firmware = lower.contains("firmware")
        || [".pup", ".program.rom", ".data.rom"].iter().any(|end| lower.ends_with(end));
    let group = if is_firmware { SystemGroup::Firmware } else { SystemGroup::Bios };
    SystemUse { system: system.into(), emulator: String::new(), group, name }
}

/// Every use of a file that was accepted for one requirement, that one first.
pub(crate) fn uses_with(system: &str, path: &str, hashes: &[FileHash]) -> Vec<SystemUse> {
    let mut uses = uses_of(path, hashes, false);
    uses.retain(|use_| use_.system != system);
    uses.insert(0, use_for(system, path));
    uses
}

/// A file that is in the vault now, for the report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    /// Path in the vault.
    pub path: String,
    /// The console or, for settings, the emulator it belongs to.
    pub owner: String,
    /// `bios`, `firmware` or `support`, or the kind of settings.
    pub kind: String,
}

/// Copies what was found into the vault. `source` is the imported library. Its games must be
/// in the catalog already, because settings for one game are linked to it.
pub fn add(
    vault: &Vault,
    found: &Found,
    source: Option<i64>,
    progress: &dyn Progress,
) -> Result<Vec<Kept>> {
    let total = (found.files.len() + found.settings.len()) as u64;
    let mut kept = Vec::new();
    for file in &found.files {
        progress.report("system files", kept.len() as u64, total, &file.path.to_string_lossy());
        kept.push(add_system_file(vault, file, progress)?);
    }
    let games = match source {
        Some(source) => vault.catalog.known_entries(source)?,
        None => HashMap::new(),
    };
    for settings in &found.settings {
        progress.report("system files", kept.len() as u64, total, &settings.place);
        kept.push(add_settings(vault, settings, &games, progress)?);
    }
    Ok(kept)
}

pub(crate) fn add_system_file(
    vault: &Vault,
    file: &FoundSystemFile,
    progress: &dyn Progress,
) -> Result<Kept> {
    let first = file.uses.first().ok_or_else(|| {
        Error::Invalid(format!("no console is known for {}", file.path.display()))
    })?;
    let wanted = safe_name(&format!("bios/{}/{}", first.system, first.name));
    let id = copy::add(vault, &file.path, &file.sha256, FileKind::Bios, &wanted, progress)?;
    vault.catalog.batch(|| {
        vault.catalog.set_hashes(id, &file.hashes)?;
        file.uses.iter().try_for_each(|use_| vault.catalog.add_system_use(id, use_))
    })?;
    let owner = systems::get(&first.system).map_or(first.system.as_str(), |system| system.name);
    kept(vault, id, owner, first.group.as_str())
}

fn add_settings(
    vault: &Vault,
    settings: &FoundSettings,
    games: &HashMap<String, Option<i64>>,
    progress: &dyn Progress,
) -> Result<Kept> {
    const PRESET: &str = "default";
    let program = settings.emulator.split('/').next().unwrap_or_default();
    let wanted = safe_name(&format!("configs/{program}/{PRESET}/{}", settings.place));
    let id =
        copy::add(vault, &settings.path, &settings.sha256, FileKind::Settings, &wanted, progress)?;
    let (release, system) = owner_of(vault, settings, games)?;
    let use_ = SettingsUse {
        emulator: settings.emulator.clone(),
        preset: PRESET.into(),
        kind: settings.kind.clone(),
        system: settings.system.clone().or(system),
        release,
    };
    vault.catalog.add_settings_use(id, &use_)?;
    kept(vault, id, &settings.emulator, &settings.kind)
}

/// The game or the console that a settings file is for. A name that fits several games says
/// nothing.
fn owner_of(
    vault: &Vault,
    settings: &FoundSettings,
    games: &HashMap<String, Option<i64>>,
) -> Result<(Option<i64>, Option<String>)> {
    let named = settings.entry_key.as_ref().and_then(|key| *games.get(key)?);
    if named.is_some() {
        return Ok((named, None));
    }
    let Some(content) = settings.content.as_deref() else { return Ok((None, None)) };
    let those = |fits: &dyn Fn(&str) -> bool| -> BTreeSet<i64> {
        games.iter().filter(|(key, _)| fits(key)).filter_map(|(_, game)| *game).collect()
    };
    let same_name = those(&|key| file_name(stem(key)) == content);
    if !same_name.is_empty() {
        return Ok((same_name.first().filter(|_| same_name.len() == 1).copied(), None));
    }
    let same_folder = Vec::from_iter(those(&|key| file_name(parent(key)) == content));
    let consoles: BTreeSet<String> =
        vault.catalog.systems_of(&same_folder)?.into_values().collect();
    Ok((None, consoles.first().filter(|_| consoles.len() == 1).cloned()))
}

fn kept(vault: &Vault, id: i64, owner: &str, kind: &str) -> Result<Kept> {
    let path = vault.catalog.files(&[id])?.pop().map(|file| file.path).unwrap_or_default();
    Ok(Kept { path, owner: owner.into(), kind: kind.into() })
}

/// A vault moves between computers, so its names must fit on all of them.
pub(crate) fn safe_name(path: &str) -> String {
    let planned = [Planned { path: path.into(), locked: false }];
    let drives = [FileSystem::ExFat, FileSystem::Ntfs, FileSystem::Apfs];
    let names = file_names::plan(&planned, &drives);
    names.paths.into_iter().next().unwrap_or_else(|| path.into())
}
