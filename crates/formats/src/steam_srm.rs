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
use crate::versions::with_version;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

#[cfg(test)]
mod tests;

/// Steam cuts launch options off after this many characters.
pub const MOST_OPTIONS: usize = 259;

/// The name of the key with the game's file. Steam ROM Manager ignores it, and the next export
/// finds its own entries by it.
const FILE: &str = "romFile";

/// The name of the key with the program and launch options that the app wrote last. Steam ROM
/// Manager ignores it too, and the next export knows by it whether the person changed them.
const WRITTEN: &str = "written";

/// What Steam shows, and the name of the game's pictures. Characters that a file name on
/// Windows or a memory card can't hold are replaced, and so are those that Steam ROM Manager
/// changes in a picture's name. A name that the export would change on such a drive, as the
/// engine's `file_names` does, is changed here already, so that the picture keeps the title.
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
    // A picture's name holds 255 bytes. The rest leaves room for a console's mark and a number.
    while out.len() > 200 {
        out.pop();
    }
    // Windows drops dots and spaces at the end of a name.
    let mut out = out.trim().trim_end_matches(['.', ' ']).to_string();
    // Windows reserves these names with any type, and the picture would get `_`.
    let device = out.split('.').next().unwrap_or_default().trim_end_matches(' ');
    let upper = device.to_ascii_uppercase();
    let numbered = ["COM", "LPT"].iter().any(|start| {
        let rest = upper.strip_prefix(start).unwrap_or_default();
        rest.chars().count() == 1 && rest.chars().all(|c| c.is_ascii_digit() || "¹²³".contains(c))
    });
    if numbered || ["CON", "PRN", "AUX", "NUL"].contains(&upper.as_str()) {
        out.insert(device.len(), '_');
    }
    out
}

/// The title of a game, or its file name.
pub fn title_of(game: &ExportGame) -> String {
    let given = game.fields.get(&Field::Title).map(|text| title(text));
    let name = || title(file_stem(game.entry.rsplit('/').next().unwrap_or_default()));
    given.filter(|given| !given.is_empty()).unwrap_or_else(name)
}

/// The title without the version behind it where the game has one there, and otherwise with it.
fn other_title(game: &ExportGame) -> Option<String> {
    let with = || {
        let version = game.fields.get(&Field::Revision)?;
        Some(with_version(game.fields.get(&Field::Title)?, version))
    };
    game.plain_title.clone().or_else(with)
}

/// Gives every game a title of its own, because Steam ROM Manager keeps only the first game with
/// a title. `listed` is the title that the list has for a game. It stays while no other game
/// keeps it, because a new title makes a new shortcut in Steam, and so a game that has or had its
/// version behind its title keeps the one it got first. Other games that share a title get their
/// console's mark, then a number. The order of `games` doesn't matter. Returns the
/// games with other titles than their own, and those titles.
pub fn unique_titles<'a>(
    games: &mut [&mut ExportGame],
    listed: impl Fn(&ExportGame) -> Option<&'a str>,
) -> Vec<(usize, String)> {
    let mut order: Vec<usize> = (0..games.len()).collect();
    order.sort_by(|&a, &b| {
        let key =
            |game: &ExportGame| (game.system.clone(), game.folder.clone(), game.entry.clone());
        key(games[a]).cmp(&key(games[b]))
    });
    let bases: Vec<String> = games.iter().map(|game| title_of(game)).collect();
    let with_mark = |game: &ExportGame, base: &str| {
        let mark = systems::get(&game.system).map_or(game.folder.as_str(), |system| system.mark);
        format!("{base} ({})", title(mark))
    };
    let marked: Vec<String> =
        games.iter().zip(&bases).map(|(game, base)| with_mark(game, base)).collect();
    let mut titles: Vec<Option<String>> = vec![None; games.len()];
    // Names count without their case on Windows.
    let mut kept = HashSet::new();
    for &index in &order {
        let Some(old) = listed(games[index]) else { continue };
        let is_made_of = |base: &str| {
            let marked = with_mark(games[index], base);
            let numbered = old.strip_prefix(&format!("{marked} (")).and_then(|rest| {
                rest.strip_suffix(')').filter(|number| number.parse::<u32>().is_ok())
            });
            old == base || old == marked || numbered.is_some()
        };
        let is_its_own = is_made_of(&bases[index])
            || other_title(games[index]).is_some_and(|other| is_made_of(&title(&other)));
        if is_its_own && kept.insert(old.to_lowercase()) {
            titles[index] = Some(old.to_string());
        }
    }
    let new: Vec<usize> = order.into_iter().filter(|&index| titles[index].is_none()).collect();
    let mut count: HashMap<String, usize> = HashMap::new();
    for &index in &new {
        *count.entry(bases[index].to_lowercase()).or_default() += 1;
    }
    let mut taken = kept.clone();
    taken.extend(new.iter().map(|&index| bases[index].to_lowercase()));
    for index in new {
        let base = bases[index].to_lowercase();
        if count[&base] < 2 && !kept.contains(&base) {
            titles[index] = Some(bases[index].clone());
            continue;
        }
        let mut title = marked[index].clone();
        for number in 2.. {
            if taken.insert(title.to_lowercase()) {
                break;
            }
            title = format!("{} ({number})", marked[index]);
        }
        titles[index] = Some(title);
    }
    let mut changed = Vec::new();
    for (index, title) in titles.into_iter().enumerate() {
        let title = title.expect("every game got one above");
        if title != bases[index] {
            let game = &mut *games[index];
            game.fields.insert(Field::Title, title.clone());
            // The list has it without the version.
            if !title.starts_with(&bases[index]) {
                game.plain_title = None;
            }
            changed.push((index, title));
        }
    }
    changed
}

