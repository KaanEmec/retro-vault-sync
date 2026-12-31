//! The emulator chosen for a single game: whether the target has it, and the settings file
//! that Batocera and KNULLI keep it in.

use crate::gamelist::Dialect;
use crate::model::{ExportGame, Field};
use crate::players::{self, Answer};
use crate::rules::Target;
use crate::systems;
use std::collections::{BTreeMap, HashSet};

/// Removes a choice that the target would ignore, and says why. A choice that names only an
/// emulator or only a core is completed.
pub(super) fn check(target: &Target, game: &mut ExportGame) -> Option<String> {
    target.field(Field::Emulator)?;
    let has_core = target.field(Field::Core).is_some();
    let chosen = |field| game.fields.get(&field).map_or("", |value| value.trim());
    let (emulator, core) = match has_core {
        true => (chosen(Field::Emulator), chosen(Field::Core)),
        false => (chosen(Field::Emulator), ""),
    };
    if emulator.is_empty() && core.is_empty() {
        return None;
    }
    let row = systems::folders(&target.folders).and_then(|set| set.for_system(&game.system));
    let listed = row.map_or(&[][..], |row| &row.emulators);
    let found = listed.iter().copied().find(|choice| {
        let (name, own) = if has_core { split(choice) } else { (*choice, "") };
        (emulator.is_empty() || emulator == name)
            // An emulator with a single core of the same name is listed without it.
            && (core.is_empty() || core == own || own.is_empty() && core == name)
    });
    let wanted = [emulator, core].into_iter().filter(|name| !name.is_empty());
    let wanted = wanted.collect::<Vec<_>>().join(" with ");
    let Some(found) = found else {
        remove(game);
        return Some(format!("{} doesn't list {wanted} for this console.", target.name));
    };
    let kind = game.entry.rsplit_once('.').map_or("", |(_, kind)| kind);
    let (name, own) = split(found);
    let refuses = |id| players::opens(&target.product, &game.system, id, kind) == Answer::No;
    if refuses(found) || refuses(name) {
        let problem = format!("{wanted} doesn't open .{kind} files.");
        remove(game);
        return Some(problem);
    }
    let needs_core = has_core && Dialect::of(&target.product).needs_core;
    if needs_core && core.is_empty() {
        let same = listed.iter().filter(|choice| split(choice).0 == name).count();
        if same > 1 {
            let problem = format!("{wanted} needs a core on {}, and none is chosen.", target.name);
            remove(game);
            return Some(problem);
        }
    }
    if has_core && (needs_core || !core.is_empty()) {
        let both =
            [(Field::Emulator, name), (Field::Core, if own.is_empty() { name } else { own })];
        game.fields.extend(both.map(|(field, value)| (field, value.to_string())));
    }
    None
}

fn split(choice: &str) -> (&str, &str) {
    choice.split_once('/').unwrap_or((choice, ""))
}

fn remove(game: &mut ExportGame) {
    game.fields.remove(&Field::Emulator);
    game.fields.remove(&Field::Core);
}

/// Lines such as `psx["Voyage (EU).cue"].core=swanstation`, by their key. An empty value means
/// that the person took the choice back.
pub(super) fn settings(target: &Target, games: &[&ExportGame]) -> BTreeMap<String, String> {
    let mut lines = BTreeMap::new();
    for game in games {
        // The device drops the same characters. It doesn't look at subfolders.
        let file = game.entry.rsplit('/').next().unwrap_or_default().replace(['=', '#'], "");
        for field in [Field::Emulator, Field::Core] {
            if let (Some(rule), Some(value)) = (target.field(field), game.fields.get(&field))
                && !file.contains(['\r', '\n'])
            {
                let key = format!("{}[\"{file}\"].{}", game.folder, rule.name);
                lines.insert(key, value.clone());
            }
        }
    }
    lines
}

/// Sets values in a file with `key=value` lines. All other lines keep their bytes, because the
/// file also holds the person's own settings and passwords.
pub(super) fn set_lines(existing: &[u8], values: &BTreeMap<String, String>) -> Vec<u8> {
    let mut out = Vec::with_capacity(existing.len());
    let mut seen = HashSet::new();
    for line in existing.split_inclusive(|&byte| byte == b'\n') {
        let text = std::str::from_utf8(line).unwrap_or_default();
        let old = text.trim().split_once('=').map(|(key, value)| (key.trim_end(), value));
        let Some((key, old, new)) = old.and_then(|(key, old)| Some((key, old, values.get(key)?)))
        else {
            out.extend_from_slice(line);
            continue;
        };
        seen.insert(key);
        // `auto` is how the device writes that nothing is chosen.
        let new = if new.is_empty() { "auto" } else { new };
        if old.trim() == new {
            out.extend_from_slice(line);
        } else {
            let end = &text[text.trim_end_matches(['\r', '\n']).len()..];
            out.extend_from_slice(format!("{key}={new}{end}").as_bytes());
        }
    }
    for (key, value) in values {
        if !value.is_empty() && !seen.contains(key.as_str()) {
            if !out.is_empty() && !out.ends_with(b"\n") {
                out.push(b'\n');
            }
            out.extend_from_slice(format!("{key}={value}\n").as_bytes());
        }
    }
    out
}
