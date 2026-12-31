//! Writes games into a metadata file and leaves everything else in it as it is.

use super::{Entry, Game, KEYS, asset, asset_key, entry, lines, one_line, parse, value};
use crate::model::{ExportGame, Field};
use crate::paths::file_stem;
use crate::rules::Target;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

/// The file isn't UTF-8 text.
#[derive(Debug, PartialEq, thiserror::Error)]
#[error("the metadata file isn't UTF-8 text")]
pub struct NotText;

#[derive(Debug, PartialEq)]
pub struct Merged {
    pub bytes: Vec<u8>,
    /// Games without an entry of their own, by their position, with the title of the entry that
    /// already names their file beside that of another game.
    pub joined: Vec<(usize, String)>,
}

/// The metadata file of one console folder with these games in it.
///
/// `folder` is that folder below the export root, and `collection` the lines that open the
/// collection when the file has none. Only keys named in the target's rules change, and only for
/// `games`. A field that is missing there stays as it is in the file, and an empty one is
/// cleared. When nothing changes, the result is `existing`, byte for byte.
pub fn render(
    target: &Target,
    folder: &str,
    collection: &str,
    games: &[&ExportGame],
    existing: Option<&[u8]>,
) -> Result<Merged, NotText> {
    let existing = existing.unwrap_or_default();
    let old = std::str::from_utf8(existing).map_err(|_| NotText)?;
    let metadata = parse(old);
    let known: Vec<Game> = metadata.games().collect();
    let mut by_file: HashMap<String, usize> = HashMap::new();
    for (index, game) in known.iter().enumerate() {
        for file in game.files() {
            // Pegasus refuses a file that an earlier game has.
            by_file.entry(below(file, folder)).or_insert(index);
        }
    }
    let mut edits = Edits::default();
    let mut joined = Vec::new();
    let mut taken = HashSet::new();
    let mut added = Vec::new();
    for (index, game) in games.iter().enumerate() {
        match by_file.get(&game.entry) {
            Some(place) if taken.insert(*place) => {
                change(target, folder, known[*place], game, &mut edits)
            }
            Some(place) => joined.push((index, known[*place].title().to_string())),
            None => added.push(new_game(target, folder, game)),
        }
    }
    let end = old.split('\n').count() - usize::from(old.ends_with('\n') || old.is_empty());
    let mut collections = metadata.collections().skip(1);
    if !added.is_empty() {
        match collections.next() {
            // A game joins every collection above it, so new games go below the first only.
            Some(second) => {
                let at = second[0].lines.start;
                let games = added.iter().map(|game| format!("{game}\n"));
                edits.0.push((at..at, games.collect()));
            }
            None => {
                let has_one = metadata.collections().next().is_some();
                let mut parts = Vec::from_iter((!has_one).then(|| collection.to_string()));
                parts.append(&mut added);
                let gap = if end == 0 { "" } else { "\n" };
                edits.0.push((end..end, format!("{gap}{}", parts.join("\n"))));
            }
        }
    }
    Ok(Merged { bytes: edits.apply(old), joined })
}

/// A file as we write it: `Sea/Voyage.chd`, relative to the console folder.
fn below(written: &str, folder: &str) -> String {
    let mut path = written.replace('\\', "/");
    if path.starts_with('/') || path.get(1..3) == Some(":/") {
        // The device's own root isn't known here, but the console folder is.
        let name = format!("/{}/", folder.rsplit('/').next().unwrap_or(folder));
        if let Some(at) = path.rfind(&name) {
            path = path[at + name.len()..].to_string();
        }
    }
    while let Some(rest) = path.strip_prefix("./") {
        path = rest.to_string();
    }
    path
}

fn title(game: &ExportGame) -> String {
    let title = one_line(game.fields.get(&Field::Title).map_or("", String::as_str));
    if title.is_empty() { file_stem(&game.entry).to_string() } else { title }
}

/// The details that the target keeps and that the vault says something about.
fn details<'a>(
    target: &'a Target,
    game: &'a ExportGame,
) -> impl Iterator<Item = (Field, &'static [&'static str], &'a str, String)> {
    KEYS.iter().filter_map(|&(field, keys)| {
        let key = target.field(field)?.name.as_str();
        let vault = game.fields.get(&field)?;
        Some((field, keys, key, lines(key, field, vault)?))
    })
}

