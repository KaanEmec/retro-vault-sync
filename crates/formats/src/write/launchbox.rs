//! LaunchBox's XML in `Data/`: the games of each platform, and the rows that make LaunchBox show
//! a platform. What the person has there stays, also what this app doesn't know.
//!
//! A game that is there keeps its ID and the file it starts, and one that the person added also
//! its title, because their own pictures are named after it. LaunchBox finds pictures by the title
//! or the ID, so `settle_titles` settles both before the pictures get their names.

mod library;

use super::{Destination, Output, Settled, place};
use crate::launchbox::document::{Document, Record};
use crate::launchbox::{self, values};
use crate::model::{ExportGame, Field, Note};
use crate::paths::{file_name, file_stem};
use crate::read::launchbox::platform_name;
use crate::rules::Target;
use crate::systems;
use library::{File, Is, Library, List, PLATFORMS};
use std::collections::{BTreeMap, HashMap, HashSet};

const PARENTS: &str = "Data/Parents.xml";
const EMULATORS: &str = "Data/Emulators.xml";

/// LaunchBox sets these while playing, so a value that is there wins over the vault's.
const FROM_PLAYING: [Field; 4] =
    [Field::Favorite, Field::PlayCount, Field::PlayTime, Field::LastPlayed];

/// Bytes of a title in the name of a picture. Drives take 255 for the whole name.
const LONGEST: usize = 180;

