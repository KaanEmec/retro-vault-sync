//! One list, tag file and emulator file for each console, and a display for the list in the
//! settings of Attract-Mode.
//!
//! Options: `emulator-file` is the place of the emulator file, `displays` the files that can
//! hold the displays, the one in use first.

use super::steam::{core, example, on_device};
use super::{Output, WriteError, media_place, place, shown};
use crate::attract::{
    self, Displays, Emulator, Game, Name, merge_emulator, merge_list, merge_tags, same_letters,
};
use crate::model::{ExportGame, Field, Note};
use crate::paths::{extension, file_name, file_stem, parent};
use crate::rules::Target;
use crate::steam_srm::Command;
use crate::systems;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The games that belong in one list, by the name that the program finds them by.
type Named<'a> = BTreeMap<&'a str, &'a ExportGame>;

/// The command for emulator files that aren't there yet. Those that are there keep theirs.
pub(super) fn launch(
    target: &Target,
    root: &str,
    given: Option<&str>,
    out: &Output,
    games: &[ExportGame],
) -> Result<Option<Command>, WriteError> {
    let error = |why| WriteError::LaunchCommand {
        target: target.name.clone(),
        example: example(root),
        why,
    };
    let is_missing = |game: &&ExportGame| out.read(&emulator_file(out, game).0).is_none();
    // One of each console, because each look reads the folder.
    let first = games.chunk_by(|a, b| a.folder == b.folder).map(|games| &games[0]);
    let first: Vec<&ExportGame> = first.collect();
    match given {
        Some(given) => Command::parse(given).map(Some).map_err(|why| error(Some(why))),
        None if first.iter().any(is_missing) => Err(error(None)),
        None => Ok(None),
    }
}

fn emulator_file(out: &Output, game: &ExportGame) -> (String, Name) {
    let path = out.target.options.get("emulator-file").map_or("", String::as_str);
    spelled(out, place(out.target, path, game))
}

/// The path of a file with the name that the person gave it, such as `GBA.cfg` for `gba.cfg`.
/// Beside a file that has the name exactly, one in other case stays another one.
fn spelled(out: &Output, path: String) -> (String, Name) {
    let folder = parent(&path);
    let mut names = (out.destination.files)(folder);
    names.retain(|name| same_letters(name, file_name(&path)));
    let is_there = names.iter().any(|name| name == file_name(&path));
    let any_case = names.len() < 2;
    let path = match names.first().filter(|_| !is_there) {
        Some(name) => format!("{folder}/{name}"),
        None => path,
    };
    let text = file_stem(&path).to_string();
    (path, Name { text, any_case })
}

/// The names in a folder, by the name in lower case.
struct Spellings(HashMap<String, Vec<String>>);

impl Spellings {
    fn of(out: &Output, folder: &str) -> Spellings {
        let mut names: HashMap<String, Vec<String>> = HashMap::new();
        for name in (out.destination.files)(folder) {
            names.entry(name.to_lowercase()).or_default().push(name);
        }
        Spellings(names)
    }

    /// The path with the name that the file has, where a file in other case is the same one.
    fn of_file(&self, out: &Output, path: String) -> String {
        let name = file_name(&path);
        match self.0.get(&name.to_lowercase()) {
            Some(there)
                if !there.iter().any(|known| known == name) && out.read(&path).is_some() =>
            {
                format!("{}/{}", parent(&path), there[0])
            }
            _ => path,
        }
    }
}

/// Whether names that differ only in case are one file here, as on Windows and macOS. A file
/// that is there also answers to its name in the other case.
fn ignores_case(out: &Output, path: &str) -> bool {
    let swap = |c: char| {
        if c.is_ascii_lowercase() { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() }
    };
    let other: String = file_name(path).chars().map(swap).collect();
    let names = (out.destination.files)(parent(path));
    other != file_name(path)
        && !names.contains(&other)
        && (out.destination.read)(&format!("{}/{other}", parent(path))).is_some()
}

