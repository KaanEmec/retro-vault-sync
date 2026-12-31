//! The person's game lists as the launcher's collections: one file for each list, which only the
//! games that are at the destination go into.

use super::place::{database, place, shown};
use super::{WriteError, device_root};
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

/// Why a list can't go to the target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NoPlace {
    /// The target keeps no lists, and its rule file says why.
    NoLists,
    /// The launcher skips a list whose name has this character.
    Character(char),
    /// The launcher skips a list with the name of one of its consoles.
    Console,
    /// The name is that of one of the launcher's own files, such as the playlist of a console.
    OwnFile,
}

/// Where the list with this name goes.
pub fn list_place(target: &Target, name: &str) -> Result<String, NoPlace> {
    let rules = &target.game_lists;
    let path = rules.path.as_ref().ok_or(NoPlace::NoLists)?.replace("{list}", name);
    if let Some(bad) = name.chars().find(|c| *c == '/' || rules.forbidden.contains(*c)) {
        return Err(NoPlace::Character(bad));
    }
    let rows = || systems::folders(&target.folders).into_iter().flat_map(|set| set.iter());
    if rules.no_console_names
        && rows().flat_map(|row| row.names()).any(|own| own.eq_ignore_ascii_case(name))
    {
        return Err(NoPlace::Console);
    }
    let is_a_list = |list: &String| {
        rows().any(|row| {
            let game = ExportGame {
                system: row.system.to_string(),
                folder: row.name.to_string(),
                ..ExportGame::default()
            };
            place(target, list, &game).eq_ignore_ascii_case(&path)
        })
    };
    let reserved = rules.reserved.iter().any(|own| own.eq_ignore_ascii_case(name));
    match reserved || target.lists.iter().any(is_a_list) {
        true => Err(NoPlace::OwnFile),
        false => Ok(path),
    }
}

/// The file of one list.
#[derive(Debug, Clone, PartialEq)]
pub struct ListFile {
    pub path: String,
    pub bytes: Vec<u8>,
    /// Games whose line is longer than the launcher reads, by their place in the list. The file
    /// leaves them out.
    pub too_long: Vec<usize>,
}

/// The file of each list, in the order of `lists`. A list that the target can't hold is left out.
/// `root_on_device` is needed where the lines hold whole paths.
pub fn render_game_lists(
    target: &Target,
    root_on_device: Option<&str>,
    lists: &[GameList],
) -> Result<Vec<ListFile>, WriteError> {
    let rules = &target.game_lists;
    let Some(path) = &rules.path else { return Ok(Vec::new()) };
    let is_playlist = path.ends_with(".lpl");
    let line = rules.line.as_deref().unwrap_or_default();
    let needs_root = !lists.is_empty() && (is_playlist || line.contains("{root}"));
    let root = device_root(target, root_on_device, needs_root)?;
    let mut files = Vec::new();
    for list in lists {
        let Ok(path) = list_place(target, &list.name) else { continue };
        let mut too_long = Vec::new();
        let bytes = match is_playlist {
            true => {
                let games: Vec<_> = list.games.iter().map(|game| (game, database(game))).collect();
                playlist::render_list(target, &root, &games)
            }
            false => {
                let mut text = String::new();
                for (at, game) in list.games.iter().enumerate() {
                    let line = fill(target, line, &root, game);
                    match rules.longest_line.is_some_and(|longest| line.len() > longest) {
                        true => too_long.push(at),
                        false => text += &(line + "\n"),
                    }
                }
                text.into_bytes()
            }
        };
        files.push(ListFile { path, bytes, too_long });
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

/// The lists that the launcher's settings file switches on. `None` when the file isn't text.
pub fn switched_on(settings: &[u8]) -> Option<Vec<String>> {
    let text = std::str::from_utf8(settings).ok()?;
    let value = setting(text).map_or_else(String::new, |(_, value)| value);
    Some(value.split(',').filter(|name| !name.is_empty()).map(str::to_string).collect())
}

/// The settings file with these lists switched on as well. Everything else stays as it is. A
/// name with a comma can't be written there and is left out. `None` when the file isn't text.
pub fn switch_on(settings: &[u8], names: &[&str]) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(settings).ok()?;
    let found = setting(text);
    let mut value: Vec<String> = match &found {
        Some((_, value)) => value.split(',').filter(|n| !n.is_empty()).map(String::from).collect(),
        None => Vec::new(),
    };
    for name in names.iter().filter(|name| !name.contains(',')) {
        if !value.iter().any(|on| on == name) {
            value.push(name.to_string());
        }
    }
    let element = format!("<string name=\"{SETTING}\" value=\"{}\" />", escape(&value.join(",")));
    let text = match found {
        Some((at, _)) => format!("{}{element}{}", &text[..at.0], &text[at.1..]),
        None if text.is_empty() || text.ends_with('\n') => format!("{text}{element}\n"),
        None => format!("{text}\n{element}\n"),
    };
    Some(text.into_bytes())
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

/// The text of an attribute, with named entities and numbered ones such as `&#233;` or `&#xE9;`.
fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out += &rest[..at];
        rest = &rest[at..];
        let entity = rest[1..].split_once(';').map(|(entity, _)| entity);
        let number = |entity: &str| match entity.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok(),
            None => entity.parse().ok(),
        };
        let found = entity.and_then(|entity| match entity {
            "quot" => Some('"'),
            "apos" => Some('\''),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            _ => entity.strip_prefix('#').and_then(number).and_then(char::from_u32),
        });
        match (found, entity) {
            (Some(found), Some(entity)) => {
                out.push(found);
                rest = &rest[entity.len() + 2..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

#[cfg(test)]
mod tests;
