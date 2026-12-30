//! What the emulators of a target ask for.

use super::{Games, Requirement};
use formats::bios::{self, Level, Need, Query};
use formats::paths::file_name;
use formats::rules::Target;
use formats::{players, systems};
use std::collections::BTreeSet;

/// What the games of one console need on the target.
#[derive(Debug, Clone)]
pub(super) struct Wanted {
    pub system: String,
    pub need: Need,
    /// The emulator's name on the target.
    pub emulator: Option<String>,
    is_regional: bool,
    pub games: BTreeSet<Games>,
}

/// What the emulators that the target starts by default ask for, each requirement once.
pub(super) fn wanted(target: &Target, games: &[Games]) -> Vec<Wanted> {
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

impl Wanted {
    /// Names what is missing, whichever target or console asks for it.
    pub fn id(&self) -> String {
        let files: Vec<&str> = self.need.files.iter().map(|file| file.path.as_str()).collect();
        // Asking for the region is another thing than needing any one of the files.
        let ask = if self.need.ask_region { "?" } else { "" };
        format!("need:{}{ask}", files.join("|"))
    }

    pub fn region(&self) -> Option<String> {
        let regions: BTreeSet<&str> =
            self.games.iter().map(|(_, region)| region.as_str()).collect();
        self.is_regional.then(|| Vec::from_iter(regions).join(", "))
    }

    pub fn requirement(&self) -> Requirement {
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

/// `retroarch32/pcsx_rearmed or retroarch/pcsx_rearmed` reads better as `pcsx_rearmed`.
fn label(emulator: &str) -> String {
    let first = emulator.split(" or ").next().unwrap_or(emulator);
    file_name(first).to_string()
}
