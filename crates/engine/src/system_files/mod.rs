//! BIOS, firmware, support files and emulator settings: which ones the vault has, which ones
//! a target's emulators ask for, and what a source brings.
//!
//! A requirement and a file are two things. One file can meet several requirements, and
//! what is missing depends on the emulator, so on the target.

mod settings;
pub(crate) mod sources;
#[cfg(test)]
mod tests;

pub use settings::FoundSettings;
pub use sources::{Found, FoundSystemFile, Kept, add, find};

use crate::catalog::files::{Affected, Problem, Status, StoredFile};
use crate::catalog::system::{SettingsUse, SystemGroup};
use crate::vault::Vault;
use crate::{Error, Result, arcade_list};
use formats::arcade;
use formats::bios::{self, Level, Need, Query, State};
use formats::rules::Target;
use formats::{players, systems};
use serde::{Deserialize, Serialize};
use sources::facts;
use std::collections::BTreeSet;
use std::slice::from_mut;

formats::named_enum! {
    Group { Bios = "bios", Firmware = "firmware", Support = "support", Settings = "settings" }
}

formats::named_enum! {
    /// How a file or an expected file stands. Only `Missing` and `Changed` are problems.
    Condition {
        Verified = "verified",
        /// An emulator needs it and it isn't there.
        Missing = "missing",
        Changed = "changed",
        /// It isn't there and games start without it.
        Optional = "optional",
        /// Nothing says whether it is the right file, or whether its absence matters.
        Unknown = "unknown",
        /// It is there, and an emulator has to install it.
        InstallationNeeded = "installation_needed",
    }
}

