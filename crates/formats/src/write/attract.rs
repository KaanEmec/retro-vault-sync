//! One list, tag file and emulator file for each console, and a display for the list in the
//! settings of Attract-Mode.
//!
//! Options: `emulator-file` is the place of the emulator file, `displays` the files that can
//! hold the displays, the one in use first.

use super::steam::{core, example, on_device};
use super::{Output, WriteError, media_place, place, shown};
use crate::attract::{self, Displays, Emulator, Game, merge_emulator, merge_list, merge_tags};
use crate::model::{ExportGame, Field, Note};
use crate::paths::{extension, file_stem, parent};
use crate::rules::Target;
use crate::steam_srm::Command;
use crate::systems;
use std::collections::BTreeMap;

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
    let is_missing = |game| out.read(&emulator_file(target, game)).is_none();
    match given {
        Some(given) => Command::parse(given).map(Some).map_err(|why| error(Some(why))),
        None if games.iter().any(is_missing) => Err(error(None)),
        None => Ok(None),
    }
}

fn emulator_file(target: &Target, game: &ExportGame) -> String {
    let path = target.options.get("emulator-file").map_or("", String::as_str);
    place(target, path, game)
}

/// Everything for the games of one console folder.
pub(super) fn console<'a>(
    out: &mut Output,
    root: &str,
    command: Option<&Command>,
    games: &[&'a ExportGame],
) {
    let target = out.target;
    let named = named(out, games);
    let Some(first) = named.values().next().copied() else { return };
    let emulator_file = emulator_file(target, first);
    let emulator = file_stem(&emulator_file);

    let Some(path) = out.active_list(first) else { return };
    let romlist = file_stem(&path);
    let listed: Vec<Game> =
        named.iter().map(|(name, game)| Game { name, fields: fields(target, game) }).collect();
    if !change(out, &path, |old| merge_list(old, emulator, &listed)) {
        return;
    }
    if let Some(tags) = target.field(Field::Favorite).and_then(|rule| rule.file.as_ref()) {
        // A game without the detail keeps what the person chose on the device.
        let marked = |(name, game): (&&'a str, &&ExportGame)| {
            Some((*name, game.fields.get(&Field::Favorite)? == "true"))
        };
        let marked: Vec<(&str, bool)> = named.iter().filter_map(marked).collect();
        let path = place(target, tags, first);
        if marked.iter().any(|(_, is_favourite)| *is_favourite) || out.read(&path).is_some() {
            change(out, &path, |old| merge_tags(old, emulator, &marked));
        }
    }
    if let Some(texts) = target.field(Field::Description).and_then(|rule| rule.file.as_ref()) {
        for game in named.values() {
            let Some(text) = game.fields.get(&Field::Description) else { continue };
            let path = place(target, texts, game);
            // A description that the person cleared leaves an empty file.
            if text.is_empty() && out.read(&path).is_none() {
                continue;
            }
            let same = |old: &Vec<u8>| old.trim_ascii_end() == text.trim_end().as_bytes();
            let old = out.read(&path).filter(same);
            out.put(path, old.unwrap_or_else(|| format!("{text}\n").into_bytes()));
        }
    }
    write_emulator(out, root, command, &emulator_file, &named);
    add_display(out, first, romlist);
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

fn write_emulator(
    out: &mut Output,
    root: &str,
    command: Option<&Command>,
    path: &str,
    named: &Named,
) {
    let target = out.target;
    let Some(first) = named.values().next().copied() else { return };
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
    let emulator = Emulator {
        system: systems::get(&first.system).map_or(&first.folder, |system| system.name),
        games: on_device(root, &place(target, &target.roms.path, first)),
        types,
        artwork,
    };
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

fn add_display(out: &mut Output, game: &ExportGame, romlist: &str) {
    let files = out.target.options.get("displays").map_or("", String::as_str);
    let path = files.split(' ').find(|path| out.read(path).is_some());
    let name = systems::get(&game.system).map_or(game.folder.as_str(), |system| system.name);
    let added = path.and_then(|path| {
        let old = String::from_utf8(out.read(path)?).ok()?;
        Some((path, attract::add_display(&old, name, romlist), old))
    });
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