/// Everything for the games of one console folder.
pub(super) fn console<'a>(
    out: &mut Output,
    root: &str,
    command: Option<&Command>,
    games: &[&'a ExportGame],
) {
    let target = out.target;
    let mut named = named(out, games);
    let Some(first) = named.values().next().copied() else { return };
    let (emulator_file, emulator) = emulator_file(out, first);
    let Some(path) = out.active_list(first) else { return };
    let (path, romlist) = spelled(out, path);
    leave_games_of_the_person(out, root, (&emulator_file, &emulator), &path, &mut named);
    if named.is_empty() {
        return;
    }
    let any_case = ignores_case(out, &path);
    let listed: Vec<Game> =
        named.iter().map(|(name, game)| Game { name, fields: fields(target, game) }).collect();
    note_other_emulators(out, &path, &emulator, &named);
    if !change(out, &path, |old| merge_list(old, &emulator, &listed, any_case)) {
        return;
    }
    if let Some(tags) = target.field(Field::Favorite).and_then(|rule| rule.file.as_ref()) {
        // A game without the detail keeps what the person chose on the device.
        let marked = |(name, game): (&&'a str, &&ExportGame)| {
            Some((*name, game.fields.get(&Field::Favorite)? == "true"))
        };
        let marked: Vec<(&str, bool)> = named.iter().filter_map(marked).collect();
        // The program finds the file by the name of the list.
        let path = place(target, &tags.replace("{folder}", &romlist.text), first);
        let path = Spellings::of(out, parent(&path)).of_file(out, path);
        if marked.iter().any(|(_, is_favourite)| *is_favourite) || out.read(&path).is_some() {
            change(out, &path, |old| merge_tags(old, &emulator, &marked, any_case));
        }
    }
    write_texts(out, &emulator, &named);
    write_emulator(out, root, command, &emulator_file, &named);
    add_display(out, first, &romlist);
}

