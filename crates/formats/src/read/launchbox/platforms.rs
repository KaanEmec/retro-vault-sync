//! Where an export finds the platforms that a LaunchBox folder has already.

use super::places::{self, Written};
use super::{PlatformRow, platform_name, platform_rows};
use crate::launchbox as rules;
use crate::paths::{resolve, slashed};
use crate::read::handheld::ConsoleFolders;
use crate::rules::Target;
use std::path::Path;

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
pub(crate) fn below(root: &Path, written: &str) -> Option<String> {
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

/// The whole path of a file that LaunchBox starts, so that every way to write it gives the same:
/// in lower case, with `\\`, and with the drive.
pub(crate) fn full_path(root: &Path, written: &str) -> String {
    let split = |path| match places::split(path) {
        Written::Volume(volume, parts) => (volume, parts),
        Written::Native(_) => ("/".into(), places::parts(path)),
        Written::Relative(parts) => (String::new(), parts),
        Written::NotAFile => (String::new(), vec![path]),
    };
    let root = root.to_string_lossy();
    let (of_root, mut path) = split(&root);
    let (volume, parts) = split(written);
    if !volume.is_empty() {
        path.clear();
    }
    for part in parts {
        if part != ".." || path.last().is_none_or(|last| *last == "..") {
            path.push(part);
        } else {
            path.pop();
        }
    }
    // `\` is the drive that LaunchBox is on.
    let volume = if volume.is_empty() || volume == "\\" { of_root } else { volume };
    format!("{volume}{}", path.join("\\")).to_lowercase()
}
