//! What a RetroFE collection needs beside its list of details: settings of its own, a line in
//! the main menu, and the names of hidden games. RetroFE lists the files in the folder of games,
//! and the list only adds details to them.

use super::hyperspin::leads_to;
use super::{Output, place, shown};
use crate::descriptors::text::Text;
use crate::model::{ExportGame, Field, Note};
use crate::retrofe::{Collection, Settings, lines};
use crate::systems;
use std::collections::BTreeSet;
use std::path::Path;

pub(super) fn collection(out: &mut Output, games: &[&ExportGame]) {
    let first = games[0];
    let folder = first.folder.as_str();
    note_dots(out, first);
    let is_elsewhere = looks_elsewhere(out, first);
    let ours = out.hyperspin(games, is_elsewhere);
    if !ours.is_empty() {
        details(out, &ours);
    }
    let is_new = settings(out, games);
    menu(out, folder, is_new);
}

/// What the lists and texts of the collection say about these games.
fn details(out: &mut Output, games: &[&ExportGame]) {
    let (target, folder) = (out.target, games[0].folder.as_str());
    show_again(out, games);
    let mut names: Vec<&str> = games.iter().map(|game| shown(target, &game.entry).stem).collect();
    let mut unwritable = Vec::new();
    for flag in [Field::Favorite, Field::Hidden] {
        let Some((path, mut names)) = out.flagged(games, flag) else { continue };
        unwritable.extend(names.extract_if(.., |name| name.contains('#')));
        // In a playlist, a name with a line in front belongs to another collection.
        let whole: Vec<String> = names
            .iter()
            .map(|name| match name.starts_with('_') && flag == Field::Favorite {
                true => format!("_{folder}:{name}"),
                false => name.to_string(),
            })
            .collect();
        out.add_names(path, &whole.iter().map(String::as_str).collect::<Vec<_>>());
    }
    let included = format!("collections/{folder}/include.txt");
    if let Some(old) = out.read(&included)
        && lines(&Text::decode(&old).text).next().is_some()
    {
        // Without a line in there, RetroFE leaves a game out.
        unwritable.extend(names.extract_if(.., |name| name.contains('#')));
        out.add_names(included, &names);
    }
    for game in games.iter().filter(|game| unwritable.contains(&shown(target, &game.entry).stem)) {
        let text = "RetroFE takes everything behind a # as a comment, so this game can't be in its \
                    lists of favourite, hidden or shown games.";
        out.note("unlisted-name", &place(target, &target.roms.path, game), game, text.into());
    }
    descriptions(out, games);
}

/// Whether a folder in the settings, which start from the export root, is ours.
fn is_at(written: &str, ours: &str) -> bool {
    let root = Path::new("");
    leads_to(written, root, root, ours)
}

/// Whether the collection takes its games from another folder than the one we write to.
fn looks_elsewhere(out: &Output, game: &ExportGame) -> bool {
    let folder = game.folder.as_str();
    let text = |path: &str| Text::decode(&out.read(path).unwrap_or_default()).text;
    let (global, own) =
        (text("settings.conf"), text(&format!("collections/{folder}/settings.conf")));
    let global = Settings::new([global.as_str()]);
    let places = global.collection(folder, [own.as_str()]).games();
    let ours = place(out.target, &out.target.roms.path, game);
    // New settings of ours name our folder.
    !own.is_empty()
        && places.is_some_and(|places| !places.split(';').any(|place| is_at(place, &ours)))
}

/// Takes the games that the vault shows out of the list of hidden ones, where an earlier export can
/// have put them.
fn show_again(out: &mut Output, games: &[&ExportGame]) {
    let rule = out.target.field(Field::Hidden).and_then(|rule| rule.file.as_ref());
    let Some(path) = rule.map(|path| place(out.target, path, games[0])) else { return };
    let Some(old) = out.read(&path) else { return };
    let is_shown =
        |game: &&&ExportGame| game.fields.get(&Field::Hidden).is_some_and(|value| value != "true");
    let names: BTreeSet<String> = games
        .iter()
        .filter(is_shown)
        .map(|game| shown(out.target, &game.entry).stem.to_lowercase())
        .collect();
    if names.is_empty() {
        return;
    }
    let text = Text::decode(&old);
    let mut start = 0;
    let mut edits = Vec::new();
    for line in text.text.split_inclusive('\n') {
        let end = start + line.len();
        if lines(line).any(|name| names.contains(&name.to_lowercase())) {
            edits.push((start..end, String::new()));
        }
        start = end;
    }
    match text.splice(&old, &edits) {
        Ok(new) => out.put(path, new),
        Err(_) => out.leave_alone(path),
    }
}