fn is_same(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

/// The file that starts a game as LaunchBox writes it, seen from its own folder.
fn path(target: &Target, game: &ExportGame) -> String {
    let starts = game.starts.as_ref().filter(|file| !file.is_empty()).unwrap_or(&game.entry);
    format!("{}/{starts}", place(target, &target.roms.path, game)).replace('/', "\\")
}

/// The IDs for a game that LaunchBox doesn't have yet. They are made from its file in the vault's
/// console, so that every export gives the same ones. The first is good unless a person made that
/// game start another file.
fn own_ids(game: &ExportGame) -> impl Iterator<Item = String> {
    let file = format!("{}/{}", game.system, game.entry).to_lowercase();
    (1..).map(move |number| {
        new_id(&if number == 1 { file.clone() } else { format!("{file}|{number}") })
    })
}

fn new_id(text: &str) -> String {
    // FNV-1a with 128 bits.
    let mut hash: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    for byte in text.bytes() {
        hash = (hash ^ u128::from(byte)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
    }
    // The marks of an ID that a program made in its own way (RFC 9562, version 8).
    let hash = hash & !(0xf << 76) | 8 << 76;
    let hex = format!("{:032x}", hash & !(0b11 << 62) | 0b10 << 62);
    [&hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]].join("-")
}

/// The title as the file can hold it.
fn written_title(game: &ExportGame) -> String {
    values::write(Field::Title, title(game)).unwrap_or_default()
}

fn title(game: &ExportGame) -> &str {
    let title = game.fields.get(&Field::Title).map(String::as_str);
    title.filter(|title| !title.trim().is_empty()).unwrap_or(file_stem(file_name(&game.entry)))
}

/// The title that a game of the person's has too: the one before the version behind it.
fn plain_title(game: &ExportGame) -> &str {
    game.plain_title.as_deref().unwrap_or_else(|| title(game))
}

/// The platform of each game: the one that has it already, or for a new game the one with most of
/// the vault's games. Only a console without a platform gets a new one.
pub(super) fn settle_folders(
    target: &Target,
    destination: &Destination,
    games: &[&ExportGame],
) -> Vec<Settled> {
    let library = Library::read(target, destination);
    let found = library.find(games);
    let consoles = library.consoles(games);
    let mut filled: HashMap<String, usize> = HashMap::new();
    for spot in found.iter().filter_map(Is::spot) {
        *filled.entry(library.lists[spot.list].folder.to_lowercase()).or_default() += 1;
    }
    let settled = games.iter().zip(&found).map(|(game, is)| {
        let console = &consoles[game.system.as_str()];
        if let (Some(spot), Some(file)) = (is.spot(), library.file(is)) {
            let games = library.games_folder(game, console, file);
            let is_elsewhere = games.is_none() && library.has(file);
            return Settled {
                folder: library.lists[spot.list].folder.clone(),
                games,
                is_elsewhere,
            };
        }
        let games_in = |folder: &str| filled.get(&folder.to_lowercase()).copied().unwrap_or(0);
        // The last of the best is taken, and the first should be.
        let choices = console.choices().into_iter().rev();
        let folder = choices.max_by_key(|folder| games_in(folder)).unwrap_or(&game.folder);
        Settled { folder: folder.to_string(), games: None, is_elsewhere: false }
    });
    settled.collect()
}

/// Gives each game that the person added its title in LaunchBox, and the pictures of every game a
/// name that leads to no other. Games that share a title need their ID in it.
pub(super) fn settle_titles(
    target: &Target,
    destination: &Destination,
    games: &mut [&mut ExportGame],
) -> Vec<Note> {
    let library = Library::read(target, destination);
    let views: Vec<&ExportGame> = games.iter().map(|game| &**game).collect();
    let found = library.find(&views);
    let mut sharing: HashMap<(String, String), usize> = HashMap::new();
    let key = |folder: &str, title: &str| {
        (folder.to_lowercase(), launchbox::file_name(title).to_lowercase())
    };
    let mut ours = HashSet::new();
    for (game, is) in views.iter().zip(&found) {
        match is {
            Is::There(spot) if library.is_ours(*spot, game) => {
                ours.insert(*spot);
            }
            Is::New { .. } => {}
            _ => continue,
        }
        *sharing.entry(key(&game.folder, title(game))).or_default() += 1;
    }
    for spot in library.spots().filter(|spot| !ours.contains(spot)) {
        let folder = &library.lists[spot.list].folder;
        *sharing.entry(key(folder, &library.entry(spot).title)).or_default() += 1;
    }
    let mut notes = Vec::new();
    for (game, is) in games.iter_mut().zip(found) {
        let id = match is {
            Is::New { id, .. } => id,
            Is::Part(..) => own_ids(game).next().unwrap_or_default(),
            Is::There(spot) | Is::Known(spot) => {
                let entry = library.entry(spot);
                if !ours.contains(&spot) && !entry.title.is_empty() && entry.title != title(game) {
                    if entry.title != plain_title(game) {
                        let text = format!(
                            "LaunchBox has this game as {}, and it keeps that title. Its pictures \
                             there are named after it.",
                            entry.title
                        );
                        let folder = place(target, &target.roms.path, game);
                        let path = Some(format!("{folder}/{}", game.entry).into());
                        notes.push(Note { code: "title-kept".into(), path, text });
                    }
                    game.fields.insert(Field::Title, entry.title.clone());
                    game.plain_title = None;
                }
                entry.id.clone()
            }
        };
        let is_shared =
            sharing.get(&key(&game.folder, title(game))).is_some_and(|count| *count > 1);
        game.picture_name = Some(picture_name(launchbox::file_name(title(game)), &id, is_shared));
    }
    notes
}

/// LaunchBox takes any name with the game's ID in it, so a long title can be cut.
fn picture_name(mut name: String, id: &str, is_shared: bool) -> String {
    if id.is_empty() || !is_shared && name.len() <= LONGEST {
        return name;
    }
    name.truncate(name.floor_char_boundary(LONGEST));
    format!("{}.{id}", name.trim_end())
}

/// A platform file that gets games.
struct Touched {
    /// The platform's name as its row has it.
    name: String,
    emulator: Result<String, &'static str>,
    has_new: bool,
}

/// All platform files with their games, and the rows for new platforms.
pub(super) fn lists(out: &mut Output, games: &[&ExportGame]) {
    let list_of = |game: &ExportGame| {
        out.target.lists.first().map(|list| place(out.target, list, game)).unwrap_or_default()
    };
    let Some(mut platforms) = Document::parse(out.read(PLATFORMS)) else {
        // Nobody can tell which platforms there are.
        let lists: Vec<String> = games.iter().map(|game| list_of(game)).collect();
        out.leave_alone(PLATFORMS.into());
        return lists.into_iter().for_each(|list| out.leave_alone(list));
    };
    let mut library = Library::read(out.target, out.destination);
    let found = library.find(games);
    let mut by_folder: HashMap<&str, Option<usize>> = HashMap::new();
    for game in games {
        by_folder.entry(&game.folder).or_insert_with(|| {
            let path = list_of(game);
            if library.unreadable.iter().any(|list| is_same(list, &path)) {
                return None;
            }
            let there = library.lists.iter().position(|list| is_same(&list.folder, &game.folder));
            there.or_else(|| {
                library.lists.push(List::new(path, game.folder.clone()));
                Some(library.lists.len() - 1)
            })
        });
    }
    for list in &library.unreadable {
        out.leave_alone(list.clone());
    }
    notes(out, &library, games, &found);
    let rows: Vec<Row> = with_name(&platforms, "Platform").map(Row::new).collect();
    let emulators = Document::parse(out.read(EMULATORS));
    let mut touched: BTreeMap<usize, Touched> = BTreeMap::new();
    for (game, is) in games.iter().zip(found) {
        let list = match is.spot() {
            Some(spot) => spot.list,
            None => match by_folder[game.folder.as_str()] {
                Some(list) => list,
                None => continue,
            },
        };
        let touched = touched.entry(list).or_insert_with(|| {
            let name = name_of(&library.lists[list].folder, &rows);
            Touched { emulator: emulator(emulators.as_ref(), &name), name, has_new: false }
        });
        let emulator = touched.emulator.as_deref().ok();
        match is {
            Is::There(spot) => {
                let how = match library.is_ours(spot, game) {
                    true => Change::Whole { emulator },
                    false => Change::Details,
                };
                let at = library.entry(spot).at;
                update(out.target, &mut library.lists[list].document, at, game, how);
            }
            Is::Known(spot) => {
                let at = library.entry(spot).at;
                update(out.target, &mut library.lists[list].document, at, game, Change::Empty);
            }
            Is::Part(..) => {}
            Is::New { id, .. } => {
                let document = &mut library.lists[list].document;
                add(out.target, document, game, &touched.name, &id, emulator);
                touched.has_new = true;
            }
        }
    }
    let mut parents = Document::parse(out.read(PARENTS));
    for (list, documents) in library.lists.into_iter().enumerate() {
        let Some(Touched { name, emulator, has_new }) = touched.remove(&list) else { continue };
        if let (true, Err(why)) = (has_new, emulator) {
            let text = format!(
                "LaunchBox has {why} for {name}, so its new games don't start yet. Set one there \
                 for this platform, close LaunchBox and export again."
            );
            let path = Some(documents.path.clone().into());
            out.notes.push(Note { code: "no-emulator".into(), path, text });
        }
        out.put(documents.path, documents.document.finish());
        let row = rows.iter().find(|row| is_same(&row.name, &platform_name(&name)));
        if row.is_none() {
            platforms.add("Platform", &[("Name", &name)]);
        }
        // An earlier export added the row, but could not read the parents.
        if row.is_none_or(|row| row.is_bare)
            && let Some(parents) = &mut parents
        {
            let is_it = |row: Record| {
                is_same(&platform_name(row.get("PlatformName")), &platform_name(&name))
            };
            if !parents.records().any(is_it) {
                parents.add("Parent", &[("PlatformName", &name)]);
            }
        }
    }
    match parents {
        Some(parents) => put_shared(out, PARENTS, parents),
        None => out.leave_alone(PARENTS.into()),
    }
    put_shared(out, PLATFORMS, platforms);
}

/// A row of a platform.
struct Row {
    /// As it is written, which its games repeat.
    written: String,
    name: String,
    /// It has nothing but the name, as an export adds it.
    is_bare: bool,
}

impl Row {
    fn new(record: Record) -> Row {
        let written = record.get("Name").trim().to_string();
        Row { name: platform_name(&written), written, is_bare: record.has_only("Name") }
    }
}

/// The name of the platform with this folder. The folder lacks characters such as `/`.
fn name_of(folder: &str, rows: &[Row]) -> String {
    let is_it = |name: &str| is_same(&launchbox::file_name(name), folder);
    if let Some(row) = rows.iter().find(|row| is_it(&row.name)) {
        return row.written.clone();
    }
    let known = launchbox::platforms().iter().map(|platform| platform.name);
    let mut known = known.chain(systems::all().iter().map(|system| system.name));
    known.find(|name| is_it(name)).unwrap_or(folder).to_string()
}

/// Says what LaunchBox keeps in another way than the export would, and what it now has twice.
fn notes(out: &mut Output, library: &Library, games: &[&ExportGame], found: &[Is]) {
    let consoles = library.consoles(games);
    let mut several = HashSet::new();
    for (game, is) in games.iter().zip(found) {
        match is {
            Is::There(_) | Is::Known(_) => {
                let Some(file) = library.file(is).filter(|file| !library.is_file_of(game, file))
                else {
                    continue;
                };
                let File { written, .. } = file;
                let mut text = match library.has(file) {
                    true => format!(
                        "LaunchBox has this game already and starts it from {written}. That stays, \
                         and the game isn't copied a second time. The contents weren't compared."
                    ),
                    false => format!(
                        "LaunchBox has this game already and starts it from {written}, where the \
                         app doesn't find it. That stays, so it doesn't use the file of this export."
                    ),
                };
                if let Is::Known(_) = is {
                    text += " It has the same file name and title, so only details that are empty \
                             there are filled in.";
                }
                note(out, "other-file", game, text);
            }
            Is::Part(spot, file) => {
                let whole = &library.entry(*spot).title;
                let mut text =
                    format!("LaunchBox has this file as a part of {whole}. It stays so.");
                if !library.is_file_of(game, file) {
                    text += &format!(
                        " LaunchBox starts it from {}, so it isn't copied a second time. The \
                         contents weren't compared.",
                        file.written
                    );
                }
                note(out, "part-of-game", game, text);
            }
            Is::New { beside, .. } => {
                if game.starts.as_ref().is_some_and(String::is_empty) {
                    let text = "This game is a folder, and LaunchBox can't start one. Choose the \
                                file that starts it in LaunchBox. The next export keeps your choice.";
                    note(out, "not-started", game, text.into());
                }
                if let Some(other) = beside.map(|spot| library.entry(spot)) {
                    let text = format!(
                        "LaunchBox also has {}, which starts {}. Nothing says that they are the \
                         same game, so this one is added beside it.",
                        other.title, other.file.written
                    );
                    note(out, "same-file-name", game, text);
                }
                let choices = consoles[game.system.as_str()].choices();
                if choices.len() > 1 && several.insert((&game.system, &game.folder)) {
                    let text = format!(
                        "LaunchBox has several platforms for this console: {}. New games go to {}.",
                        choices.join(", "),
                        game.folder
                    );
                    note(out, "several-platforms", game, text);
                }
            }
        }
    }
}

fn note(out: &mut Output, code: &str, game: &ExportGame, text: String) {
    let folder = place(out.target, &out.target.roms.path, game);
    out.note(code, &folder, game, text);
}

/// A file of all platforms. Without a new one, nothing makes a file that isn't there.
fn put_shared(out: &mut Output, path: &str, document: Document) {
    if document.is_changed() || out.read(path).is_some() {
        out.put(path.into(), document.finish());
    }
}

fn with_name<'a>(document: &'a Document, name: &'a str) -> impl Iterator<Item = Record> + 'a {
    document.records().filter(move |record| record.name == name)
}

/// The ID of the emulator that LaunchBox starts a platform's games with, or what is there instead.
fn emulator(emulators: Option<&Document>, platform: &str) -> Result<String, &'static str> {
    let is_ours = |row: &Record| {
        is_same(&platform_name(row.get("Platform")), &platform_name(platform))
            && !row.get("Emulator").trim().is_empty()
    };
    let rows = emulators.into_iter().flat_map(|rows| with_name(rows, "EmulatorPlatform"));
    let rows: Vec<Record> = rows.filter(is_ours).collect();
    let row = match &rows[..] {
        [] => return Err("no emulator"),
        [row] => row,
        rows => rows
            .iter()
            .find(|row| row.is("Default"))
            .ok_or("several emulators and no default one")?,
    };
    Ok(row.get("Emulator").trim().to_string())
}

