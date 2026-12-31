//! `gamelist-userdata.ini` of Recalbox 10 and later: favourites, play counts and emulator choices
//! beside `gamelist.xml`. A value there wins over the same tag in the list, which is how lists of
//! version 9 still count.

use super::dialect::{Dialect, Value, is_absolute};
use super::merge::DEVICE_FIELDS;
use super::{List, ListError};
use crate::model::{ExportGame, Field, Fields};
use crate::rules::{Target, Writer};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Default, PartialEq)]
pub struct UserData {
    /// Path below the system folder, without `./`, to its `(name, value)` pairs in file order.
    pub games: HashMap<String, Vec<(String, String)>>,
    /// Lines whose text isn't UTF-8, such as those with a file name from an old computer.
    pub unreadable: usize,
}

/// `Sea/Voyage.chd:favorite=true,playcount=4` lines. The path ends at the first `:`, and nothing
/// is escaped, as in `SystemData.cpp`. A line without `:` counts for nothing.
pub fn read_user_data(bytes: &[u8]) -> UserData {
    let mut data = UserData::default();
    for line in without_mark(bytes).split(|byte| *byte == b'\n') {
        let Some(line) = readable(line) else {
            data.unreadable += 1;
            continue;
        };
        let Some((path, values)) = line.split_once(':') else { continue };
        let pairs = values.trim().split(',').filter_map(|pair| pair.split_once('='));
        let pairs = pairs.filter(|(name, _)| !name.is_empty());
        let pairs = pairs.map(|(name, value)| (name.to_string(), value.to_string()));
        data.games.insert(path.trim().to_string(), pairs.collect());
    }
    data
}

fn without_mark(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)
}

/// The line as text. UTF-16 has zeros between its letters.
fn readable(line: &[u8]) -> Option<&str> {
    str::from_utf8(line).ok().filter(|line| !line.contains('\0'))
}

/// Puts the values into the entries of the list. Only an entry of the list gets them, because
/// Recalbox ignores a line for a game that its list doesn't name.
pub fn with_user_data(list: &mut List, data: &UserData, dialect: &Dialect) {
    for entry in &mut list.entries {
        for (name, raw) in data.games.get(&entry.file).into_iter().flatten() {
            entry.extra.retain(|(other, _)| other != name);
            let Some(field) = dialect.field(name) else {
                entry.extra.push((name.clone(), raw.clone()));
                continue;
            };
            entry.fields.remove(&field);
            entry.raw.remove(&field);
            match dialect.decode(field, raw) {
                Value::Known(value) => {
                    if raw.trim() != value {
                        entry.raw.insert(field, raw.clone());
                    }
                    entry.fields.insert(field, value);
                }
                // The program's default, such as `favorite=false`, which also wins over the list.
                Value::NotKnown => {}
                Value::Odd => entry.extra.push((name.clone(), raw.clone())),
            }
        }
    }
}

/// The path below the system folder, also of an absolute path. The device's own root isn't known
/// here, but the system folder is.
pub(crate) fn below_folder<'a>(file: &'a str, folder: &str) -> &'a str {
    let below = is_absolute(file).then(|| file.rsplit_once(&format!("/{folder}/"))).flatten();
    below.map_or(file, |(_, below)| below)
}

/// Where a target with a `gamelist.xml` keeps a field, when that is a file beside each list.
fn file_beside_list(target: &Target, field: Field) -> Option<&str> {
    if target.writer != Writer::Gamelist {
        return None;
    }
    target.field(field)?.file.as_deref().filter(|file| file.contains("{folder}"))
}

/// The file for user data of a target that has one, such as `roms/{folder}/gamelist-userdata.ini`.
pub(crate) fn user_data_file(target: &Target) -> Option<&str> {
    target.fields.keys().find_map(|field| file_beside_list(target, *field))
}

/// Whether the target keeps this value in its file for user data, and the file has no form for it.
/// Nothing is escaped there, and the program trims the path.
pub(crate) fn has_no_form(target: &Target, game: &ExportGame, field: Field) -> bool {
    let breaks_line = ['\r', '\n'];
    file_beside_list(target, field).is_some()
        && (game.entry.contains(':')
            || game.entry.contains(breaks_line)
            || game.entry.trim() != game.entry
            || game
                .fields
                .get(&field)
                .is_some_and(|value| value.contains(',') || value.contains(breaks_line)))
}