/// `VTech V.Smile` would get the details of a collection `VTech V`.
fn note_dots(out: &mut Output, game: &ExportGame) {
    let usual = systems::folders("hyperspin").and_then(|set| set.for_system(&game.system));
    let Some(usual) = usual.map(|usual| usual.name).filter(|usual| usual.contains('.')) else {
        return;
    };
    let text = format!(
        "RetroFE reads the name of a collection only up to its first dot, so {usual} is called {} \
         there.",
        game.folder
    );
    let path = Some(format!("collections/{}", game.folder).into());
    out.notes.push(Note { code: "renamed-console".into(), path, text });
}

fn descriptions(out: &mut Output, games: &[&ExportGame]) {
    let target = out.target;
    let rule = target.field(Field::Description).and_then(|rule| rule.file.as_ref());
    for (path, game) in rule.iter().flat_map(|path| games.iter().map(move |game| (path, game))) {
        let Some(text) = game.fields.get(&Field::Description) else { continue };
        let path = place(target, path, game);
        // The first of two games with the same name keeps the file.
        if out.files.contains_key(&path) || (text.is_empty() && out.read(&path).is_none()) {
            continue;
        }
        let same = |old: &Vec<u8>| Text::decode(old).text.trim() == text.trim();
        let new = out.read(&path).filter(same).unwrap_or_else(|| format!("{text}\n").into_bytes());
        out.put(path, new);
    }
}

/// True for a collection that isn't there yet.
fn settings(out: &mut Output, games: &[&ExportGame]) -> bool {
    let target = out.target;
    let folder = games[0].folder.as_str();
    let path = format!("collections/{folder}/settings.conf");
    let types: BTreeSet<&str> = games
        .iter()
        .filter_map(|game| shown(target, &game.entry).name.rsplit_once('.'))
        .map(|(_, kind)| kind)
        .collect();
    let games_folder = place(target, &target.roms.path, games[0]);
    let mut artwork: Vec<(&str, String)> = Vec::new();
    for slot in &target.media {
        if artwork.iter().all(|(name, _)| *name != slot.name) {
            artwork
                .push((&slot.name, format!("collections/{folder}/medium_artwork/{}", slot.name)));
        }
    }
    artwork.push(("story", format!("collections/{folder}/medium_artwork/story")));
    let Some(old) = out.read(&path) else {
        // Written out, because the settings of the whole RetroFE can move the usual folders.
        let types: Vec<&str> = types.into_iter().collect();
        let mut text = format!(
            "list.path = {games_folder}\nlist.extensions = {}\nlist.includeMissingItems = false\n\
             list.menuSort = yes\nlauncher = {folder}\n",
            types.join(",")
        );
        for (name, place) in artwork {
            text += &format!("media.{name} = {place}\n");
        }
        out.put(path, text.into_bytes());
        return true;
    };
    let global = out.read("settings.conf").unwrap_or_default();
    let (global, text) = (Text::decode(&global).text, Text::decode(&old));
    let global = Settings::new([global.as_str()]);
    let collection = global.collection(folder, [text.text.as_str()]);
    for (what, place) in elsewhere(&collection, &games_folder, &artwork) {
        let text = format!(
            "{folder} takes its {what} from {place}, so RetroFE doesn't see the exported ones."
        );
        let path = Some(path.clone().into());
        out.notes.push(Note { code: "other-folder".into(), path, text });
    }
    let known = collection.types();
    let missing: Vec<&str> =
        types.into_iter().filter(|kind| !known.iter().any(|known| known == kind)).collect();
    match add_types(&old, &text, &missing) {
        Some(new) => out.put(path, new),
        None => out.leave_alone(path),
    }
    false
}

