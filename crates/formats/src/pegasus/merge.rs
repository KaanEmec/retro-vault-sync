//! Writes games into a metadata file and leaves everything else in it as it is.

use super::{
    Entry, Game, KEYS, Metadata, asset, asset_key, console, entry, file_in, is_whole, lines,
    one_line, parse, seen_from, value,
};
use crate::model::{ExportGame, Field};
use crate::paths::{self, file_name, file_stem};
use crate::rules::Target;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

const MARK: char = '\u{feff}';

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
    /// The collections besides that of the console that new games are in, because Pegasus puts a
    /// game into every collection above it.
    pub also_in: Vec<String>,
    /// Files that end like one of ours, whose entries stay as they are.
    pub lookalikes: Vec<String>,
}

/// What the export root is on.
pub struct Drive<'a> {
    /// The names of the files in a folder.
    pub files: &'a dyn Fn(&str) -> Vec<String>,
    /// Whether `Tide.sfc` and `TIDE.sfc` are two files there.
    pub tells_capitals_apart: bool,
}

impl Drive<'_> {
    pub(crate) fn has(&self, file: &str, is_same: fn(&str, &str) -> bool) -> bool {
        let (folder, name) = file.rsplit_once('/').unwrap_or(("", file));
        (self.files)(folder).iter().any(|there| is_same(there, name))
    }

    /// Whether the file is there in any capitals.
    pub(crate) fn finds(&self, file: &str) -> bool {
        self.has(file, |a, b| a.to_lowercase() == b.to_lowercase())
    }
}

