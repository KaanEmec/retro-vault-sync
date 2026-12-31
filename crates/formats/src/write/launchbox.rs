//! LaunchBox's XML in `Data/`: the games of each platform, and the rows that make LaunchBox show
//! a platform. What the person has there stays, also what this app doesn't know.
//!
//! A game that is there keeps its ID and the file it starts, and one that the person added also
//! its title, because their own pictures are named after it. LaunchBox finds pictures by the title
//! or the ID, so `settle_titles` settles both before the pictures get their names.

use super::{Destination, Output, place};
use crate::launchbox::document::{Document, Record};
use crate::launchbox::{self, values};
use crate::model::{ExportGame, Field, Note};
use crate::names;
use crate::paths::{file_name, file_stem, resolve};
use crate::rules::Target;
use crate::systems;
use std::collections::{BTreeMap, HashMap, HashSet};

const PLATFORMS: &str = "Data/Platforms.xml";
const PARENTS: &str = "Data/Parents.xml";
const EMULATORS: &str = "Data/Emulators.xml";

/// LaunchBox sets these while playing, so a value that is there wins over the vault's.
const FROM_PLAYING: [Field; 4] =
    [Field::Favorite, Field::PlayCount, Field::PlayTime, Field::LastPlayed];

/// Bytes of a title in the name of a picture. Drives take 255 for the whole name.
const LONGEST: usize = 180;

/// What one platform file already has.
struct Listed {
    /// Position in the file, ID, title and started file of each game.
    games: Vec<(usize, String, String, String)>,
    /// Files that belong to one of the games as its disc, version or tool.
    parts: HashMap<String, String>,
}

/// What a game of the export is in the file.
#[derive(Clone, Copy, PartialEq)]
enum Is {
    /// Position in `Listed::games`.
    There(usize),
    /// The same, but it starts a file of the same name in another place.
    ByName(usize),
    /// A disc, version or tool of another game there.
    Part,
    New,
}

impl Listed {
    fn read(document: &Document) -> Listed {
        let mut listed = Listed { games: Vec::new(), parts: HashMap::new() };
        let mut titles = HashMap::new();
        for (at, record) in document.records().enumerate() {
            let text = |name: &str| record.get(name).trim().to_string();
            match record.name.as_str() {
                "Game" => {
                    titles.insert(text("ID").to_lowercase(), text("Title"));
                    listed.games.push((at, text("ID"), text("Title"), text("ApplicationPath")));
                }
                "AdditionalApplication" => {
                    listed.parts.insert(key(&text("ApplicationPath")), text("GameID"));
                }
                _ => {}
            }
        }
        for game in listed.parts.values_mut() {
            *game = titles.get(&game.to_lowercase()).cloned().unwrap_or_default();
        }
        listed
    }

    /// Finds the games of one platform by the file they start or the ID that an export gave them,
    /// then by the file's name alone. A name counts only when it means one game on both sides.
    fn find(&self, target: &Target, games: &[&ExportGame]) -> Vec<Is> {
        let mut by_file = HashMap::new();
        let mut by_id = HashMap::new();
        for (index, (_, id, _, file)) in self.games.iter().enumerate() {
            by_file.entry(key(file)).or_insert(index);
            by_id.entry(id.to_lowercase()).or_insert(index);
        }
        let mut found: Vec<Is> = games
            .iter()
            .map(|game| {
                let file = key(&path(target, game));
                let there = by_file.get(&file).or_else(|| by_id.get(&new_id(game)));
                match there {
                    Some(index) => Is::There(*index),
                    None if self.parts.contains_key(&file) => Is::Part,
                    None => Is::New,
                }
            })
            .collect();
        let mut ours: HashMap<String, Vec<usize>> = HashMap::new();
        for (index, game) in games.iter().enumerate().filter(|(at, _)| found[*at] == Is::New) {
            ours.entry(bare_name(&game.entry)).or_default().push(index);
        }
        let taken: HashSet<usize> = found
            .iter()
            .filter_map(|is| if let Is::There(at) = is { Some(*at) } else { None })
            .collect();
        let mut theirs: HashMap<String, Vec<usize>> = HashMap::new();
        for (index, (.., file)) in self.games.iter().enumerate() {
            if !taken.contains(&index) {
                theirs.entry(bare_name(file)).or_default().push(index);
            }
        }
        for (name, ours) in ours {
            if let ([ours], Some([theirs])) = (&ours[..], theirs.get(&name).map(Vec::as_slice)) {
                found[*ours] = Is::ByName(*theirs);
            }
        }
        found
    }
}

/// The file of a game as LaunchBox writes it, seen from its own folder.
fn path(target: &Target, game: &ExportGame) -> String {
    format!("{}/{}", place(target, &target.roms.path, game), game.entry).replace('/', "\\")
}

