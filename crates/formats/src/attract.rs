//! The text files of Attract-Mode and Attract-Mode Plus: lists of games, emulator files, tag
//! files and the displays in the settings.
//!
//! Sources are v2.7.0 of mickelson/attract and commit 2530791 of oomek/attractplus:
//! - `src/fe_info.cpp` holds the columns of a list, which count by position. The first line is
//!   a comment. It also writes the settings of emulators and displays.
//! - `src/fe_util.cpp` reads a value (`token_helper`) and a line of settings.
//! - `src/fe_romlist.cpp` reads tag files: `Name;Emulator` in Plus, only `Name` in the original.
//!   Each of them reads both.

use crate::model::Field;
use crate::paths::resolve;
use crate::playlist::is_windows;
use std::collections::{BTreeMap, HashMap, HashSet};

#[cfg(test)]
mod tests;

/// The columns by position. The last three are in unreleased code of the original.
pub const COLUMNS: [&str; 24] = [
    "Name",
    "Title",
    "Emulator",
    "CloneOf",
    "Year",
    "Manufacturer",
    "Category",
    "Players",
    "Rotation",
    "Control",
    "Status",
    "DisplayCount",
    "DisplayType",
    "AltRomname",
    "AltTitle",
    "Extra",
    "Buttons",
    "Series",
    "Language",
    "Region",
    "Rating",
    "DisplayWidth",
    "DisplayHeight",
    "DisplayRefresh",
];

/// What the program takes away around a value.
const SPACE: [char; 4] = [' ', '\t', '\r', '\n'];

/// What released versions write.
const WRITTEN: usize = 21;
/// A line that the export adds has an empty column behind the last one of any version, which
/// skips it. So the next export knows the line from one of the person.
const ADDED: usize = COLUMNS.len() + 1;
pub const EMULATOR: usize = 2;

pub fn column(name: &str) -> Option<usize> {
    COLUMNS.iter().position(|column| *column == name)
}

/// One value of a line: as it is written, and what it says.
#[derive(Debug, Clone, PartialEq)]
struct Cell<'a> {
    raw: &'a str,
    value: String,
}

/// The values of a line of a list or a tag file. Empty for a comment and an empty line.
pub fn values(line: &str) -> Vec<String> {
    let cells = cells(line);
    // The program looks for the `#` after it has taken the quotes away.
    match cells.first() {
        Some(name) if !name.value.is_empty() && !name.value.starts_with('#') => {
            cells.into_iter().map(|cell| cell.value).collect()
        }
        _ => Vec::new(),
    }
}

fn cells(line: &str) -> Vec<Cell<'_>> {
    let mut rest = line.trim_start_matches('\u{feff}');
    let mut cells = Vec::new();
    loop {
        let (value, end) = quoted(rest).unwrap_or_else(|| {
            let end = rest.find(';').unwrap_or(rest.len());
            (trimmed(&rest[..end]).to_string(), end)
        });
        cells.push(Cell { raw: &rest[..end], value });
        match rest.get(end + 1..) {
            Some(more) => rest = more,
            None => return cells,
        }
    }
}

/// A name with a space at an end can't be written, because the program drops the space.
pub fn trimmed(value: &str) -> &str {
    value.trim_matches(SPACE)
}

/// A value in quotes and where it ends. `None` when it is raw: the program writes a title such
/// as `"Orbit" Again` as it is, because only a `;` needs quotes.
fn quoted(text: &str) -> Option<(String, usize)> {
    let inside = text.trim_start().strip_prefix('"')?;
    let mut value = String::new();
    let mut chars = inside.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' if chars.peek().is_some_and(|(_, next)| *next == '"') => {
                chars.next();
                value.push('"');
            }
            '"' => {
                let after = &inside[at + 1..];
                let gap = after.len() - after.trim_start().len();
                let ends = matches!(after[gap..].chars().next(), None | Some(';'));
                let end = text.len() - after.len() + gap;
                return ends.then(|| (trimmed(&value).to_string(), end));
            }
            c => value.push(c),
        }
    }
    None
}

/// A value as a list or a tag file holds it.
pub fn written(value: &str) -> String {
    if !value.contains(';') && !value.starts_with('"') {
        return value.to_string();
    }
    // A `\` before the last quote would make it part of the value. The program drops the space.
    let space = if value.ends_with('\\') { " " } else { "" };
    format!("\"{}{space}\"", value.replace('"', "\\\""))
}

