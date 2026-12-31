//! Where an export finds the platforms that a LaunchBox folder has already.

use super::places::{self, Written};
use super::{PlatformRow, platform_name, platform_rows};
use crate::launchbox as rules;
use crate::paths::{resolve, slashed};
use crate::read::handheld::ConsoleFolders;
use crate::rules::Target;
use std::path::Path;

/// The folder name of the platform that holds a console's games already, perhaps under a name
/// that the person gave it. `usual` is the one of an export. `None` when there is none, or when
/// several could be meant.
pub fn platform_there(root: &Path, system: &str, usual: &str) -> Option<String> {
    let rows = rows(root);
    if rows.iter().any(|(name, _)| is_same(name, usual)) {
        return Some(usual.into());
    }
    // The platform of several consoles, such as `Arcade`, counts for the one it is named after.
    let mut known = rules::platforms().iter().filter(|platform| is_same(platform.name, usual));
    let system = known.find_map(|platform| platform.system).unwrap_or(system);
    let mut fitting = rows.iter().filter(|(name, row)| {
        let scrape_as = Some(row.scrape_as.as_str()).filter(|name| !name.is_empty());
        rules::system(name, scrape_as).is_some_and(|found| found.id == system)
    });
    let (name, _) = fitting.next()?;
    fitting.next().is_none().then(|| rules::file_name(name))
}

/// The folders that LaunchBox uses for a platform. `None` when it doesn't have the platform.
pub(crate) fn console_folders(
    root: &Path,
    target: &Target,
    folder: &str,
) -> Option<ConsoleFolders> {
    let (_, row) = rows(root).into_iter().find(|(name, _)| is_same(name, folder))?;
    let here = |written: &str| below(root, written).filter(|path| !path.is_empty());
    let folder_of = |slot: &str| match slot {
        "Videos" => row.values.get("VideosFolder"),
        "Manuals" => row.values.get("ManualsFolder"),
        kind => {
            let mut rows = row.image_folders.iter();
            rows.find(|(name, _)| name.eq_ignore_ascii_case(kind)).map(|(_, folder)| folder)
        }
    };
    let slots = target.media.iter().filter_map(|slot| {
        let written = folder_of(&slot.name)?.trim();
        let place = here(written).ok_or_else(|| written.to_string());
        (!written.is_empty()).then(|| (slot.name.clone(), place))
    });
    // The games of a platform can be anywhere, because the list has their paths.
    let games = row.values.get("Folder").and_then(|folder| here(folder));
    Some(ConsoleFolders {
        games: games.unwrap_or_else(|| target.roms.path.replace("{folder}", folder)),
        pictures: None,
        slots: slots.collect(),
        own_pictures: false,
        list: target.lists.first().map(|list| list.replace("{folder}", folder)),
    })
}

/// The platforms with the names they have, in the order of their names. When the file can't be
/// read, the export itself says so.
fn rows(root: &Path) -> Vec<(String, PlatformRow)> {
    let rows = platform_rows(&root.join("Data/Platforms.xml"), &mut Vec::new());
    let named = rows.into_values();
    let named = named.filter_map(|row| Some((platform_name(row.values.get("Name")?), row)));
    let mut rows: Vec<_> = named.collect();
    rows.sort_by(|(a, _), (b, _)| a.cmp(b));
    rows
}

fn is_same(name: &str, folder: &str) -> bool {
    rules::file_name(name).to_lowercase() == rules::file_name(folder).to_lowercase()
}

/// A path as LaunchBox writes it, relative to its folder and with `/`, when it is in there.
fn below(root: &Path, written: &str) -> Option<String> {
    let (volume, parts) = match places::split(written) {
        Written::Relative(parts) => return resolve("", &parts.join("/")),
        Written::Native(path) => return slashed(path.strip_prefix(root).ok()?),
        Written::Volume(volume, parts) => (volume, parts),
        Written::NotAFile => return None,
    };
    let Written::Volume(of_root, above) = places::split(root.to_str()?) else { return None };
    let is_below = above.len() <= parts.len()
        && above.iter().zip(&parts).all(|(a, b)| a.eq_ignore_ascii_case(b));
    (of_root == volume && is_below).then(|| resolve("", &parts[above.len()..].join("/")))?
}