/// Takes out the games that the person's emulator file would not start, because it finds another
/// game of the same name in a folder before ours. The line and the description are about that one.
fn leave_games_of_the_person(
    out: &mut Output,
    root: &str,
    (emulator_file, emulator): (&str, &Name),
    list: &str,
    named: &mut Named,
) {
    let target = out.target;
    let text = |path: &str| {
        let bytes = out.read(path).unwrap_or_default();
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let there = text(emulator_file);
    let Some(first) = named.values().next().copied() else { return };
    let folders = attract::folders_before_ours(
        &there,
        &emulator.text,
        &our_emulator(target, root, named, first),
    );
    if folders.is_empty() {
        return;
    }
    let any_case = ignores_case(out, emulator_file);
    let plain = |name: &str| if any_case { name.to_lowercase() } else { name.to_string() };
    let theirs: HashSet<String> = attract::names_of_the_person(&text(list), emulator)
        .iter()
        .map(|name| plain(name))
        .collect();
    let mut left: HashSet<&str> = HashSet::new();
    // Games whose file there is the same, so it doesn't matter which one the program starts.
    let mut same: HashSet<&str> = HashSet::new();
    let mut notes = Vec::new();
    for (written, inside) in folders {
        let mut files: HashMap<String, Vec<String>> = HashMap::new();
        for file in inside.iter().flat_map(|folder| (out.destination.files)(folder)) {
            files.entry(plain(file_stem(&file))).or_default().push(file);
        }
        let mut stay = Vec::new();
        for (&name, game) in named.iter() {
            if left.contains(name) || same.contains(name) {
                continue;
            }
            let ours = format!("{}/{}", place(target, &target.roms.path, game), game.entry);
            let is_same = |folder: &str, file: &String| {
                (out.destination.same)(&ours, &format!("{folder}/{file}"))
            };
            let is_other = match (&inside, files.get(&plain(name))) {
                (Some(_), None) => continue,
                (Some(folder), Some(files)) => !files.iter().all(|file| is_same(folder, file)),
                // Nobody looks outside the destination, so only a line says that a game is there.
                (None, _) if theirs.contains(&plain(name)) => true,
                (None, _) => continue,
            };
            if is_other {
                left.insert(name);
                stay.push(name);
            } else {
                same.insert(name);
            }
        }
        if let Some(name) = stay.first() {
            let why = match inside {
                Some(_) => "which has other games with the same names",
                None => "which this export can't compare",
            };
            let text = format!(
                "Your emulator {} first looks in {written}, {why}. So the lines and descriptions \
                 of {} exported games there stay as they are, such as {name}.",
                emulator.text,
                stay.len()
            );
            notes.push(Note { code: "kept-line".into(), path: Some(list.into()), text });
        }
    }
    named.retain(|name, _| !left.contains(name));
    out.notes.extend(notes);
}

/// The descriptions, each in a file of its own.
fn write_texts(out: &mut Output, emulator: &Name, named: &Named) {
    let target = out.target;
    let rule = target.field(Field::Description).and_then(|rule| rule.file.as_ref());
    let (Some(rule), Some(first)) = (rule, named.values().next()) else { return };
    let texts = rule.replace("{folder}", &emulator.text);
    let there = Spellings::of(out, parent(&place(target, &texts, first)));
    for game in named.values() {
        let Some(text) = game.fields.get(&Field::Description) else { continue };
        let path = there.of_file(out, place(target, &texts, game));
        let old = out.read(&path);
        // A description that the person cleared leaves an empty file.
        if text.is_empty() && old.is_none() {
            continue;
        }
        let is_same = |old: &Vec<u8>| {
            String::from_utf8_lossy(old).replace("\r\n", "\n").trim_end() == text.trim_end()
        };
        out.put(path, old.filter(is_same).unwrap_or_else(|| format!("{text}\n").into_bytes()));
    }
}

/// The program shows a game once for each emulator that a list names for it.
fn note_other_emulators(out: &mut Output, list: &str, emulator: &Name, named: &Named) {
    let Some(old) = out.read(list) else { return };
    let names: HashSet<&str> = named.keys().copied().collect();
    let others = attract::listed_for_others(&String::from_utf8_lossy(&old), emulator, &names);
    for (other, games) in others {
        let games = if games == 1 { "1 game is".into() } else { format!("{games} games are") };
        out.notes.push(Note {
            code: "listed-twice".into(),
            path: Some(list.into()),
            text: format!(
                "{games} in this list twice: for your emulator {other} and for {}. Remove the \
                 lines that you don't want.",
                emulator.text
            ),
        });
    }
}

/// Leaves out the games that the program can't tell apart or can't find, and says so.
fn named<'a>(out: &mut Output, games: &[&'a ExportGame]) -> Named<'a> {
    let target = out.target;
    let mut named = Named::new();
    let mut left_out = Vec::new();
    for &game in games {
        // A disc behind a playlist. A game that the person hid has more, and the program has no
        // mark for it, which the report says.
        if game.fields.keys().eq([&Field::Hidden]) {
            continue;
        }
        let shown = shown(target, &game.entry);
        if !shown.dir.is_empty() {
            left_out.push((game, "Attract-Mode doesn't look into subfolders".to_string()));
        } else if shown.stem.starts_with('#') {
            left_out.push((game, "Attract-Mode skips a line that starts with #".to_string()));
        } else if shown.stem != attract::trimmed(shown.stem) {
            let why = "Attract-Mode drops the space at the end of a name and can't find the file";
            left_out.push((game, why.to_string()));
        } else if let Some(other) = named.get(shown.stem).copied() {
            // It starts the file with the shortest name.
            let is_first = game.entry.len() < other.entry.len();
            let (kept, other) = if is_first { (game, other) } else { (other, game) };
            named.insert(shown.stem, kept);
            let why = format!("Attract-Mode would start {} instead", kept.entry);
            left_out.push((other, why));
        } else {
            named.insert(shown.stem, game);
        }
    }
    for (game, why) in left_out {
        let folder = place(target, &target.roms.path, game);
        out.note("not-started", &folder, game, format!("{why}, so it isn't in the list."));
    }
    named
}

fn fields<'a>(target: &Target, game: &'a ExportGame) -> Vec<(usize, Field, &'a str)> {
    let in_list = target.fields.iter().filter(|(_, rule)| rule.file.is_none());
    let column = |(field, rule): (&Field, &crate::rules::FieldRule)| {
        Some((attract::column(&rule.name)?, *field, game.fields.get(field)?.as_str()))
    };
    in_list.filter_map(column).collect()
}