/// Whether the name in a line is only that of a file. The program looks for it in the folders of
/// its emulator, and a path would lead out of them, on Windows even to a server.
pub fn is_plain(name: &str) -> bool {
    let is_drive = name.as_bytes().get(1) == Some(&b':');
    !is_drive && !name.contains(['/', '\\']) && !["", ".", ".."].contains(&name)
}

/// The vault's form of a value in a list. `None` when it says nothing or has no form there.
pub fn read_value(field: Field, text: &str) -> Option<String> {
    match field {
        Field::ReleaseDate => {
            let digits = text.bytes().take_while(u8::is_ascii_digit).count();
            (digits == 4 && !text.starts_with("0000")).then(|| text[..4].to_string())
        }
        // `2P sim`, `1-4` or `4P alt / 2P sim`: the most that can play.
        Field::Players => {
            let numbers = text.split(|c: char| !c.is_ascii_digit());
            match numbers.filter_map(|number| number.parse::<u32>().ok()).max()? {
                0 => None,
                1 => Some("1".into()),
                most => Some(format!("1-{most}")),
            }
        }
        _ => Some(text.to_string()).filter(|text| !text.is_empty()),
    }
}

/// A value of the vault as the program shows it.
pub fn shown_value(field: Field, value: &str) -> String {
    match field {
        Field::ReleaseDate => value.chars().take(4).collect(),
        Field::Players => value.rsplit('-').next().unwrap_or_default().to_string(),
        _ => value.replace(|c: char| c.is_control(), " ").trim().to_string(),
    }
}

/// The name of a file as it is spelled there, such as that of an emulator.
pub struct Name {
    pub text: String,
    /// No other file differs from it only in case, so another spelling means the same file.
    pub any_case: bool,
}

impl Name {
    fn is(&self, other: &str) -> bool {
        self.text == other || self.any_case && same_letters(&self.text, other)
    }
}

