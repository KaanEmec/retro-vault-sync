//! The emulator chosen for a game or a whole console: what the target offers, whether it has a
//! choice, and the settings files that Batocera, KNULLI and RetroBat keep it in.

use crate::gamelist::xml::{self, escape};
use crate::model::{ExportGame, Field, Fields};
use crate::players::{self, Answer};
use crate::rules::Target;
use crate::systems;
use std::collections::{BTreeMap, HashSet};

/// What a person can choose for one console at a target.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    /// As the target shows them, such as `SwanStation` or `libretro/swanstation`.
    pub emulators: Vec<&'static str>,
    /// The one that the target starts without a choice.
    pub usual: &'static str,
    /// Why only single games can have a choice, and not the whole console. `None` when it can.
    pub not_for_console: Option<String>,
    /// Names that only single games can have, and why.
    pub only_for_games: Vec<(&'static str, String)>,
}

/// The emulators that the target lists for a console, in its own words. The error says why
/// there is nothing to choose.
pub fn offer(target: &Target, system: &str) -> Result<Offer, String> {
    let name = &target.name;
    if target.field(Field::Emulator).is_none() {
        return Err(format!("No source says where {name} keeps a chosen emulator."));
    }
    let console = systems::get(system).map_or(system, |system| system.name);
    let row = systems::folders(&target.folders).and_then(|set| set.for_system(system));
    let Some(row) = row else { return Err(format!("{name} has no folder for {console}.")) };
    if row.emulators.is_empty() {
        return Err(format!("The research has no list of {name}'s emulators for {console}."));
    }
    let not_for_console = target
        .console_emulator
        .is_none()
        .then(|| format!("No source says where {name} keeps an emulator for a whole console."));
    let only_for_games = row
        .emulators
        .iter()
        .filter_map(|name| Some((*name, why_not_for_console(target, &row.emulators, name)?)));
    Ok(Offer {
        emulators: row.emulators.clone(),
        usual: row.default_emulator,
        not_for_console,
        only_for_games: only_for_games.collect(),
    })
}

/// Why a listed name can't be written for a whole console, where only its core is.
fn why_not_for_console(target: &Target, listed: &[&str], name: &str) -> Option<String> {
    if !target.console_core_only {
        return None;
    }
    let target = &target.name;
    let core = split(name).1;
    if core.is_empty() {
        return Some(format!(
            "{target} keeps only a core for a whole console, and {name} has none. Choose it for \
             single games."
        ));
    }
    let shared = listed.iter().filter(|other| split(other).1 == core).count() > 1;
    shared.then(|| {
        format!(
            "{target} keeps only a core for a whole console, and {core} belongs to several \
             emulators. Choose it for single games."
        )
    })
}

/// Puts the choice of a name that the target lists into a game's details, in place of what the
/// vault has. Where the target names emulator and core apart, an emulator listed alone gets an
/// empty core: its usual one.
pub fn set_choice(target: &Target, fields: &mut Fields, name: &str) {
    fields.extend(values(target, name).map(|(field, value)| (field, value.to_string())));
}

fn values<'a>(target: &Target, name: &'a str) -> impl Iterator<Item = (Field, &'a str)> {
    let (emulator, core) = match target.field(Field::Core) {
        Some(_) => split(name),
        None => (name, ""),
    };
    let core = target.field(Field::Core).map(|_| (Field::Core, core));
    [(Field::Emulator, emulator)].into_iter().chain(core)
}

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
    if has_core && !core.is_empty() {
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

/// Lines such as `psx.core=swanstation` for the consoles of these games that have a choice, by
/// their key. A choice that the target doesn't list for the console is left out, and said why.
pub(super) fn console_settings(
    target: &Target,
    games: &[&ExportGame],
    consoles: &BTreeMap<String, String>,
    left_out: &mut Vec<String>,
) -> BTreeMap<String, String> {
    let mut lines = BTreeMap::new();
    let mut seen = HashSet::new();
    for game in games.iter().filter(|game| seen.insert((&game.system, &game.folder))) {
        let Some(name) = console_choice(target, game, consoles, left_out) else { continue };
        for (field, value) in values(target, name) {
            if field == Field::Emulator && target.console_core_only {
                continue;
            }
            if let Some(rule) = target.field(field) {
                lines.insert(format!("{}.{}", game.folder, rule.name), value.to_string());
            }
        }
    }
    lines
}

/// The choice for the console of a game, when the target lists it.
pub(super) fn console_choice<'a>(
    target: &Target,
    game: &ExportGame,
    consoles: &'a BTreeMap<String, String>,
    left_out: &mut Vec<String>,
) -> Option<&'a str> {
    let name = consoles.get(&game.system)?;
    let row = systems::folders(&target.folders).and_then(|set| set.for_system(&game.system));
    let listed = row.map_or(&[][..], |row| &row.emulators);
    let console = systems::get(&game.system).map_or(game.system.as_str(), |system| system.name);
    if !listed.contains(&name.as_str()) {
        left_out.push(format!("{} doesn't list {name} for {console}.", target.name));
        return None;
    }
    if let Some(why) = why_not_for_console(target, listed, name) {
        left_out.push(why);
        return None;
    }
    Some(name)
}

/// Sets entries such as `<string name="psx.core" value="swanstation" />` in the `<config>` of an
/// XML settings file. Everything else keeps its bytes, because the file also holds passwords.
/// `None` when the file can't be read as such.
pub(super) fn set_strings(existing: &[u8], values: &BTreeMap<String, String>) -> Option<Vec<u8>> {
    let whole = std::str::from_utf8(existing).ok()?;
    let text = whole.strip_prefix('\u{feff}').unwrap_or(whole);
    let top = xml::elements(text).ok()?;
    let config = top.iter().find(|element| element.name == "config")?;
    let entry = |key: &str, value: &str| {
        let attribute = |text: &str| escape(text).replace('"', "&quot;");
        format!("<string name=\"{}\" value=\"{}\" />", attribute(key), attribute(value))
    };
    let mut edits = Vec::new();
    let mut seen = HashSet::new();
    for child in config.children.iter().filter(|child| child.name == "string") {
        let attribute = |name: &str| child.attributes.iter().find(|(n, _)| n == name);
        let Some((_, key)) = attribute("name") else { continue };
        let Some(value) = values.get(key) else { continue };
        seen.insert(key.as_str());
        if attribute("value").map(|(_, old)| old.as_str()) != Some(value) {
            edits.push((child.outer.clone(), entry(key, value)));
        }
    }
    let added: String = values
        .iter()
        .filter(|(key, value)| !value.is_empty() && !seen.contains(key.as_str()))
        .map(|(key, value)| format!("\t{}\n", entry(key, value)))
        .collect();
    if !added.is_empty() {
        let end = config.inner.end;
        let line_start = !text[..end].ends_with('\n');
        let added = if line_start { format!("\n{added}") } else { added };
        edits.push((end..end, added));
    }
    let mut out = text.to_string();
    for (range, new) in edits.into_iter().rev() {
        out.replace_range(range, &new);
    }
    Some([&whole[..whole.len() - text.len()], &out].concat().into_bytes())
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