/// The title of each entry in a list, by the entry's file.
pub fn titles_by_file(bytes: &[u8]) -> HashMap<String, String> {
    let items = read(bytes).unwrap_or_default();
    let pairs = items.iter().filter_map(|item| {
        let text = |key: &str| Some(item.get(key)?.as_str()?.to_string());
        Some((text(FILE)?, text("title")?))
    });
    pairs.collect()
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
    /// A command that can't start the right game says why.
    pub fn parse(text: &str) -> Result<Command, &'static str> {
        let text = text.trim();
        let (program, rest) = match text.strip_prefix('"') {
            Some(quoted) => {
                quoted.split_once('"').ok_or("The quote before the program isn't closed.")?
            }
            None => text.split_once(char::is_whitespace).unwrap_or((text, "")),
        };
        if program.trim().is_empty() {
            return Err("The command needs a program first.");
        }
        // Steam ROM Manager puts the program in quotes.
        if program.contains('"') {
            return Err("The program can't hold a quote.");
        }
        // The file is quoted here, so quotes around it would be doubled.
        let mut arguments =
            rest.trim().replace("\"{file}\"", "{file}").replace("'{file}'", "{file}");
        if !arguments.contains("{file}") {
            arguments = format!("{arguments} {{file}}").trim_start().to_string();
        }
        if !file_stands_alone(&arguments) {
            return Err("Put {file} on its own, with spaces around it. The game's file is quoted \
                        there, and quotes or letters around {file} would break that.");
        }
        Ok(Command { program: program.to_string(), arguments })
    }

    /// The launch options for one game. `file` is the whole path as the computer with Steam
    /// names it, `core` the short name of a RetroArch core, such as `snes9x`.
    pub fn options(&self, file: &str, core: Option<&str>, windows: bool) -> Result<String, Unfit> {
        let core = match self.arguments.contains("{core}") {
            true => core.ok_or(Unfit::NoCore)?,
            false => "",
        };
        let file = quote(file, windows).ok_or(Unfit::Quote)?;
        let options = self.arguments.replace("{core}", core).replace("{file}", &file);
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
    /// The path has a `"`, which a command on Windows can't quote.
    Quote,
}

