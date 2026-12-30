//! Emulators chosen at a destination, and the vault's kept settings that go along with them.
//!
//! The vault keeps settings of RetroArch cores, in `configs/retroarch/<set>/`, as RetroArch has
//! them below its own folder. They go only to RetroArch itself, whose card shows that it reads
//! and keeps them, and only with the core that they were made for. Launchers that come with
//! RetroArch may write them again, and wait for a test on a device.

use super::Request;
use super::gather::Draft;
use crate::Result;
use crate::catalog::Catalog;
use crate::catalog::files::{Status, StoredFile};
use crate::catalog::system::SettingsUse;
use formats::arcade;
use formats::players;
use formats::rules::Target;
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// Why no kept settings can go along with this emulator. `None` when they can.
pub fn why_no_settings(target: &Target, system: &str, name: &str) -> Option<String> {
    let target_name = &target.name;
    if core(system, name).is_none() {
        return Some(format!(
            "The vault keeps settings of RetroArch cores only. {name} isn't one."
        ));
    }
    // The RetroBat card: the launcher writes them again from its own settings.
    if target.product == "retrobat" {
        return Some("RetroBat writes the settings of its emulators again at every start.".into());
    }
    // Only the RetroArch card shows that RetroArch reads `config/<Core>/` and leaves it alone.
    if target.product != "retroarch" {
        return Some(format!(
            "No source shows that {target_name} reads RetroArch's settings files and leaves them \
             alone. A test on a device has to show it first."
        ));
    }
    if target.retroarch.is_none() {
        return Some(format!("No source says where {target_name} keeps RetroArch's settings."));
    }
    None
}

/// The sets of kept settings that can go along with an emulator, by their names.
pub fn settings_sets(
    catalog: &Catalog,
    target: &Target,
    system: &str,
    name: &str,
) -> Result<Vec<String>> {
    if why_no_settings(target, system, name).is_some() {
        return Ok(Vec::new());
    }
    let core = core(system, name);
    let kept = catalog.settings_files()?.into_iter();
    let sets = kept.filter(|(file, use_)| is_for(file, use_, system, core));
    Ok(sets.map(|(_, use_)| use_.preset).collect::<BTreeSet<_>>().into_iter().collect())
}

/// The kept settings that go along with the chosen emulators, by their path at the destination,
/// and why others stay in the vault. Those of a single game go only with that game.
pub(super) fn settings_files(
    catalog: &Catalog,
    target: &Target,
    request: &Request,
    drafts: &[Draft],
) -> Result<(BTreeMap<String, StoredFile>, BTreeSet<String>)> {
    let (mut found, mut stay) = (BTreeMap::new(), BTreeSet::new());
    let included = drafts.iter().filter(|d| d.game.excluded.is_none() && !d.game.needed);
    let games: BTreeMap<i64, &str> =
        included.map(|draft| (draft.game.release, draft.game.system.as_str())).collect();
    let systems: HashSet<&str> = games.values().copied().collect();
    let consoles = request.emulators.consoles.iter();
    let consoles = consoles.filter(|(system, _)| systems.contains(system.as_str()));
    let consoles = consoles.map(|(system, chosen)| (system.as_str(), chosen));
    let single = request.emulators.games.iter();
    let single = single.filter_map(|(release, chosen)| Some((*games.get(release)?, chosen)));
    let wanted: Vec<_> = consoles.chain(single).filter(|(_, c)| c.settings.is_some()).collect();
    if wanted.is_empty() {
        return Ok((found, stay));
    }
    let kept = catalog.settings_files()?;
    for (system, chosen) in wanted {
        let name = &chosen.name;
        if let Some(why) = why_no_settings(target, system, name) {
            stay.insert(format!("The kept settings of {name} stay in the vault. {why}"));
            continue;
        }
        let Some(folder) = &target.retroarch else { continue };
        let (core, set) = (core(system, &chosen.name), chosen.settings.as_deref());
        let start = format!("configs/retroarch/{}/", set.unwrap_or_default());
        for (file, use_) in &kept {
            let for_game = use_.release.is_none_or(|release| games.contains_key(&release));
            if Some(use_.preset.as_str()) == set
                && for_game
                && is_for(file, use_, system, core)
                && let Some(place) = file.path.strip_prefix(&start)
            {
                found.insert(format!("{folder}/{place}"), file.clone());
            }
        }
    }
    Ok((found, stay))
}

/// Whether a kept settings file is there and was made for this core and console.
fn is_for(file: &StoredFile, use_: &SettingsUse, system: &str, core: Option<&str>) -> bool {
    // RetroArch names the folder of a core's settings after the core: `retroarch/SwanStation`.
    let made_for =
        use_.emulator.strip_prefix("retroarch/").and_then(|name| self::core(system, name));
    file.status != Status::Missing
        && use_.system.as_deref().is_none_or(|own| own == system)
        && made_for.is_some()
        && made_for == core
}

/// The RetroArch core of a name that a target or RetroArch writes its own way.
fn core(system: &str, name: &str) -> Option<&'static str> {
    // Boards such as CPS-1 are played by the arcade emulators.
    let system = if arcade::has_sets(system) { "arcade" } else { system };
    players::emulator_id(system, name).filter(|id| id.starts_with("libretro/"))
}

#[cfg(test)]
mod tests;
