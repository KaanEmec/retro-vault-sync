//! Files that lie beside a game and belong to it because of their name.

use super::{Grouping, ReleaseKind, Role};
use formats::paths::{extension, file_name, parent, stem};
use std::collections::{BTreeMap, HashMap};

/// Position of a game, and the disc a companion belongs to.
type Owner = (usize, Option<u32>);

impl Grouping<'_> {
    /// Folders that carry the rest of a file: `Orbit.zip` and `Orbit/disk.chd`.
    pub(super) fn folders_beside_files(&mut self) {
        let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for file in self.free() {
            // Games on Demand of the Xbox 360: a package `0A1B2C` and a folder `0A1B2C.data`.
            let data = self.scan.below(&format!("{}.data", file.path));
            let beside = self.scan.below(stem(&file.path));
            let beside = match extension(&file.path).as_str() {
                // Arcade games keep their hard disk or GD-ROM apart from the chips.
                "zip" | "7z" if beside.iter().all(|disk| extension(&disk.path) == "chd") => beside,
                "scummvm" | "svm" | "sh" => beside,
                _ => &[],
            };
            let files: Vec<String> =
                data.iter().chain(beside).map(|file| file.path.clone()).collect();
            if !files.is_empty() {
                found.insert(file.path.clone(), files);
            }
        }
        for (path, files) in found {
            if self.taken.contains(&path) {
                continue;
            }
            let kind =
                if extension(&path) == "sh" { ReleaseKind::Shortcut } else { ReleaseKind::Game };
            let mut game = super::Game::single(kind, &path);
            game.system = super::folders::system_of_suffix(&path).map(str::to_string);
            files.iter().for_each(|file| game.add(file, Role::Member, None));
            self.push(game);
        }
    }

    /// Patches, subchannel data, MSU-1 sound and button layouts with the name of a game.
    pub(super) fn files_beside_games(&mut self) {
        // The same name can belong to two games, such as `Orbit.gb` and `Orbit.gbc`.
        let mut owners: HashMap<String, Vec<Owner>> = HashMap::new();
        for (index, game) in self.games.iter().enumerate() {
            let named = game.parts.iter().filter(|part| part.role != Role::Member);
            for part in named {
                for name in [part.path.as_str(), stem(&part.path)] {
                    let owners = owners.entry(name.to_lowercase()).or_default();
                    if !owners.iter().any(|owner| owner.0 == index) {
                        owners.push((index, part.disc));
                    }
                }
            }
        }
        let found: Vec<(String, Role, Vec<Owner>)> = self
            .free()
            .filter_map(|file| {
                let (role, owner) = belongs_to(&file.path)?;
                Some((file.path.clone(), role, owners.get(&owner.to_lowercase())?.clone()))
            })
            .collect();
        for (path, role, owners) in found {
            for (index, disc) in owners {
                self.games[index].add(&path, role, disc);
            }
            self.taken.insert(path);
        }
    }
}

/// The role of a companion, and the path it would belong to without its own ending.
fn belongs_to(path: &str) -> Option<(Role, &str)> {
    let own = stem(path);
    let extension = extension(path);
    // RetroArch applies `.ips`, then `.ips1`, `.ips2` and so on.
    Some(match extension.trim_end_matches(|c: char| c.is_ascii_digit()) {
        "ips" | "bps" | "ups" | "xdelta" | "ppf" => (Role::Patch, own),
        "sbi" | "lsd" | "sub" | "msu" | "bml" => (Role::Sidecar, own),
        // MSU-1 numbers its sound tracks: `Orbit-12.pcm`.
        "pcm" => {
            let (game, number) = own.rsplit_once('-')?;
            number.parse::<u32>().ok()?;
            (Role::Sidecar, game)
        }
        // Button layouts of Batocera and RetroBat: `Orbit.zip.keys`, `Orbit.zip.p2k.cfg`.
        "keys" => (Role::Sidecar, own),
        "cfg" if file_name(own).ends_with(".p2k") => (Role::Sidecar, stem(own)),
        // DOSBox settings with the name of the game's archive.
        "conf" => (Role::Sidecar, own),
        _ => return None,
    })
    .filter(|(_, owner)| *owner != parent(path))
}