/// Writes a file with what `new` makes of its text. False when it can't be read as text, and
/// then it stays as it is.
fn change(out: &mut Output, path: &str, new: impl Fn(&str) -> String) -> bool {
    let old = out.read(path).unwrap_or_default();
    match String::from_utf8(old) {
        Ok(old) => {
            out.put(path.to_string(), new(&old).into_bytes());
            true
        }
        Err(_) => {
            out.leave_alone(path.to_string());
            false
        }
    }
}

/// What the emulator file needs for these games.
fn our_emulator<'a>(
    target: &'a Target,
    root: &'a str,
    named: &Named,
    first: &'a ExportGame,
) -> Emulator<'a> {
    let mut types: Vec<String> = named.values().map(|game| extension(&game.entry)).collect();
    types.sort();
    types.dedup();
    types.retain(|kind| !kind.is_empty());
    types.iter_mut().for_each(|kind| kind.insert(0, '.'));
    let mut artwork: Vec<(&str, String)> = Vec::new();
    for slot in &target.media {
        let folder = media_place(target, slot, first, &slot.formats[0], false);
        let folder = on_device(root, parent(&folder));
        if !artwork.iter().any(|(label, _)| *label == slot.name) {
            artwork.push((&slot.name, folder));
        }
    }
    Emulator {
        root,
        system: systems::get(&first.system).map_or(&first.folder, |system| system.name),
        games: on_device(root, &place(target, &target.roms.path, first)),
        types,
        artwork,
    }
}

fn write_emulator(
    out: &mut Output,
    root: &str,
    command: Option<&Command>,
    path: &str,
    named: &Named,
) {
    let target = out.target;
    let Some(first) = named.values().next().copied() else { return };
    let emulator = our_emulator(target, root, named, first);
    if out.read(path).is_some() {
        change(out, path, |old| merge_emulator(old, &emulator));
        return;
    }
    let Some(command) = command else { return };
    let core = core(target, &first.system);
    let args = match command.arguments.contains("{core}") {
        true => core.map(|core| command.arguments.replace("{core}", core)),
        false => Some(command.arguments.clone()),
    };
    if args.is_none() {
        out.notes.push(Note {
            code: "not-started".into(),
            path: Some(path.into()),
            text: "No RetroArch core is known for this console. Enter the arguments of its \
                   emulator in Attract-Mode."
                .into(),
        });
    }
    let args = args.map(|args| args.replace("{file}", "\"[romfilename]\""));
    let text = attract::new_emulator(&emulator, &command.program, args.as_deref());
    out.put(path.to_string(), text.into_bytes());
}

fn add_display(out: &mut Output, game: &ExportGame, romlist: &Name) {
    let files = out.target.options.get("displays").map_or("", String::as_str);
    let path = files.split(' ').find(|path| out.read(path).is_some());
    let name = systems::get(&game.system).map_or(game.folder.as_str(), |system| system.name);
    let old = path.and_then(|path| Some((path, String::from_utf8(out.read(path)?))));
    let old = match old {
        Some((path, Err(_))) => return out.leave_alone(path.to_string()),
        Some((path, Ok(old))) => Some((path, old)),
        None => None,
    };
    let added = old.map(|(path, old)| (path, attract::add_display(&old, name, romlist), old));
    match added {
        Some((path, Displays::Added(text), _)) | Some((path, Displays::Same, text)) => {
            out.put(path.to_string(), text.into_bytes());
        }
        // The program makes the settings on its first start, and a display needs a layout.
        None | Some((_, Displays::NoLayout, _)) => {
            if !out.notes.iter().any(|note| note.code == "display-missing") {
                out.notes.push(Note {
                    code: "display-missing".into(),
                    path: None,
                    text: "The settings have no display with a layout yet. Add a display for each \
                           new list in Attract-Mode, or export again after the first one."
                        .into(),
                });
            }
        }
    }
}
