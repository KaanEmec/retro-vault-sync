//! Steam ROM Manager's Manual parser: a folder of JSON lists of games, which it turns into
//! Steam shortcuts, and folders of pictures that its parser finds by title.
//!
//! Sources are at commit a026089 of SteamGridDB/steam-rom-manager:
//! - `src/lib/parsers/manual.parser.ts` reads `title`, `target`, `startIn`, `launchOptions` and
//!   `appendArgsToExecutable` of each entry, and nothing else.
//! - `src/lib/file-parser.ts` puts `launchOptions` after the program as they are, and quotes the
//!   program itself. It fills `${title}` in a picture glob with the title, escaped for glob, but
//!   with `\` turned into `/` and other white space into spaces.
//! - `src/core/preview-builder.ts` keeps only the first game of a program and a title.
//! - `src/lib/launch-wrapper/index.ts`: Steam cuts launch options off after 259 characters, and
//!   runs the command line through `sh` outside Windows.

use crate::model::{ExportGame, Field};
use crate::paths::file_stem;
use crate::systems;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

#[cfg(test)]
mod tests;

/// Steam cuts launch options off after this many characters.
pub const MOST_OPTIONS: usize = 259;

/// The name of the key with the game's file. Steam ROM Manager ignores it, and the next export
/// finds its own entries by it.
const FILE: &str = "romFile";

/// What Steam shows, and the name of the game's pictures. Characters that a file name on
/// Windows or a memory card can't hold are replaced, and so are those that Steam ROM Manager
/// changes in a picture's name.
pub fn title(text: &str) -> String {
    let text = text.replace(": ", " - ");
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            ':' | '/' | '\\' | '|' => out.push('-'),
            '"' => out.push('\''),
            '<' | '>' | '*' | '?' => {}
            c if c.is_whitespace() || c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    // Windows drops dots and spaces at the end of a name.
    out.trim().trim_end_matches(['.', ' ']).to_string()
}

/// The title of a game, or its file name.
pub fn title_of(game: &ExportGame) -> String {
    let given = game.fields.get(&Field::Title).map(|text| title(text));
    let name = || title(file_stem(game.entry.rsplit('/').next().unwrap_or_default()));
    given.filter(|given| !given.is_empty()).unwrap_or_else(name)
}

/// Gives every game a title of its own, because Steam ROM Manager keeps only the first game with
/// a title. Games that share one get their console's mark, then a number. The order of `games`
/// doesn't matter. Returns the games that changed, with their new titles.
pub fn unique_titles(games: &mut [&mut ExportGame]) -> Vec<(usize, String)> {
    let mut order: Vec<usize> = (0..games.len()).collect();
    order.sort_by(|&a, &b| {
        let key =
            |game: &ExportGame| (game.system.clone(), game.folder.clone(), game.entry.clone());
        key(games[a]).cmp(&key(games[b]))
    });
    let titles: Vec<String> = games.iter().map(|game| title_of(game)).collect();
    let mut count: HashMap<String, usize> = HashMap::new();
    for title in &titles {
        *count.entry(title.to_lowercase()).or_default() += 1;
    }
    // Names count without their case on Windows.
    let mut taken: HashSet<String> = titles.iter().map(|title| title.to_lowercase()).collect();
    let mut changed = Vec::new();
    for index in order {
        let base = &titles[index];
        if count[&base.to_lowercase()] < 2 {
            continue;
        }
        let game = &mut games[index];
        let mark = systems::get(&game.system).map_or(game.folder.as_str(), |system| system.mark);
        let marked = format!("{base} ({})", title(mark));
        let mut new = marked.clone();
        for number in 2.. {
            if taken.insert(new.to_lowercase()) {
                break;
            }
            new = format!("{marked} ({number})");
        }
        game.fields.insert(Field::Title, new.clone());
        changed.push((index, new));
    }
    changed
}

/// A program and what comes after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub program: String,
    /// With `{file}` for the game and `{core}` for the RetroArch core of its console.
    pub arguments: String,
}