pub fn same_letters(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// One game for a list.
pub struct Game<'a> {
    /// The file name without its type. The program finds the file and the artwork by it.
    pub name: &'a str,
    /// Column, field and the vault's value.
    pub fields: Vec<(usize, Field, &'a str)>,
}

/// The list with these games of an emulator in it. All other lines, and the columns that the
/// vault has nothing for, keep their bytes. `any_case` is for a disk on which names that differ
/// only in case are one file.
pub fn merge_list(existing: &str, emulator: &Name, games: &[Game], any_case: bool) -> String {
    let mut lines = Lines::of(existing);
    if lines.0.is_empty() {
        lines.push(&format!("#{}", COLUMNS[..WRITTEN].join(";")));
    }
    let mut places: HashMap<String, usize> = HashMap::new();
    let mut near: HashMap<String, usize> = HashMap::new();
    for (index, line) in lines.0.iter().enumerate() {
        if let [name, _, other, ..] = &values(line)[..] {
            if !emulator.is(other) {
                continue;
            }
            places.entry(name.clone()).or_insert(index);
            if any_case {
                near.entry(name.to_lowercase()).or_insert(index);
            }
        }
    }
    for game in games {
        let new = game.fields.iter().map(|(column, field, value)| {
            let text = shown_value(*field, value);
            // A game without a title gets its file name, as the program itself does.
            let is_missing = text.is_empty() && *field == Field::Title;
            (*column, *field, if is_missing { game.name.to_string() } else { text })
        });
        let line = places.get(game.name).or_else(|| near.get(&game.name.to_lowercase()));
        match line {
            Some(&index) => {
                let changed = changed_line(&lines.0[index], new);
                if let Some(changed) = changed {
                    lines.set(index, &changed);
                }
            }
            None => {
                let mut cells = vec![String::new(); ADDED];
                cells[0] = written(game.name);
                cells[1] = written(game.name);
                cells[EMULATOR] = written(&emulator.text);
                new.for_each(|(column, _, text)| cells[column] = written(&text));
                lines.push(&cells.join(";"));
            }
        }
    }
    lines.0.concat()
}

/// The names in the lines for an emulator that no export added.
pub fn names_of_the_person(list: &str, emulator: &Name) -> HashSet<String> {
    let lines = list.lines().filter(|line| cells(line).len() != ADDED);
    let named = lines.filter_map(|line| match &values(line)[..] {
        [name, _, other, ..] if emulator.is(other) => Some(name.clone()),
        _ => None,
    });
    named.collect()
}

/// The folders in which the person's emulator file looks for a game before it comes to ours: as
/// they are written there, and below the library if they are in it.
pub fn folders_before_ours(
    existing: &str,
    name: &str,
    emulator: &Emulator,
) -> Vec<(String, Option<String>)> {
    let settings: Vec<(&str, &str)> = existing.lines().filter_map(setting).collect();
    let is_moved = settings.iter().any(|(key, value)| *key == "workdir" && !value.is_empty());
    let last = settings.iter().rfind(|(key, _)| *key == "rompath");
    let written = last.map(|(_, value)| list(value)).unwrap_or_default();
    let ours = below(&emulator.games, emulator.root);
    let folders = written.into_iter().map(|written| {
        let path = whole(&written.replace("[emulator]", name), emulator.root, !is_moved);
        let is_relative = !path.contains(':') && !path.starts_with(['/', '~', '$', '%']);
        let inside = match is_relative && !is_moved {
            true => resolve("", &path),
            false => below(&path, emulator.root),
        };
        let is_ours = same_folder(&path, &emulator.games) || inside.is_some() && inside == ours;
        (!is_ours).then_some((written, inside))
    });
    folders.map_while(|folder| folder).collect()
}

/// A path relative to the library, if it is in it.
fn below(path: &str, root: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    let root = root.trim_end_matches(['/', '\\']);
    let (start, rest) = path.split_at_checked(root.len())?;
    let is_inside = same_folder(start, root) && (rest.is_empty() || rest.starts_with('/'));
    is_inside.then(|| resolve("", rest.trim_start_matches('/')))?
}

/// How many of these games have a line for another emulator too, by its name.
pub fn listed_for_others(
    list: &str,
    ours: &Name,
    names: &HashSet<&str>,
) -> BTreeMap<String, usize> {
    let mut others = BTreeMap::new();
    for line in list.lines().map(values) {
        if let [name, _, emulator, ..] = &line[..]
            && !emulator.is_empty()
            && !ours.is(emulator)
            && names.contains(name.as_str())
        {
            *others.entry(emulator.clone()).or_default() += 1;
        }
    }
    others
}

/// The line with the new values, or `None` when it says the same already.
fn changed_line(line: &str, new: impl Iterator<Item = (usize, Field, String)>) -> Option<String> {
    let line = line.trim_end_matches(['\r', '\n']);
    let cells = cells(line);
    let mut raw: Vec<String> = cells.iter().map(|cell| cell.raw.to_string()).collect();
    let mut is_changed = false;
    for (column, field, text) in new {
        let old = cells.get(column).map_or("", |cell| &cell.value);
        // `2P sim` says more than `2`.
        let same = read_value(field, old).is_some_and(|old| Some(old) == read_value(field, &text));
        if old == text || same {
            continue;
        }
        if raw.len() <= column {
            raw.resize(column + 1, String::new());
        }
        raw[column] = written(&text);
        is_changed = true;
    }
    is_changed.then(|| raw.join(";"))
}

/// The tag file with the favourites in it, and without the other games. A line with only a name
/// already means each of them. `any_case` is as in [`merge_list`].
pub fn merge_tags(
    existing: &str,
    emulator: &Name,
    games: &[(&str, bool)],
    any_case: bool,
) -> String {
    let mut lines = Lines::of(existing);
    let plain = |name: &str| if any_case { name.to_lowercase() } else { name.to_string() };
    // The name in a line that means a game of this emulator.
    let of_ours = |line: &str| match &values(line)[..] {
        [name, emulators @ ..] => {
            let other = emulators.first().filter(|other| !other.is_empty());
            other.is_none_or(|other| emulator.is(other)).then(|| plain(name))
        }
        [] => None,
    };
    let part = |wanted: bool| games.iter().filter(move |(_, marked)| *marked == wanted);
    let others: HashSet<String> = part(false).map(|(name, _)| plain(name)).collect();
    lines.0.retain(|line| of_ours(line).is_none_or(|name| !others.contains(&name)));
    let known: HashSet<String> = lines.0.iter().filter_map(|line| of_ours(line)).collect();
    for (name, _) in part(true).filter(|(name, _)| !known.contains(&plain(name))) {
        lines.push(&format!("{};{}", written(name), written(&emulator.text)));
    }
    lines.0.concat()
}

/// Key and value of a line of settings. `None` for a comment and an empty line.
pub fn setting(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start_matches('\u{feff}').trim();
    let (key, value) = line.split_once([' ', '\t']).unwrap_or((line, ""));
    (!key.is_empty() && !key.starts_with('#')).then(|| (key, value.trim_start()))
}

/// Label and folders of `artwork <label> <folder>;<folder>`. Plus writes the label in quotes.
pub fn artwork(value: &str) -> (&str, Vec<String>) {
    let (label, folders) = match value.strip_prefix('"').and_then(|rest| rest.split_once('"')) {
        Some(quoted) => quoted,
        None => value.split_once([' ', '\t']).unwrap_or((value, "")),
    };
    (label, list(folders))
}

/// The parts of a setting with several values.
pub fn list(value: &str) -> Vec<String> {
    cells(value).into_iter().map(|cell| cell.value).filter(|part| !part.is_empty()).collect()
}

/// What an emulator file needs so that the exported games start and show their artwork. Paths
/// are as the device names them.
pub struct Emulator<'a> {
    /// The folder of the library.
    pub root: &'a str,
    pub system: &'a str,
    pub games: String,
    /// File types with their dot.
    pub types: Vec<String>,
    /// Label and folder.
    pub artwork: Vec<(&'a str, String)>,
}

/// A new emulator file. `args` is `None` when nobody knows what comes after the program.
pub fn new_emulator(emulator: &Emulator, program: &str, args: Option<&str>) -> String {
    let mut text = String::new();
    let types = emulator.types.join(";");
    let settings = [
        ("executable", program),
        ("args", args.unwrap_or_default()),
        ("rompath", &emulator.games),
        ("romext", &types),
        ("system", emulator.system),
    ];
    for (key, value) in settings.iter().filter(|(_, value)| !value.is_empty()) {
        text += &pair(key, value);
        text.push('\n');
    }
    for (label, folder) in &emulator.artwork {
        text += &artwork_line(label, folder);
        text.push('\n');
    }
    text
}

fn pair(key: &str, value: &str) -> String {
    format!("{key:<20} {value}")
}

fn artwork_line(label: &str, folder: &str) -> String {
    format!("artwork    {label:<15} {folder}")
}

/// The person's emulator file with our folders and file types behind theirs. The program and
/// everything else in it stay.
pub fn merge_emulator(existing: &str, emulator: &Emulator) -> String {
    let start = existing
        .lines()
        .filter_map(setting)
        .any(|(key, value)| key == "workdir" && !value.is_empty());
    let same_folder = |old: &str, new: &str| same_folder(&whole(old, emulator.root, !start), new);
    let same_type = |old: &str, new: &str| old.eq_ignore_ascii_case(new);
    let mut lines = Lines::of(existing);
    let mut add = |key: &str, wanted: &[String], same: &dyn Fn(&str, &str) -> bool| {
        let found = lines.0.iter().enumerate().rev().find_map(|(index, line)| {
            let (known, value) = setting(line)?;
            (known == key).then(|| (index, list(value)))
        });
        let there = found.as_ref().map(|(_, there)| there.as_slice()).unwrap_or_default();
        let missing = wanted.iter().filter(|new| !there.iter().any(|old| same(old, new)));
        let missing = missing.cloned().collect::<Vec<_>>().join(";");
        match &found {
            _ if missing.is_empty() => {}
            Some((index, there)) if !there.is_empty() => {
                let line = format!("{};{missing}", lines.0[*index].trim_end());
                lines.set(*index, &line);
            }
            Some((index, _)) => lines.set(*index, &pair(key, &missing)),
            None => lines.push(&pair(key, &missing)),
        }
    };
    add("rompath", std::slice::from_ref(&emulator.games), &same_folder);
    add("romext", &emulator.types, &same_type);
    for (label, folder) in &emulator.artwork {
        let is_there = lines.0.iter().filter_map(|line| setting(line)).any(|(key, value)| {
            let (known, folders) = artwork(value);
            key == "artwork"
                && known.eq_ignore_ascii_case(label)
                && folders.iter().any(|old| same_folder(old, folder))
        });
        if !is_there {
            // Several lines for a label count one after the other.
            lines.push(&artwork_line(label, folder));
        }
    }
    lines.0.concat()
}

/// The whole path of a folder of the library that is written in a shorter way. On Windows the
/// library is the folder of the program, where a relative path starts, elsewhere `~/.attract`.
fn whole(path: &str, root: &str, is_relative_to_program: bool) -> String {
    let path = path.replace('\\', "/");
    let below = |folder: &str, rest: &str| {
        format!("{}/{}", folder.trim_end_matches(['/', '\\']), rest.trim_start_matches('/'))
    };
    if is_windows(root) {
        let inside = path.strip_prefix("$PROGDIR");
        let inside = inside.or_else(|| path.strip_prefix("./").filter(|_| is_relative_to_program));
        let is_plain =
            is_relative_to_program && !path.contains(':') && !path.starts_with(['/', '$', '%']);
        return match inside.or(is_plain.then_some(path.as_str())) {
            Some(inside) => below(root, inside),
            None => path,
        };
    }
    let inside = ["$HOME/.attract/", "~/.attract/"].iter().find_map(|home| path.strip_prefix(home));
    match inside.filter(|_| root.trim_end_matches('/').ends_with("/.attract")) {
        Some(inside) => below(root, inside),
        None => path,
    }
}

fn same_folder(old: &str, new: &str) -> bool {
    let plain = |path: &str| path.replace('\\', "/").trim_end_matches('/').to_string();
    match is_windows(new) {
        true => plain(old).eq_ignore_ascii_case(&plain(new)),
        false => plain(old) == plain(new),
    }
}

/// What an export does to the settings with the displays.
#[derive(Debug, PartialEq)]
pub enum Displays {
    /// A display shows the list already.
    Same,
    Added(String),
    /// There is no display whose layout a new one could use.
    NoLayout,
}

/// Adds a display for a list at the end of the settings, with the layout of the last one, as the
/// program does for a new display. No line that is there changes.
pub fn add_display(existing: &str, name: &str, romlist: &Name) -> Displays {
    let unquoted = |value: &str| value.trim_matches('"').to_string();
    let (mut names, mut layout) = (HashSet::new(), None);
    for (key, value) in existing.lines().filter_map(setting) {
        match key {
            // Before version 1.5 it was `list`.
            "display" | "list" => {
                names.insert(unquoted(value).to_lowercase());
            }
            "romlist" if romlist.is(&unquoted(value)) => return Displays::Same,
            "layout" if !value.is_empty() => layout = Some(value),
            _ => {}
        }
    }
    let Some(layout) = layout else { return Displays::NoLayout };
    // Plus skips a second display with the same name, and would put its settings into another.
    let others = (2..).map(|number| format!("{name} ({number})"));
    let is_free = |name: &String| !names.contains(&name.to_lowercase());
    let name = std::iter::once(name.to_string()).chain(others).find(is_free).unwrap_or_default();
    let mut lines = Lines::of(existing);
    lines.push(&format!("display\t{name}"));
    let settings =
        [("layout", layout), ("romlist", &romlist.text), ("in_cycle", "yes"), ("in_menu", "yes")];
    settings.iter().for_each(|(key, value)| lines.push(&format!("\t{}", pair(key, value))));
    lines.push(&format!("\t{}", pair("filter", "All")));
    lines.push(&format!("\t{}", pair("filter", "Favourites")));
    lines.push(&format!("\t\t{}", pair("rule", "Favourite equals 1")));
    Displays::Added(lines.0.concat())
}

/// The lines of a file with their ends, so that those nobody changes keep their bytes.
struct Lines(Vec<String>);

impl Lines {
    fn of(text: &str) -> Lines {
        Lines(text.split_inclusive('\n').map(str::to_string).collect())
    }

    /// Windows versions write `\r\n`.
    fn end(&self) -> &'static str {
        if self.0.first().is_some_and(|line| line.ends_with("\r\n")) { "\r\n" } else { "\n" }
    }

    fn set(&mut self, index: usize, line: &str) {
        let old = &self.0[index];
        let end = &old[old.trim_end_matches(['\r', '\n']).len()..];
        self.0[index] = format!("{line}{end}");
    }

    fn push(&mut self, line: &str) {
        let end = self.end();
        if let Some(last) = self.0.last_mut().filter(|last| !last.ends_with('\n')) {
            last.push_str(end);
        }
        self.0.push(format!("{line}{end}"));
    }
}