/// Element, field and new text of the details that the target keeps.
fn details<'a>(
    target: &'a Target,
    game: &'a ExportGame,
) -> impl Iterator<Item = (&'a str, Field, &'a str, String)> {
    let kept = target.fields.iter().filter(|(field, _)| **field != Field::Title);
    kept.filter_map(|(field, rule)| {
        let value = game.fields.get(field)?;
        Some((rule.name.as_str(), *field, value.as_str(), values::write(*field, value)?))
    })
}

/// What an export changes in a game that is there.
#[derive(Clone, Copy, PartialEq)]
enum Change<'a> {
    /// Also the title, and an emulator when it has none: an export added the game.
    Whole {
        emulator: Option<&'a str>,
    },
    Details,
    /// Only the details that it lacks.
    Empty,
}

/// Changes the details that differ from the vault's. Everything else in the record stays.
fn update(target: &Target, document: &mut Document, at: usize, game: &ExportGame, how: Change) {
    let record = document.record(at);
    for (element, field, value, new) in details(target, game) {
        let mut text = record.get(element);
        if field == Field::Rating && text.trim().is_empty() {
            text = record.get("StarRating");
        }
        // `false` says the same as an element that isn't there.
        let old = values::read(field, text).filter(|old| old != "false");
        let new = if new == "false" && old.is_none() { String::new() } else { new };
        let same = text.replace('\r', "") == new
            || old.as_ref().is_some_and(|old| old.replace('\r', "") == value.replace('\r', ""));
        let stays = how == Change::Empty || FROM_PLAYING.contains(&field);
        if same || old.is_some() && stays || old.is_none() && new.is_empty() {
            continue;
        }
        document.set(at, &record, element, &new);
        // The copy in whole stars for older versions.
        if field == Field::Rating && !record.get("StarRating").is_empty() {
            let whole = new.split('.').next().unwrap_or_default();
            document.set(at, &record, "StarRating", whole);
        }
    }
    let Change::Whole { emulator } = how else { return };
    let title = written_title(game);
    if record.get("Title").trim() != title.trim() {
        document.set(at, &record, "Title", &title);
    }
    // An earlier export added the game before there was an emulator.
    if let Some(emulator) = emulator.filter(|_| record.get("Emulator").trim().is_empty()) {
        document.set(at, &record, "Emulator", emulator);
    }
}

fn add(
    target: &Target,
    document: &mut Document,
    game: &ExportGame,
    platform: &str,
    id: &str,
    emulator: Option<&str>,
) {
    let file = path(target, game);
    // An import takes the whole folder then, and not the program alone.
    let whole = ExportGame { starts: None, ..game.clone() };
    let whole = game.starts.as_ref().map(|_| path(target, &whole)).unwrap_or_default();
    let title = written_title(game);
    let mut elements = vec![
        ("ApplicationPath", file.as_str()),
        ("Emulator", emulator.unwrap_or_default()),
        ("ID", id),
        ("Platform", platform),
        ("RootFolder", whole.as_str()),
        ("Title", title.as_str()),
    ];
    let details: BTreeMap<&str, String> = details(target, game)
        .filter(|(_, _, _, new)| new != "false")
        .map(|(element, _, _, new)| (element, new))
        .collect();
    elements.extend(details.iter().map(|(element, new)| (*element, new.as_str())));
    document.add("Game", &elements);
}

#[cfg(test)]
mod launchbox_write;