impl Command {
    /// Splits a command line as Steam ROM Manager does (`splitCommand`): the program is the
    /// first word, or the text in quotes at the start. Without `{file}`, the game comes last.
    pub fn parse(text: &str) -> Option<Command> {
        let text = text.trim();
        let (program, rest) = match text.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"')?,
            None => text.split_once(char::is_whitespace).unwrap_or((text, "")),
        };
        if program.is_empty() {
            return None;
        }
        // The file is quoted here, so quotes around it would be doubled.
        let mut arguments =
            rest.trim().replace("\"{file}\"", "{file}").replace("'{file}'", "{file}");
        if !arguments.contains("{file}") {
            arguments = format!("{arguments} {{file}}").trim_start().to_string();
        }
        Some(Command { program: program.to_string(), arguments })
    }

    /// The launch options for one game. `file` is the whole path as the computer with Steam
    /// names it, `core` the short name of a RetroArch core, such as `snes9x`.
    pub fn options(&self, file: &str, core: Option<&str>, windows: bool) -> Result<String, Unfit> {
        let core = match self.arguments.contains("{core}") {
            true => core.ok_or(Unfit::NoCore)?,
            false => "",
        };
        let options =
            self.arguments.replace("{core}", core).replace("{file}", &quote(file, windows));
        match options.chars().count() > MOST_OPTIONS {
            true => Err(Unfit::TooLong),
            false => Ok(options),
        }
    }
}

/// Why a game can't be started this way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unfit {
    NoCore,
    /// Steam would cut the path off.
    TooLong,
}

/// One word for the command line. Windows file names can't hold `"`, and Steam runs the
/// command through `sh` elsewhere, where only `'` needs care.
pub fn quote(text: &str, windows: bool) -> String {
    match windows {
        true => format!("\"{text}\""),
        false => format!("'{}'", text.replace('\'', r"'\''")),
    }
}

/// One game in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub title: String,
    pub program: String,
    pub options: String,
    /// The game's file as the computer with Steam names it.
    pub file: String,
}

#[derive(Debug, thiserror::Error)]
pub enum ListError {
    #[error("the list isn't valid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("the list isn't a list of games")]
    NotAList,
}

/// The list with these games in it. Entries that only the list has, and their unknown keys,
/// stay. When nothing changes, the result is `existing`, byte for byte.
pub fn render(entries: &[Entry], existing: Option<&[u8]>) -> Result<Vec<u8>, ListError> {
    let existing = existing.filter(|bytes| !bytes.trim_ascii().is_empty());
    let before = existing.map(read).transpose()?;
    let mut items = before.clone().unwrap_or_default();
    for entry in entries {
        let found = items.iter().position(|item| item.get(FILE) == Some(&json!(entry.file)));
        let item = match found {
            Some(at) => &mut items[at],
            None => {
                items.push(Map::new());
                items.last_mut().expect("just added")
            }
        };
        item.insert("title".into(), json!(entry.title));
        item.insert("target".into(), json!(entry.program));
        item.entry("startIn").or_insert(json!(""));
        item.insert("launchOptions".into(), json!(entry.options));
        item.insert("appendArgsToExecutable".into(), json!(false));
        item.insert(FILE.into(), json!(entry.file));
    }
    match existing {
        Some(existing) if before.as_ref() == Some(&items) => Ok(existing.to_vec()),
        _ => Ok((serde_json::to_string_pretty(&items)? + "\n").into_bytes()),
    }
}

/// A list, or a single entry as Steam ROM Manager also reads it.
pub fn read(bytes: &[u8]) -> Result<Vec<Map<String, Value>>, ListError> {
    let bytes = bytes.strip_prefix("\u{feff}".as_bytes()).unwrap_or(bytes);
    match serde_json::from_slice(bytes)? {
        Value::Array(items) => items
            .into_iter()
            .map(|item| match item {
                Value::Object(item) => Ok(item),
                _ => Err(ListError::NotAList),
            })
            .collect(),
        Value::Object(item) => Ok(vec![item]),
        _ => Err(ListError::NotAList),
    }
}

/// The titles that come more than once, in the order of the list.
pub fn shared_titles(bytes: &[u8]) -> Vec<String> {
    let items = read(bytes).unwrap_or_default();
    let mut seen = HashSet::new();
    let titles = items.iter().filter_map(|item| item.get("title")?.as_str());
    titles.filter(|title| !seen.insert(*title)).map(str::to_string).collect()
}