/// One file of the vault, or one that is expected and not there.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    /// Stable while the file is there or the requirement exists. For [`details`],
    /// `Catalog::ignore` and `locate`.
    pub id: String,
    pub group: Group,
    pub name: String,
    /// The consoles it serves, the likeliest first.
    pub systems: Vec<String>,
    /// Such as `Beetle PSX · Europe`.
    pub used_by: String,
    pub condition: Condition,
    /// Games that depend on it.
    pub games: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Details {
    pub row: Row,
    /// In the vault. `None` for a file that isn't there.
    pub path: Option<String>,
    pub size: Option<u64>,
    pub uses: Vec<Requirement>,
    /// The first of the affected games.
    pub examples: Vec<Affected>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Requirement {
    pub system: String,
    pub emulator: Option<String>,
    /// Set when the file is only for games of this region.
    pub region: Option<String>,
    /// Names of the files that meet it. One is enough.
    pub names: Vec<String>,
    /// `None` when no source says whether it is needed.
    pub required: Option<bool>,
    /// What happens without it.
    pub consequence: String,
}

const EXAMPLES: usize = 12;

/// Games of one console and one region, which need the same files.
pub(crate) type Games = (String, String);

/// What the games of one console need on the target.
#[derive(Debug, Clone)]
struct Wanted {
    system: String,
    need: Need,
    /// The emulator's name on the target.
    emulator: Option<String>,
    is_regional: bool,
    games: BTreeSet<Games>,
}

/// A row with everything behind it.
#[derive(Debug, Clone)]
pub(crate) struct Entry {
    pub id: String,
    pub name: String,
    group: Group,
    systems: Vec<String>,
    condition: Condition,
    pub file: Option<StoredFile>,
    wanted: Vec<Wanted>,
    /// Who uses it when no requirement says so.
    owner: String,
    games: BTreeSet<Games>,
    /// The only game that a patch or a setting is for.
    game: Option<i64>,
}

/// All system files, by console and name. Without a `target` only the files that are there,
/// because what is missing depends on the emulator.
pub fn rows(vault: &Vault, target: Option<&Target>) -> Result<Vec<Row>> {
    vault.catalog.read(|| {
        let counts = vault.catalog.games_by_region()?;
        Ok(entries(vault, target)?.iter().map(|entry| entry.row(&counts)).collect())
    })
}

pub fn details(vault: &Vault, target: Option<&Target>, id: &str) -> Result<Details> {
    vault.catalog.read(|| {
        let entry = entry(vault, target, id)?;
        let row = entry.row(&vault.catalog.games_by_region()?);
        let mut examples = entry.affected(vault)?;
        examples.truncate(EXAMPLES);
        Ok(Details {
            row,
            path: entry.file.as_ref().map(|file| file.path.clone()),
            size: entry.file.as_ref().map(|file| file.size),
            uses: entry.wanted.iter().map(Wanted::requirement).collect(),
            examples,
        })
    })
}

/// Every game that depends on it, in list order. [`details`] has only the first of them.
pub fn games(vault: &Vault, target: Option<&Target>, id: &str) -> Result<Vec<Affected>> {
    vault.catalog.read(|| entry(vault, target, id)?.affected(vault))
}

/// Files that an emulator of the target needs and the vault never had. The ones that were
/// there and are gone are in `Catalog::problems`.
pub fn problems(vault: &Vault, target: &Target) -> Result<Vec<Problem>> {
    vault.catalog.read(|| {
        let ignored = vault.catalog.ignored()?;
        let missing = entries(vault, Some(target))?
            .into_iter()
            .filter(|entry| entry.file.is_none() && entry.condition == Condition::Missing);
        missing
            .map(|entry| {
                Ok(Problem {
                    ignored: ignored.contains(&entry.id),
                    file: None,
                    name: entry.name.clone(),
                    status: Status::Missing,
                    releases: entry.affected(vault)?,
                    id: entry.id,
                })
            })
            .collect()
    })
}

pub(crate) fn entry(vault: &Vault, target: Option<&Target>, id: &str) -> Result<Entry> {
    let found = entries(vault, target)?.into_iter().find(|entry| entry.id == id);
    found.ok_or_else(|| Error::Refused("this system file is no longer needed or listed".into()))
}

pub(crate) fn entries(vault: &Vault, target: Option<&Target>) -> Result<Vec<Entry>> {
    let all_games: Vec<Games> =
        vault.catalog.games_by_region()?.into_iter().map(|(games, _)| games).collect();
    let mut entries = stored(vault, target.is_none().then_some(&all_games[..]))?;
    let have: Vec<bios::Found> = {
        let files: Vec<i64> = entries.iter().filter_map(|e| Some(e.file.as_ref()?.id)).collect();
        let hashes = vault.catalog.hashes(&files)?;
        let facts_of = |entry: &Entry| {
            let hashes = entry.file.as_ref().and_then(|file| hashes.get(&file.id));
            facts(&entry.name, hashes.map_or(&[], Vec::as_slice))
        };
        entries.iter().map(facts_of).collect()
    };
    for (entry, facts) in entries.iter_mut().zip(&have) {
        // An update file is installed whatever version it is. Few of them have known content.
        if !bios::recognise(facts).is_empty() || entry.must_install() {
            entry.confirm();
        }
    }
    let mut all_wanted = target.map_or(Vec::new(), |target| wanted(target, &all_games));
    if all_games.iter().any(|(system, _)| arcade::has_sets(system))
        && let Some(list) = arcade_list::of(&vault.catalog)?
    {
        for wanted in &mut all_wanted {
            bios::add_members(from_mut(&mut wanted.need), &list);
        }
    }
    for wanted in all_wanted {
        attach(wanted, &have, &mut entries);
    }
    entries.extend(settings_and_support(vault, &all_games)?);
    entries.sort_by(|a, b| {
        let key = |e: &Entry| (e.systems.first().cloned(), e.group as u8, e.name.to_lowercase());
        key(a).cmp(&key(b)).then_with(|| a.id.cmp(&b.id))
    });
    Ok(entries)
}

/// One entry for each BIOS or firmware file of the vault. A file that is there and good comes
/// before a missing one, so that it is preferred.
fn stored(vault: &Vault, games: Option<&[Games]>) -> Result<Vec<Entry>> {
    let mut entries: Vec<Entry> = Vec::new();
    for (file, use_) in vault.catalog.system_files()? {
        if let Some(known) = entries.iter_mut().find(|e| e.file.as_ref() == Some(&file)) {
            if !known.systems.contains(&use_.system) {
                known.systems.push(use_.system);
            }
            continue;
        }
        entries.push(Entry {
            id: format!("file:{}", file.id),
            group: match use_.group {
                SystemGroup::Bios => Group::Bios,
                SystemGroup::Firmware => Group::Firmware,
                SystemGroup::Support => Group::Support,
            },
            name: use_.name,
            systems: vec![use_.system],
            condition: match file.status {
                Status::Missing => Condition::Missing,
                Status::Changed => Condition::Changed,
                Status::Available | Status::Unknown => Condition::Unknown,
            },
            file: Some(file),
            wanted: Vec::new(),
            owner: String::new(),
            games: BTreeSet::new(),
            game: None,
        });
    }
    for entry in &mut entries {
        let names = entry.systems.iter().map(|id| systems::get(id).map_or(id.as_str(), |s| s.name));
        entry.owner = names.collect::<Vec<_>>().join(", ");
        let games = games.unwrap_or_default().iter();
        entry.games = games.filter(|(id, _)| entry.systems.contains(id)).cloned().collect();
    }
    entries.sort_by_key(|entry| matches!(entry.condition, Condition::Missing | Condition::Changed));
    Ok(entries)
}

/// What the emulators that the target starts by default ask for, each requirement once.
fn wanted(target: &Target, games: &[Games]) -> Vec<Wanted> {
    let folders = systems::folders(&target.folders);
    let mut all: Vec<Wanted> = Vec::new();
    for (system, region) in games {
        let Some(folder) = folders.and_then(|folders| folders.for_system(system)) else { continue };
        let emulator = players::emulator_id(system, folder.default_emulator);
        let query = Query { system, target: &target.product, emulator, region, mode: "" };
        let for_any_region = bios::needs(&Query { region: "", ..query });
        for need in bios::needs(&query) {
            let same = all.iter_mut().find(|other| other.system == *system && other.need == need);
            if let Some(same) = same {
                same.games.insert((system.clone(), region.clone()));
                continue;
            }
            all.push(Wanted {
                system: system.clone(),
                emulator: emulator.map(|_| label(folder.default_emulator)),
                is_regional: !need.ask_region && !for_any_region.contains(&need),
                need,
                games: [(system.clone(), region.clone())].into(),
            });
        }
    }
    all
}

/// `retroarch32/pcsx_rearmed or retroarch/pcsx_rearmed` reads better as `pcsx_rearmed`.
fn label(emulator: &str) -> String {
    let first = emulator.split(" or ").next().unwrap_or(emulator);
    first.rsplit('/').next().unwrap_or(first).to_string()
}

/// Gives a requirement to the file that meets it, or lists what is missing.
fn attach(wanted: Wanted, have: &[bios::Found], entries: &mut Vec<Entry>) {
    // A game without a region is served when the files of every region are there.
    let single = |file: &bios::BiosFile| Need {
        files: vec![file.clone()],
        ask_region: false,
        level: wanted.need.level,
    };
    let checks: Vec<Need> = match wanted.need.ask_region {
        true => wanted.need.files.iter().map(single).collect(),
        false => vec![wanted.need.clone()],
    };
    let states: Vec<State> = checks.iter().map(|need| bios::check(need, have)).collect();
    let mut is_met = true;
    for state in &states {
        match *state {
            State::Satisfied { found, .. } => {
                entries[found].confirm();
                entries[found].meet(&wanted);
            }
            State::Unverified { found, .. } | State::DifferentBytes { found, .. } => {
                entries[found].meet(&wanted);
            }
            _ => is_met = false,
        }
    }
    if is_met {
        return;
    }
    let condition = match (wanted.need.ask_region, wanted.need.level) {
        (false, Level::Required) if wanted.need.files.iter().any(is_a_file) => Condition::Missing,
        (false, Level::Optional) => Condition::Optional,
        _ => Condition::Unknown,
    };
    let id = wanted.id();
    if let Some(entry) = entries.iter_mut().find(|entry| entry.id == id) {
        return entry.also_missing(&wanted, condition);
    }
    let Some(first) = wanted.need.files.first() else { return };
    let use_ = sources::use_for(&wanted.system, &first.path);
    entries.push(Entry {
        id,
        group: if use_.group == SystemGroup::Firmware { Group::Firmware } else { Group::Bios },
        name: use_.name,
        systems: vec![wanted.system.clone()],
        condition,
        file: None,
        owner: String::new(),
        games: wanted.games.clone(),
        wanted: vec![wanted],
        game: None,
    });
}

/// A few emulators declare a whole folder, which can't be checked.
fn is_a_file(file: &bios::BiosFile) -> bool {
    file.path.rsplit('/').next().is_some_and(|name| name.contains('.'))
}

fn settings_and_support(vault: &Vault, all_games: &[Games]) -> Result<Vec<Entry>> {
    let entry = |file: StoredFile, group, owner, system: Option<String>, game: Option<i64>| Entry {
        id: format!("file:{}", file.id),
        group,
        name: file.path.rsplit('/').next().unwrap_or_default().to_string(),
        condition: match file.status {
            Status::Available => Condition::Verified,
            Status::Missing => Condition::Missing,
            Status::Changed => Condition::Changed,
            Status::Unknown => Condition::Unknown,
        },
        file: Some(file),
        wanted: Vec::new(),
        owner,
        games: match (&system, game) {
            (Some(id), None) => all_games.iter().filter(|(own, _)| own == id).cloned().collect(),
            _ => BTreeSet::new(),
        },
        systems: system.into_iter().collect(),
        game,
    };
    let mut entries: Vec<Entry> = Vec::new();
    for (file, use_) in vault.catalog.settings_files()? {
        let SettingsUse { emulator, kind, system, release, .. } = use_;
        let owner = format!("{} · {}", emulator.replace("retroarch/", "RetroArch "), kind);
        let next = entry(file, Group::Settings, owner, system, release);
        // Several cores can share one file.
        match entries.iter_mut().find(|known| known.id == next.id) {
            Some(known) => known.also(next),
            None => entries.push(next),
        }
    }
    for (file, game, system, is_patch) in vault.catalog.support_files()? {
        let owner = if is_patch { "Patch" } else { "Arcade set" };
        let game = is_patch.then_some(game);
        let mut support = entry(file, Group::Support, owner.into(), Some(system), game);
        support.games.clear();
        entries.push(support);
    }
    Ok(entries)
}

impl Wanted {
    /// Names what is missing, whichever target or console asks for it.
    fn id(&self) -> String {
        let files: Vec<&str> = self.need.files.iter().map(|file| file.path.as_str()).collect();
        // Asking for the region is another thing than needing any one of the files.
        let ask = if self.need.ask_region { "?" } else { "" };
        format!("need:{}{ask}", files.join("|"))
    }

    fn region(&self) -> Option<String> {
        let regions: BTreeSet<&str> =
            self.games.iter().map(|(_, region)| region.as_str()).collect();
        self.is_regional.then(|| Vec::from_iter(regions).join(", "))
    }

    fn requirement(&self) -> Requirement {
        let name = |file: &bios::BiosFile| file.path.trim_start_matches('/').to_string();
        let names: Vec<String> = self.need.files.iter().map(name).collect();
        let emulator = self.emulator.as_deref().unwrap_or("the emulator");
        let consequence = match self.need.level {
            _ if self.need.ask_region => {
                "The region of these games isn't known, so nothing says which file they need."
                    .into()
            }
            Level::Required => format!("The games may not start in {emulator}."),
            Level::Optional => format!("The games start without it in {emulator}."),
            Level::Unstated => "No source says what happens without it.".into(),
        };
        Requirement {
            system: self.system.clone(),
            emulator: self.emulator.clone(),
            region: self.region(),
            names,
            required: match self.need.level {
                Level::Required => Some(true),
                Level::Optional => Some(false),
                Level::Unstated => None,
            },
            consequence,
        }
    }
}

impl Entry {
    fn row(&self, counts: &[(Games, u64)]) -> Row {
        let used_by = match self.wanted.first() {
            Some(wanted) => {
                let owner = wanted
                    .emulator
                    .clone()
                    .or_else(|| Some(systems::get(&wanted.system)?.name.to_string()));
                Vec::from_iter(owner.into_iter().chain(wanted.region())).join(" · ")
            }
            None => self.owner.clone(),
        };
        Row {
            id: self.id.clone(),
            group: self.group,
            name: self.name.clone(),
            systems: self.systems.clone(),
            used_by,
            condition: self.condition,
            games: self.count(counts),
        }
    }

    /// How many games depend on it.
    pub fn count(&self, counts: &[(Games, u64)]) -> u64 {
        let own = counts.iter().filter(|(games, _)| self.games.contains(games));
        own.map(|(_, count)| count).sum::<u64>() + u64::from(self.game.is_some())
    }

    /// The games that depend on it, in list order.
    pub fn affected(&self, vault: &Vault) -> Result<Vec<Affected>> {
        vault.catalog.games_in(&self.games, self.game)
    }

    /// The content is a known one. A file that is missing or changed stays that.
    fn confirm(&mut self) {
        if self.condition == Condition::Unknown {
            self.condition = match self.must_install() {
                true => Condition::InstallationNeeded,
                false => Condition::Verified,
            };
        }
    }

    fn must_install(&self) -> bool {
        let installs = |system: &String| players::install_step(system).is_some();
        self.group == Group::Firmware && self.systems.iter().any(installs)
    }

    /// Another use of the same file.
    fn also(&mut self, other: Entry) {
        if !self.owner.split(", ").any(|owner| owner == other.owner) {
            self.owner = format!("{}, {}", self.owner, other.owner);
        }
        let new = other.systems.into_iter().filter(|system| !self.systems.contains(system));
        self.systems.extend(new.collect::<Vec<_>>());
        self.games.extend(other.games);
        self.game = self.game.or(other.game);
    }

    fn meet(&mut self, wanted: &Wanted) {
        self.games.extend(wanted.games.iter().cloned());
        self.serve(wanted);
    }

    fn serve(&mut self, wanted: &Wanted) {
        if !self.systems.contains(&wanted.system) {
            self.systems.push(wanted.system.clone());
        }
        self.wanted.push(wanted.clone());
    }

    /// Another requirement asks for the same missing file. The worst condition counts, and only
    /// the games that it is about: one console may need what another can do without.
    fn also_missing(&mut self, wanted: &Wanted, condition: Condition) {
        let rank = |condition| match condition {
            Condition::Missing => 2,
            Condition::Unknown => 1,
            _ => 0,
        };
        self.serve(wanted);
        if rank(condition) > rank(self.condition) {
            self.condition = condition;
            self.games.clear();
            // The first one is named in the list.
            self.wanted.rotate_right(1);
        }
        if condition == self.condition {
            self.games.extend(wanted.games.iter().cloned());
        }
    }

    /// The console and the requirement behind a file that isn't there.
    pub fn need(&self) -> Option<(&str, &Need)> {
        let wanted = self.wanted.first().filter(|_| self.file.is_none())?;
        Some((&wanted.system, &wanted.need))
    }
}
