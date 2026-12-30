//! The person's game lists as the launcher's collections: one file for each list, which only the
//! games that are at the destination go into.

use super::place::{database, place, shown};
use super::{Destination, WriteError, device_root};
use crate::model::ExportGame;
use crate::playlist;
use crate::rules::{DiscLayout, Target};
use crate::systems;

/// A list of the vault with its games that are at the destination, in its order.
#[derive(Debug, Clone, PartialEq)]
pub struct GameList {
    /// The name that the launcher shows. [`list_place`] says whether the target can hold it.
    pub name: String,
    pub games: Vec<ExportGame>,
}

/// Where the list with this name goes. `None` when the target keeps no lists, or when the name is
/// that of one of the launcher's own files, such as the playlist of a console.
pub fn list_place(target: &Target, name: &str) -> Option<String> {
    let path = target.game_lists.path.as_ref()?.replace("{list}", name);
    let reserved = target.game_lists.reserved.iter().any(|own| own.eq_ignore_ascii_case(name));
    let is_a_list = |list: &String| {
        let mut rows = systems::folders(&target.folders).into_iter().flat_map(|set| set.iter());
        rows.any(|row| {
            let game = ExportGame {
                system: row.system.to_string(),
                folder: row.name.to_string(),
                ..ExportGame::default()
            };
            place(target, list, &game).eq_ignore_ascii_case(&path)
        })
    };
    (!name.contains('/') && !reserved && !target.lists.iter().any(is_a_list)).then_some(path)
}

/// The file of each list, by path, in the order of `lists`. A list that the target can't hold is
/// left out. `root_on_device` is needed where the lines hold whole paths.
pub fn render_game_lists(
    target: &Target,
    root_on_device: Option<&str>,
    lists: &[GameList],
) -> Result<Vec<(String, Vec<u8>)>, WriteError> {
    let rules = &target.game_lists;
    let Some(path) = &rules.path else { return Ok(Vec::new()) };
    let is_playlist = path.ends_with(".lpl");
    let line = rules.line.as_deref().unwrap_or_default();
    let needs_root = !lists.is_empty() && (is_playlist || line.contains("{root}"));
    let root = device_root(target, root_on_device, needs_root)?;
    let mut files = Vec::new();
    for list in lists {
        let Some(path) = list_place(target, &list.name) else { continue };
        let bytes = match is_playlist {
            true => {
                let games: Vec<_> = list.games.iter().map(|game| (game, database(game))).collect();
                playlist::render_list(target, &root, &games)
            }
            false => {
                let lines = list.games.iter().map(|game| fill(target, line, &root, game) + "\n");
                lines.collect::<String>().into_bytes()
            }
        };
        files.push((path, bytes));
    }
    Ok(files)
}

/// A line for one game, such as `%ROMPATH%/psx/Sea/Voyage.chd`.
fn fill(target: &Target, line: &str, root: &str, game: &ExportGame) -> String {
    // ES-DE lists the folder that stands for a game. The others list the file that is started.
    let entry = match target.roms.discs {
        DiscLayout::FolderAsFile => shown(target, &game.entry).path,
        _ => &game.entry,
    };
    let mut parts = line.split('{');
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let (name, rest) = part.split_once('}').unwrap_or((part, ""));
        match name {
            "path" => out += &format!("{}/{entry}", place(target, &target.roms.path, game)),
            "root" => out += root.trim_end_matches('/'),
            "folder" => out += &game.folder,
            "entry" => out += entry,
            // The rule files are checked for other names when they are read.
            _ => {}
        }
        out += rest;
    }
    out
}

/// The setting of ES-DE's settings file that names the lists it shows, with commas between them.
const SETTING: &str = "CollectionSystemsCustom";

/// The lists that the launcher's settings switch on. `None` when the target has no such file or
/// the destination doesn't have it, as before the launcher's first start.
pub fn switched_on(target: &Target, destination: &Destination) -> Option<Vec<String>> {
    let path = target.game_lists.switch.as_ref()?;
    let bytes = (destination.read)(path)?;
    let text = String::from_utf8_lossy(&bytes);
    let value = setting(&text).map_or_else(String::new, |(_, value)| value);
    Some(value.split(',').filter(|name| !name.is_empty()).map(str::to_string).collect())
}

/// The settings file with these lists switched on as well. Everything else stays as it is. A
/// name with a comma can't be written there and is left out.
pub fn switch_on(settings: &[u8], names: &[&str]) -> Vec<u8> {
    let text = String::from_utf8_lossy(settings);
    let found = setting(&text);
    let mut value: Vec<&str> = match &found {
        Some((_, value)) => value.split(',').filter(|name| !name.is_empty()).collect(),
        None => Vec::new(),
    };
    for name in names.iter().filter(|name| !name.contains(',')) {
        if !value.contains(name) {
            value.push(name);
        }
    }
    let element = format!("<string name=\"{SETTING}\" value=\"{}\" />", escape(&value.join(",")));
    let text = match found {
        Some((at, _)) => format!("{}{element}{}", &text[..at.0], &text[at.1..]),
        None if text.is_empty() || text.ends_with('\n') => format!("{text}{element}\n"),
        None => format!("{text}\n{element}\n"),
    };
    text.into_bytes()
}

/// Where the element of the setting is, and its value. The file is a list of elements without
/// one around them, such as `<string name="CollectionSystemsCustom" value="Weekend" />`.
fn setting(text: &str) -> Option<((usize, usize), String)> {
    let name = text.find(&format!("name=\"{SETTING}\""))?;
    let start = text[..name].rfind('<')?;
    let end = name + text[name..].find('>')? + 1;
    let element = &text[start..end];
    let value = element.split_once(" value=\"").and_then(|(_, rest)| rest.split_once('"'));
    Some(((start, end), unescape(value.map_or("", |(value, _)| value))))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

fn unescape(text: &str) -> String {
    let text = text.replace("&quot;", "\"").replace("&apos;", "'");
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

#[cfg(test)]
mod tests;