/// Name and place of each picture, relative to the folder of the metadata file.
fn artwork<'a>(
    target: &'a Target,
    folder: &'a str,
    game: &'a ExportGame,
) -> impl Iterator<Item = (&'a str, &'a str)> {
    game.media.iter().filter_map(move |(kind, path)| {
        let slot = target.media.iter().find(|slot| slot.from.contains(kind))?;
        Some((slot.name.as_str(), path.strip_prefix(folder)?.strip_prefix('/')?))
    })
}

fn new_game(target: &Target, folder: &str, game: &ExportGame) -> String {
    let mut text = format!("game: {}\nfile: {}\n", title(game), game.entry);
    details(target, game).for_each(|(.., lines)| text += &lines);
    for (name, path) in artwork(target, folder, game) {
        text += &format!("assets.{name}: {path}\n");
    }
    text
}

fn change(target: &Target, folder: &str, old: Game, new: &ExportGame, edits: &mut Edits) {
    let end = old.entries.last().map_or(0, |last| last.lines.end);
    let title = title(new);
    if new.fields.contains_key(&Field::Title) && old.title() != title {
        edits.0.push((old.entries[0].lines.clone(), format!("game: {title}\n")));
    }
    for (field, keys, _, lines) in details(target, new) {
        let there = |keys: &[&str]| -> Vec<Entry> {
            old.entries[1..].iter().filter(|e| keys.contains(&&*e.key)).cloned().collect()
        };
        let mut entries = there(keys);
        let wanted = value(field, &parse(&lines).entries);
        let mut has = value(field, &entries);
        if field == Field::Description && entries.is_empty() {
            // A reader takes the summary where there is no description.
            has = value(field, &there(&["summary"]));
        }
        if wanted.is_some() && has == wanted {
            continue;
        }
        if entries.is_empty() {
            edits.0.push((end..end, lines));
            continue;
        }
        edits.0.push((entries.remove(0).lines, lines));
        edits.0.extend(entries.into_iter().map(|entry| (entry.lines, String::new())));
    }
    for (name, path) in artwork(target, folder, new) {
        add_picture(old, name, path, end, edits);
    }
}

/// Themes show the first picture of a kind, so ours goes before the others. An older one of ours
/// with another file type has to go, because its file is gone.
fn add_picture(old: Game, name: &str, path: &str, end: usize, edits: &mut Edits) {
    let kind = asset(name).map(|(usual, _)| usual);
    let same_kind = |entry: &&Entry| {
        asset_key(&entry.key).and_then(asset).is_some_and(|(usual, _)| Some(usual) == kind)
    };
    let there: Vec<&Entry> = old.entries.iter().filter(same_kind).collect();
    let plain = |written: &str| written.trim_start_matches("./").to_string();
    if there.iter().flat_map(|entry| &entry.values).any(|written| plain(written) == path) {
        return;
    }
    let at = there.first().map_or(end, |first| first.lines.start);
    edits.0.push((at..at, format!("assets.{name}: {path}\n")));
    let stem = |path: &str| path.rsplit_once('.').map_or(path, |(stem, _)| stem).to_string();
    let is_older = |written: &String| stem(&plain(written)) == stem(path);
    for old in there.into_iter().filter(|entry| entry.values.iter().any(is_older)) {
        let mut rest = old.values.clone();
        rest.retain(|written| !is_older(written));
        let lines = if rest.is_empty() { String::new() } else { entry(&old.key, &rest) };
        edits.0.push((old.lines.clone(), lines));
    }
}

/// New text for ranges of lines.
#[derive(Default)]
struct Edits(Vec<(Range<usize>, String)>);

impl Edits {
    fn apply(mut self, old: &str) -> Vec<u8> {
        if self.0.is_empty() {
            return old.into();
        }
        let line_end = if old.contains("\r\n") { "\r\n" } else { "\n" };
        let mut lines: Vec<String> = old.split_inclusive('\n').map(String::from).collect();
        if let Some(last) = lines.last_mut().filter(|last| !last.ends_with('\n')) {
            *last += line_end;
        }
        // What is added before a line comes before what replaces the line.
        self.0.sort_by_key(|(place, _)| (place.start, place.end));
        let mut out = String::new();
        let mut done = 0;
        for (place, text) in self.0 {
            lines[done..place.start].iter().for_each(|line| out += line);
            // A comment between the lines of a value isn't part of it.
            lines[place.clone()].iter().filter(|line| line.starts_with('#')).for_each(|l| out += l);
            out += &text.replace('\n', line_end);
            done = place.end;
        }
        lines[done..].iter().for_each(|line| out += line);
        out.into_bytes()
    }
}