/// What the collection's settings take from another place than the one that an export writes to.
fn elsewhere(
    collection: &Collection,
    games: &str,
    artwork: &[(&str, String)],
) -> Vec<(&'static str, String)> {
    let is_other = |place: &String, ours: &str| !place.split(';').any(|place| is_at(place, ours));
    let games = collection.games().filter(|place| is_other(place, games));
    let pictures = artwork
        .iter()
        .find_map(|(name, ours)| collection.artwork(name).filter(|place| is_other(place, ours)));
    let list = Some(collection.details()).filter(|name| name != collection.name);
    let list = list.map(|name| format!("the list {name}"));
    let found = [("games", games), ("pictures", pictures), ("titles and details", list)];
    found.into_iter().filter_map(|(what, place)| Some((what, place?))).collect()
}

/// Adds file types to `list.extensions`. Every other byte stays.
fn add_types(old: &[u8], text: &Text, types: &[&str]) -> Option<Vec<u8>> {
    if types.is_empty() {
        return Some(old.to_vec());
    }
    let mut start = 0;
    let mut place = None;
    for line in text.text.split_inclusive('\n') {
        let counts = line.split(['#', '\r', '\n']).next().unwrap_or_default().trim_end();
        if counts.split_once('=').is_some_and(|(key, _)| key.trim() == "list.extensions") {
            let comma = if counts.ends_with(['=', ',']) { "" } else { "," };
            place = Some((start + counts.len(), format!("{comma}{}", types.join(","))));
        }
        start += line.len();
    }
    let (at, new) = place.unwrap_or_else(|| {
        let line = if text.text.is_empty() || text.text.ends_with('\n') { "" } else { "\n" };
        (start, format!("{line}list.extensions = {}\n", types.join(",")))
    });
    text.splice(old, &[(at..at, new)]).ok()
}

/// RetroFE starts with the collection `Main` or another one, and shows the collections that its
/// menu names. The person can have taken an older collection out of it.
fn menu(out: &mut Output, folder: &str, is_new: bool) {
    let global = Text::decode(&out.read("settings.conf").unwrap_or_default()).text;
    let global = Settings::new([global.as_str()]);
    let first = global.value("firstCollection").unwrap_or("Main");
    if first == ".." || first.contains(['/', '\\', ':']) {
        // No name of a collection, and it could lead out of the folder.
        let text = format!("Add the collection {folder} to your menu, so that RetroFE shows it.");
        let path = Some("settings.conf".into());
        out.notes.push(Note { code: "own-menu".into(), path, text });
        return;
    }
    let menu = format!("collections/{first}/menu.txt");
    let old = out.read(&menu);
    let is_there = old.as_ref().is_some_and(|old| {
        lines(&Text::decode(old).text).any(|line| line.eq_ignore_ascii_case(folder))
    });
    if is_there || (is_new && old.is_some()) {
        return out.add_names(menu, &[folder]);
    }
    // Without `menu.txt`, RetroFE looks for these two. A new `menu.txt` would hide them.
    let one_each = format!("collections/{first}/menu");
    let names = (out.destination.files)(&one_each);
    let own = format!("{one_each}/{folder}.txt");
    if let Some(old) = out.read(&own) {
        return out.put(own, old);
    }
    if !is_new {
        // It stays as it is. A menu that can't be read looks like this too, and is reported.
        if let Some(old) = old {
            out.put(menu, old);
        }
        return;
    }
    if names.iter().any(|name| name.to_lowercase().ends_with(".txt")) {
        // Only the name counts.
        return out.put(own, b"\n".to_vec());
    }
    let old = format!("collections/{first}/menu.xml");
    if out.read(&old).is_some() {
        let text = format!("Add the collection {folder} to this menu, so that RetroFE shows it.");
        out.notes.push(Note { code: "own-menu".into(), path: Some(old.into()), text });
        return;
    }
    out.add_names(menu, &[folder]);
}