/// Whether every `{file}` is a word of its own outside quotes, where the quoted file stays one
/// word. In `"--rom={file}"`, the shell would run what the file's name holds.
fn file_stands_alone(arguments: &str) -> bool {
    let mut quote = None;
    let mut escaped = false;
    for (at, c) in arguments.char_indices() {
        if arguments[at..].starts_with("{file}") {
            let before = arguments[..at].chars().next_back();
            let after = arguments[at + "{file}".len()..].chars().next();
            let apart = |c: Option<char>| c.is_none_or(char::is_whitespace);
            if quote.is_some() || !apart(before) || !apart(after) {
                return false;
            }
        }
        match (quote, c) {
            _ if escaped => escaped = false,
            (None | Some('"'), '\\') => escaped = true,
            (None, '"' | '\'') => quote = Some(c),
            (Some(open), c) if c == open => quote = None,
            _ => {}
        }
    }
    true
}

/// One word for the command line. Steam runs the command through `sh` on Linux and macOS, where
/// in `'…'` only `'` needs care. Windows file names can't hold `"`, so a path with one isn't a
/// file there.
pub fn quote(text: &str, windows: bool) -> Option<String> {
    match windows {
        true => (!text.contains('"')).then(|| format!("\"{text}\"")),
        false => Some(format!("'{}'", text.replace('\'', r"'\''"))),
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

/// A list with the export's games in it.
pub struct List {
    pub bytes: Vec<u8>,
    /// Entries whose command the person changed in the list, which stays.
    pub own_command: Vec<usize>,
    /// Entries that share their program and title with another one in the list. Steam ROM Manager
    /// adds only the first.
    pub shared_title: Vec<usize>,
}

/// The list with these games in it. Entries that only the list has, and their unknown keys,
/// stay. An entry gets the new command unless the person changed the one written last. An entry
/// without a record of that is taken as the app's. When nothing changes, the result is
/// `existing`, byte for byte.
pub fn render(entries: &[Entry], existing: Option<&[u8]>) -> Result<List, ListError> {
    let existing = existing.filter(|bytes| !bytes.trim_ascii().is_empty());
    let before = existing.map(read).transpose()?;
    let mut items = before.clone().unwrap_or_default();
    let mut found: HashMap<String, usize> = HashMap::new();
    for (index, item) in items.iter().enumerate() {
        if let Some(file) = item.get(FILE).and_then(Value::as_str) {
            found.entry(file.to_string()).or_insert(index);
        }
    }
    let (mut own_command, mut places) = (Vec::new(), Vec::with_capacity(entries.len()));
    for (index, entry) in entries.iter().enumerate() {
        let at = match found.get(&entry.file) {
            Some(&at) => at,
            None => {
                // In the order of the parser's keys, filled below.
                items.push(Map::from_iter([
                    ("title".into(), json!("")),
                    ("target".into(), json!("")),
                    ("startIn".into(), json!("")),
                    ("launchOptions".into(), json!("")),
                    ("appendArgsToExecutable".into(), json!(false)),
                    (FILE.into(), json!("")),
                ]));
                found.insert(entry.file.clone(), items.len() - 1);
                items.len() - 1
            }
        };
        let item = &mut items[at];
        item.insert("title".into(), json!(entry.title));
        let there = json!([item.get("target"), item.get("launchOptions")]);
        let new = json!([entry.program, entry.options]);
        let is_ours = item.get(WRITTEN).is_none_or(|written| *written == there);
        if is_ours || there == new {
            item.insert("target".into(), json!(entry.program));
            item.insert("launchOptions".into(), json!(entry.options));
            item.insert(WRITTEN.into(), new);
        } else {
            own_command.push(index);
        }
        item.insert(FILE.into(), json!(entry.file));
        places.push(at);
    }
    // Steam ROM Manager tells games apart by their program and title (preview-builder.ts).
    let key = |item: &Map<String, Value>| {
        let text = |key: &str| item.get(key).and_then(Value::as_str).unwrap_or_default();
        (text("target").to_string(), text("title").to_string())
    };
    let mut count: HashMap<(String, String), usize> = HashMap::new();
    for item in &items {
        *count.entry(key(item)).or_default() += 1;
    }
    let shared_title = (0..entries.len()).filter(|&index| count[&key(&items[places[index]])] > 1);
    let shared_title = shared_title.collect();
    let bytes = match existing {
        Some(existing) if before.as_ref() == Some(&items) => existing.to_vec(),
        _ => (serde_json::to_string_pretty(&items)? + "\n").into_bytes(),
    };
    Ok(List { bytes, own_command, shared_title })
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
