//! Pegasus: one metadata file in each console folder, and the folders in its own settings.

use super::{Destination, Output, place};
use crate::model::ExportGame;
use crate::paths::file_name;
use crate::pegasus::{self, Drive, Merged, Metadata, is_metadata_file, one_line};
use crate::playlist::same_path;
use crate::rules::Target;
use crate::systems;
use std::collections::{BTreeSet, HashMap};

pub(super) fn metadata(out: &mut Output, games: &[&ExportGame]) {
    let target = out.target;
    let Some(path) = out.active_list(games[0]) else { return };
    let folder = place(target, &target.roms.path, games[0]);
    // Such as the `metadata.txt` that EmuDeck makes. Pegasus reads both, and only ours changes.
    let mut others: Vec<(String, Metadata)> = Vec::new();
    for name in (out.destination.files)(&folder) {
        let other = format!("{folder}/{name}");
        if is_metadata_file(&name) && other != path {
            let bytes = out.read(&other).unwrap_or_default();
            others.push((name, pegasus::parse(&String::from_utf8_lossy(&bytes))));
        }
    }
    let collection = collection(games[0], &others);
    let old = out.read(&path);
    let in_capitals = format!("{folder}/{}", file_name(&path).to_uppercase());
    let drive = Drive {
        files: out.destination.files,
        tells_capitals_apart: (out.destination.read)(&in_capitals).is_none(),
    };
    let Ok(Merged { bytes, joined, also_in, lookalikes }) =
        pegasus::render(target, &folder, &collection, games, old.as_deref(), &drive)
    else {
        return out.leave_alone(path);
    };
    out.put(path, bytes);
    for (index, title) in joined {
        let text = format!("The list has this file as a part of {title}, and that stays so.");
        out.note("shared-entry", &folder, games[index], text);
    }
    if !also_in.is_empty() {
        let text = format!(
            "New games in this list are in the collection {}, because Pegasus puts a game into \
             every collection above it.",
            also_in.join(" and ")
        );
        out.note("other-collection", &folder, games[0], text);
    }
    if let Some(file) = lookalikes.first() {
        let more = match lookalikes.len() {
            1 => String::new(),
            count => format!(" and {} more", count - 1),
        };
        let text = format!(
            "The list names {file}{more}, which can be the same file as a game here. The export \
             can't tell and leaves such entries as they are, so Pegasus may show a game twice."
        );
        out.note("other-path", &folder, games[0], text);
    }
    let mut named: HashMap<String, &str> = HashMap::new();
    for (name, other) in &others {
        let files = other.games().flat_map(|game| game.files().collect::<Vec<_>>());
        let files =
            files.filter_map(|file| pegasus::file_in(&folder, file, |file| drive.finds(file)));
        named.extend(files.map(|file| (file.to_lowercase(), name.as_str())));
    }
    for game in games {
        if let Some(name) = named.get(&format!("{folder}/{}", game.entry).to_lowercase()) {
            let text = format!(
                "{name} beside it names this game too and stays as it is. Pegasus may show the \
                 details from there."
            );
            out.note("other-list", &folder, game, text);
        }
    }
}

/// The lines that open the collection. One of the same name in another file is the same one for
/// Pegasus, so our games are then started by the command that is there.
fn collection(game: &ExportGame, others: &[(String, Metadata)]) -> String {
    let there: BTreeSet<&str> = others
        .iter()
        .flat_map(|(_, other)| other.collections())
        .filter_map(|entries| entries[0].values.first())
        .map(String::as_str)
        .collect();
    let name = match (there.first(), there.len()) {
        (Some(name), 1) => name,
        _ => systems::get(&game.system).map_or(game.folder.as_str(), |system| system.name),
    };
    format!("collection: {}\nshortname: {}\n", one_line(name), game.folder)
}

/// The file with the folders that Pegasus searches, where its settings are at the destination.
/// It makes both files itself. Other programs have a `settings.txt` too, so that one counts only
/// in a folder of Pegasus's name.
pub(super) fn folder_list<'a>(target: &'a Target, destination: &Destination) -> Option<&'a str> {
    let is_in_use = |list: &&String| {
        let folder = list.rsplit_once('/').map_or("", |(folder, _)| folder);
        let is_its_own = folder.ends_with("pegasus-frontend");
        let has = |name: &String| {
            is_its_own && name == "settings.txt" || list.ends_with(&format!("/{name}"))
        };
        (destination.files)(folder).iter().any(has)
    };
    target.folder_lists.iter().find(is_in_use).map(String::as_str)
}

/// Pegasus looks for metadata files only in the folders themselves, not below them.
pub(super) fn add_folders(out: &mut Output, root: &str, list: &str, games: &[&ExportGame]) {
    let old = out.read(list).unwrap_or_default();
    let Ok(text) = std::str::from_utf8(&old) else { return out.leave_alone(list.into()) };
    let same = |line: &str| same_path(line.trim().trim_end_matches(['/', '\\']));
    let without_mark = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut known: BTreeSet<String> = without_mark.lines().map(same).collect();
    let line_end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut new = text.to_string();
    for game in games {
        let folder = place(out.target, &out.target.roms.path, game);
        let folder = format!("{}/{folder}", root.replace('\\', "/").trim_end_matches('/'));
        if known.insert(same(&folder)) {
            if !new.is_empty() && !new.ends_with('\n') {
                new += line_end;
            }
            new += &format!("{folder}{line_end}");
        }
    }
    out.put(list.into(), new.into_bytes());
}