/// The file for the user data of one system folder with these games in it.
///
/// Only the named values change, by the rules of [`super::render`]: what the device counted stays.
/// A value that only `list` has counts as well, as the program reads both. Everything else keeps
/// its bytes, also a line that can't be read. Empty when there is no file and nothing to put into
/// one.
pub fn render_user_data(
    target: &Target,
    games: &[&ExportGame],
    list: Option<&[u8]>,
    existing: Option<&[u8]>,
) -> Result<Vec<u8>, ListError> {
    let dialect = Dialect::of(&target.product);
    let mut in_list: HashMap<String, Fields> = HashMap::new();
    if let Some(list) = list {
        let entries = super::read(list, dialect)?.entries.into_iter();
        let entries = entries.filter(|entry| !entry.folder && !entry.superseded);
        let folder = games.first().map_or("", |game| &game.folder);
        in_list.extend(
            entries.map(|entry| (below_folder(&entry.file, folder).to_string(), entry.fields)),
        );
    }
    let existing = existing.unwrap_or_default();
    if existing.contains(&0) {
        return Err(ListError::Encoding);
    }
    let old = without_mark(existing);
    let mut lines: Vec<Vec<u8>> =
        old.split_inclusive(|byte| *byte == b'\n').map(<[u8]>::to_vec).collect();
    // The program reads from top to bottom, so the last line for a file counts.
    let by_path = lines.iter().enumerate();
    let by_path =
        by_path.filter_map(|(at, line)| Some((readable(line)?.split_once(':')?.0.trim(), at)));
    let by_path: HashMap<String, usize> = by_path.map(|(path, at)| (path.into(), at)).collect();
    let mut added = String::new();
    let mut seen = HashSet::new();
    for game in games.iter().filter(|game| seen.insert(game.entry.as_str())) {
        let line = by_path.get(&game.entry).map(|at| &mut lines[*at]);
        let text = line.as_deref().and_then(|line| readable(line)?.split_once(':'));
        let (start, rest) = text.unwrap_or((game.entry.as_str(), ""));
        let values = rest.trim_end_matches(['\r', '\n']);
        let end = if line.is_some() { &rest[values.len()..] } else { "\n" };
        let mut pairs: Vec<&str> = values.split(',').filter(|_| !values.is_empty()).collect();
        let before = pairs.clone();
        let known = in_list.get(&game.entry);
        let news = target.fields.iter().filter_map(|(field, rule)| {
            file_beside_list(target, *field)?;
            let value = game.fields.get(field).filter(|_| !has_no_form(target, game, *field))?;
            Some((*field, rule.name.as_str(), value.as_str()))
        });
        let news: Vec<(&str, Option<String>)> = news
            .filter_map(|(field, name, value)| {
                let mut there = before.iter().filter_map(|pair| pair.split_once('='));
                let there = there.rfind(|(other, _)| *other == name).map(|(_, raw)| raw);
                let listed = known.and_then(|fields| fields.get(&field));
                let new = change(dialect, (field, value), there, listed.map(String::as_str))?;
                Some((name, new.map(|new| format!("{name}={new}"))))
            })
            .collect();
        for (name, new) in &news {
            let is_it = |pair: &&str| pair.split_once('=').is_some_and(|(other, _)| other == *name);
            let at = pairs.iter().position(is_it).unwrap_or(pairs.len());
            pairs.retain(|pair| !is_it(pair));
            if let Some(new) = new {
                pairs.insert(at, new);
            }
        }
        if pairs == before {
            continue;
        }
        let new = match pairs.is_empty() {
            true => String::new(),
            false => format!("{start}:{}{end}", pairs.join(",")),
        };
        match line {
            Some(line) => *line = new.into_bytes(),
            None => added += &new,
        }
    }
    let mut out = existing[..existing.len() - old.len()].to_vec();
    out.extend(lines.concat());
    if !added.is_empty() {
        // Without any user data the program writes a single line break.
        if out.trim_ascii().is_empty() {
            out.clear();
        } else if !out.ends_with(b"\n") {
            out.push(b'\n');
        }
        out.extend(added.into_bytes());
    }
    // The program takes an empty file for a broken one.
    if out.is_empty() && !existing.is_empty() {
        out.push(b'\n');
    }
    Ok(out)
}

/// What becomes of one value: `None` when it stays, `Some(None)` when it goes.
fn change(
    dialect: &Dialect,
    (field, value): (Field, &str),
    there: Option<&str>,
    listed: Option<&str>,
) -> Option<Option<String>> {
    let new = dialect.encode(field, value)?;
    let old = match (there, listed) {
        (Some(raw), _) => dialect.decode(field, raw),
        (None, Some(value)) => Value::Known(value.to_string()),
        (None, None) => Value::NotKnown,
    };
    let from_device = DEVICE_FIELDS.contains(&field) && matches!(old, Value::Known(_));
    if from_device || old == Value::Known(value.to_string()) || there == Some(&*new) {
        return None;
    }
    match (new.is_empty(), listed) {
        (false, _) => Some(Some(new)),
        (true, _) if old == Value::NotKnown => None,
        // Without a value here, the one in the list would count again.
        (true, Some(_)) => Some(Some(value.to_string())),
        (true, None) => Some(None),
    }
}