/// A path in one form. One that leads out of LaunchBox's folder stays as it is written.
fn key(path: &str) -> String {
    let slashed = path.replace('\\', "/");
    resolve("", &slashed).unwrap_or(slashed).to_lowercase()
}

/// A file name without its type and disc number, so that a playlist finds the game that starts
/// with the first of its discs.
fn bare_name(path: &str) -> String {
    let path = path.replace('\\', "/");
    let name = file_name(&path);
    let bare = names::disc_name(name).map(|disc| disc.rest);
    bare.unwrap_or_else(|| file_stem(name).to_string()).to_lowercase()
}

/// The ID of a game that LaunchBox doesn't have yet. It is made from the game's file, so that
/// every export gives the same one.
fn new_id(game: &ExportGame) -> String {
    // FNV-1a with 128 bits.
    let mut hash: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    for byte in format!("{}/{}", game.folder, game.entry).to_lowercase().bytes() {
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

/// Whether an export added the game that has this ID in LaunchBox.
fn is_ours(id: &str, game: &ExportGame) -> bool {
    id.trim().eq_ignore_ascii_case(&new_id(game))
}

/// Gives each game that the person added its title in LaunchBox, and the pictures of every game a
/// name that leads to no other. Games that share a title need their ID in it.
pub(super) fn settle_titles(
    target: &Target,
    destination: &Destination,
    games: &mut [&mut ExportGame],
) -> Vec<Note> {
    let mut notes = Vec::new();
    games.sort_by(|a, b| (&a.folder, &a.entry).cmp(&(&b.folder, &b.entry)));
    for games in games.chunk_by_mut(|a, b| a.folder == b.folder) {
        let list = target.lists.first().map(|list| place(target, list, games[0]));
        let bytes = list.and_then(|list| (destination.read)(&list));
        let Some(document) = Document::parse(bytes) else { continue };
        let listed = Listed::read(&document);
        let views: Vec<&ExportGame> = games.iter().map(|game| &**game).collect();
        let found = listed.find(target, &views);
        let mut sharing: HashMap<String, usize> = HashMap::new();
        let mut count = |title: &str| {
            *sharing.entry(launchbox::file_name(title).to_lowercase()).or_default() += 1;
        };
        let mut ours = HashSet::new();
        for (game, is) in views.iter().zip(&found) {
            match is {
                Is::There(index) if is_ours(&listed.games[*index].1, game) => {
                    ours.insert(*index);
                }
                Is::New => {}
                _ => continue,
            }
            count(title(game));
        }
        let others = listed.games.iter().enumerate().filter(|(index, _)| !ours.contains(index));
        others.for_each(|(_, (_, _, title, _))| count(title));
        for (game, is) in games.iter_mut().zip(found) {
            let mut id = new_id(game);
            if let Is::There(index) | Is::ByName(index) = is
                && !ours.contains(&index)
            {
                let (_, own_id, own_title, _) = &listed.games[index];
                id.clone_from(own_id);
                if !own_title.is_empty() && own_title != title(game) {
                    let text = format!(
                        "LaunchBox has this game as {own_title}, and it keeps that title. Its \
                         pictures there are named after it."
                    );
                    let folder = place(target, &target.roms.path, game);
                    let path = Some(format!("{folder}/{}", game.entry).into());
                    notes.push(Note { code: "title-kept".into(), path, text });
                    game.fields.insert(Field::Title, own_title.clone());
                }
            }
            let name = launchbox::file_name(title(game));
            let is_shared = sharing.get(&name.to_lowercase()).is_some_and(|count| *count > 1);
            game.picture_name = Some(picture_name(name, &id, is_shared));
        }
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

/// All platform files with their games, and the rows for new platforms.
pub(super) fn lists(out: &mut Output, games: &[&ExportGame]) {
    let lists = games.chunk_by(|a, b| a.folder == b.folder);
    let lists = lists.filter_map(|games| Some((out.active_list(games[0])?, games)));
    let lists: Vec<(String, &[&ExportGame])> = lists.collect();
    let Some(mut platforms) = Document::parse(out.read(PLATFORMS)) else {
        // Nobody can tell which platforms there are.
        out.leave_alone(PLATFORMS.into());
        return lists.into_iter().for_each(|(list, _)| out.leave_alone(list));
    };
    let mut parents = Document::parse(out.read(PARENTS));
    let platform_names: Vec<String> =
        with_name(&platforms, "Platform").map(|row| row.get("Name").trim().to_string()).collect();
    let emulators = Document::parse(out.read(EMULATORS));
    let mut elsewhere = None;
    for (list, games) in lists {
        let Some(mut document) = Document::parse(out.read(&list)) else {
            out.leave_alone(list);
            continue;
        };
        let folder = &games[0].folder;
        let is_it = |name: &str| launchbox::file_name(name).eq_ignore_ascii_case(folder);
        let row = platform_names.iter().find(|name| is_it(name));
        // The folder's name lacks characters such as `/`.
        let known = launchbox::platforms().iter().map(|platform| platform.name);
        let mut known = known.chain(systems::all().iter().map(|system| system.name));
        let name = row.map(String::as_str).or_else(|| known.find(|name| is_it(name)));
        let name = name.unwrap_or(folder);
        let emulator = emulators.as_ref().and_then(|rows| emulator(rows, name));
        let listed = Listed::read(&document);
        let found = listed.find(out.target, games);
        let mut without_emulator = 0;
        for (game, is) in games.iter().zip(found) {
            match is {
                Is::There(index) | Is::ByName(index) => {
                    let (at, _, _, file) = &listed.games[index];
                    update(out.target, &mut document, *at, game, emulator.as_deref());
                    if let Is::ByName(_) = is {
                        let text = format!(
                            "LaunchBox has this game already and starts it from {file}. That \
                             stays, so it doesn't use the file of this export."
                        );
                        note(out, "other-file", game, text);
                    }
                }
                Is::Part => {
                    let whole = &listed.parts[&key(&path(out.target, game))];
                    let text =
                        format!("LaunchBox has this file as a part of {whole}. It stays so.");
                    note(out, "part-of-game", game, text);
                }
                Is::New => {
                    let elsewhere = elsewhere.get_or_insert_with(|| ids_by_list(out));
                    let id = new_id(game);
                    if let Some(other) = elsewhere.get(&id).filter(|other| **other != list) {
                        let text = format!("LaunchBox has this game in {other}. It stays there.");
                        note(out, "other-platform", game, text);
                        continue;
                    }
                    without_emulator += usize::from(emulator.is_none());
                    add(out.target, &mut document, game, name, &id, emulator.as_deref());
                }
            }
        }
        if without_emulator > 0 {
            let text = format!(
                "LaunchBox has no emulator for {name}, so its {without_emulator} new games don't \
                 start yet. Add one there for this platform, close LaunchBox and export again."
            );
            let path = Some(list.clone().into());
            out.notes.push(Note { code: "no-emulator".into(), path, text });
        }
        out.put(list, document.finish());
        if row.is_some() {
            continue;
        }
        platforms.add("Platform", &[("Name", name)]);
        if let Some(parents) = &mut parents {
            let is_there = |row: Record| row.get("PlatformName").trim().eq_ignore_ascii_case(name);
            if !parents.records().any(is_there) {
                parents.add("Parent", &[("PlatformName", name)]);
            }
        }
    }
    match parents {
        Some(parents) => put_shared(out, PARENTS, parents),
        None => out.leave_alone(PARENTS.into()),
    }
    put_shared(out, PLATFORMS, platforms);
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

/// The ID of the emulator that LaunchBox starts a platform's games with.
fn emulator(emulators: &Document, platform: &str) -> Option<String> {
    let is_ours = |row: &Record| row.get("Platform").trim().eq_ignore_ascii_case(platform);
    let rows: Vec<Record> = with_name(emulators, "EmulatorPlatform").filter(is_ours).collect();
    let row =
        rows.iter().find(|row| row.is("Default")).or(rows.first().filter(|_| rows.len() == 1));
    row.map(|row| row.get("Emulator").trim().to_string()).filter(|id| !id.is_empty())
}

/// The platform file of every game in LaunchBox, by ID. A person can move a game to another
/// platform, and LaunchBox must not get its ID twice.
fn ids_by_list(out: &Output) -> HashMap<String, String> {
    let mut found = HashMap::new();
    let folder = "Data/Platforms";
    for name in (out.destination.files)(folder) {
        let list = format!("{folder}/{name}");
        let bytes = (out.destination.read)(&list).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        let ids = text.split("<ID>").skip(1).filter_map(|rest| rest.split_once("</ID>"));
        found.extend(ids.map(|(id, _)| (id.trim().to_lowercase(), list.clone())));
    }
    found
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

/// Changes the details that differ from the vault's. Everything else in the record stays.
fn update(
    target: &Target,
    document: &mut Document,
    at: usize,
    game: &ExportGame,
    emulator: Option<&str>,
) {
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
        if same || old.is_some() && FROM_PLAYING.contains(&field) || old.is_none() && new.is_empty()
        {
            continue;
        }
        document.set(at, &record, element, &new);
        // The copy in whole stars for older versions.
        if field == Field::Rating && !record.get("StarRating").is_empty() {
            let whole = new.split('.').next().unwrap_or_default();
            document.set(at, &record, "StarRating", whole);
        }
    }
    if !is_ours(record.get("ID"), game) {
        return;
    }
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
    let title = written_title(game);
    let mut elements = vec![
        ("ApplicationPath", file.as_str()),
        ("Emulator", emulator.unwrap_or_default()),
        ("ID", id),
        ("Platform", platform),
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