/// An entry's way to name a file of ours. The surest is the least.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Named {
    /// A whole path only looks like our file, and can be on another drive.
    is_whole: bool,
    /// Set for the game that asks, see `render`.
    is_respelled: bool,
    /// Pegasus refuses a file that an earlier game has, so the first one counts.
    game: usize,
    file: String,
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
    drive: &Drive,
) -> Result<Merged, NotText> {
    let existing = existing.unwrap_or_default();
    let old = std::str::from_utf8(existing).map_err(|_| NotText)?;
    // The first line can change, and the byte order mark isn't part of it.
    let (mark, old) = old.split_at(if old.starts_with(MARK) { MARK.len_utf8() } else { 0 });
    let metadata = parse(old);
    let known: Vec<Game> = metadata.games().collect();
    let ours: HashSet<String> = games.iter().map(|game| place(folder, game)).collect();
    let ours_in_lower: HashSet<String> = ours.iter().map(|file| file.to_lowercase()).collect();
    let is_known = |file: &str| ours_in_lower.contains(&file.to_lowercase()) || drive.finds(file);
    let mut named: HashMap<String, Vec<Named>> = HashMap::new();
    for (index, game) in known.iter().enumerate() {
        for written in game.files() {
            let Some(file) = file_in(folder, written, is_known) else { continue };
            let is_whole = is_whole(written);
            let one = Named { is_whole, is_respelled: false, game: index, file };
            named.entry(one.file.to_lowercase()).or_default().push(one);
        }
    }
    let find = |game: &ExportGame| {
        let file = place(folder, game);
        let exact = |a: &str, b: &str| a == b;
        // Two files that differ only in case are on a drive that tells them apart.
        let is_another = |theirs: &str| {
            theirs != file
                && (ours.contains(theirs) || drive.has(theirs, exact) && drive.has(&file, exact))
        };
        let all = named.get(&file.to_lowercase())?.iter();
        let all = all.filter(|one| !is_another(&one.file));
        let surest =
            all.map(|one| Named { is_respelled: one.file != file, ..one.clone() }).min()?;
        Some((surest.game, surest.file))
    };
    let mut edits = Edits::default();
    let mut joined = Vec::new();
    let mut taken = HashSet::new();
    let mut added = Vec::new();
    for (index, game) in games.iter().enumerate() {
        match find(game) {
            Some((place, theirs)) if taken.insert(place) => {
                if drive.tells_capitals_apart && theirs != self::place(folder, game) {
                    respell(folder, known[place], &theirs, game, &mut edits);
                }
                change(target, folder, known[place], game, &mut edits)
            }
            Some((place, _)) => joined.push((index, known[place].title().to_string())),
            None => added.push(new_game(target, folder, game)),
        }
    }
    // A link or a mapped drive can lead to our file, and nothing here tells.
    let is_lookalike = |written: &&str| {
        let is_ours = |file: &str| ours_in_lower.contains(&file.to_lowercase());
        let mut seen = seen_from(file_name(folder), written).into_iter();
        let ends_like_ours =
            seen.any(|file| paths::resolve(folder, &file).is_some_and(|file| is_ours(&file)));
        let is_another = |file: String| !is_ours(&file) && drive.finds(&file);
        is_whole(written)
            && ends_like_ours
            && !file_in(folder, written, is_known).is_some_and(is_another)
    };
    let left = known.iter().enumerate().filter(|(index, _)| !taken.contains(index));
    let left = left.flat_map(|(_, game)| game.files().collect::<Vec<_>>());
    let lookalikes = left.filter(is_lookalike).map(String::from).collect();
    let end = old.split('\n').count() - usize::from(old.ends_with('\n') || old.is_empty());
    let mut also_in = Vec::new();
    if let Some(game) = games.first().filter(|_| !added.is_empty()) {
        let (above, next) = place_for_new(&metadata, &game.system, collection);
        also_in = above;
        match next {
            Some(next) => {
                let at = with_comments(old, next);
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
    let bytes = [mark.as_bytes(), &edits.apply(old)].concat();
    Ok(Merged { bytes, joined, also_in, lookalikes })
}

/// The first line of the comments that belong to the collection at this line: those right above
/// it, and otherwise a paragraph of its own above it, such as a banner.
fn with_comments(text: &str, collection: usize) -> usize {
    let lines: Vec<&str> = text.split('\n').take(collection).collect();
    let is_blank = |line: &&&str| line.trim().is_empty();
    let start = |end: usize| {
        end - lines[..end].iter().rev().take_while(|line| line.starts_with('#')).count()
    };
    if start(collection) < collection {
        return start(collection);
    }
    let end = collection - lines.iter().rev().take_while(is_blank).count();
    let banner = start(end);
    // Below other lines a comment is about them.
    let is_alone = lines[..banner].last().iter().all(is_blank);
    if banner < end && is_alone { banner } else { collection }
}

/// The collection for new games is the one with our name, else one of this console, else the first
/// one. They go to its end, before the line of the next collection, because a game joins every
/// collection above it. The names are those of the others that it joins, and that of the first
/// one when none is about the console.
fn place_for_new(metadata: &Metadata, system: &str, ours: &str) -> (Vec<String>, Option<usize>) {
    let name = |entries: &[Entry]| entries[0].values[0].clone();
    let our_name = parse(ours).collections().next().map(name);
    let all: Vec<&[Entry]> = metadata.collections().collect();
    let has_our_name = |entries: &&[Entry]| Some(name(entries)) == our_name;
    let is_ours = |entries: &&[Entry]| console(entries).is_some_and(|known| known.id == system);
    let ours = all.iter().position(has_our_name).or_else(|| all.iter().position(is_ours));
    let at = ours.unwrap_or(0);
    let mut above: Vec<String> = Vec::new();
    for other in all.iter().take(at + 1).map(|entries| name(entries)) {
        // The same name twice is one collection.
        let is_own = ours.is_some_and(|ours| other == name(all[ours]));
        if !is_own && !above.contains(&other) {
            above.push(other);
        }
    }
    (above, all.get(at + 1).map(|next| next[0].lines.start))
}

/// The file of a game below the export root.
fn place(folder: &str, game: &ExportGame) -> String {
    format!("{folder}/{}", game.entry)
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
        add_picture(folder, old, name, path, end, edits);
    }
}

/// Writes the file as it is on the drive, because Pegasus finds only that where case counts. Not
/// elsewhere: Pegasus looks for `media/TIDE` when the list says `TIDE.sfc`.
fn respell(folder: &str, old: Game, theirs: &str, new: &ExportGame, edits: &mut Edits) {
    let is_ours = |written: &String| {
        file_in(folder, written, |file| file == theirs).is_some_and(|file| file == theirs)
    };
    let lines = old.entries.iter().filter(|entry| matches!(&*entry.key, "file" | "files"));
    if let Some(old) = lines.into_iter().find(|entry| entry.values.iter().any(is_ours)) {
        let respelled = |written: &String| match is_ours(written) {
            true => new.entry.clone(),
            false => written.clone(),
        };
        let values: Vec<String> = old.values.iter().map(respelled).collect();
        edits.0.push((old.lines.clone(), entry(&old.key, &values)));
    }
}

/// Themes show the first picture of a kind, so ours goes before the others. An older one of ours
/// with another file type has to go, because its file is gone.
fn add_picture(folder: &str, old: Game, name: &str, path: &str, end: usize, edits: &mut Edits) {
    let kind = asset(name).map(|(usual, _)| usual);
    let same_kind = |entry: &&Entry| {
        asset_key(&entry.key).and_then(asset).is_some_and(|(usual, _)| Some(usual) == kind)
    };
    let there: Vec<&Entry> = old.entries.iter().filter(same_kind).collect();
    let ours = format!("{folder}/{path}");
    let plain = |written: &str| file_in(folder, written, |file| file == ours).unwrap_or_default();
    if there.iter().flat_map(|entry| &entry.values).any(|written| plain(written) == ours) {
        return;
    }
    let at = there.first().map_or(end, |first| first.lines.start);
    edits.0.push((at..at, format!("assets.{name}: {path}\n")));
    let stem = |path: &str| paths::stem(path).to_lowercase();
    let is_older = |written: &String| stem(&plain(written)) == stem(&ours);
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
