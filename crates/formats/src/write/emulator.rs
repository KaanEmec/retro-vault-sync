//! The emulator chosen for a game or a whole console: what the target offers, whether it has a
//! choice, and the settings files that Batocera, KNULLI and RetroBat keep it in.

use super::{Output, shown};
use crate::gamelist::xml::{self, escape};
use crate::gamelist::{self, Dialect};
use crate::model::{ChangedThere, Choices, ExportGame, Field, Fields, Note};
use crate::players::{self, Answer};
use crate::rules::Target;
use crate::systems;
use std::collections::{BTreeMap, HashMap, HashSet};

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
        .filter_map(|name| Some((*name, why_not_for_console(target, row.default_emulator, name)?)));
    Ok(Offer {
        emulators: row.emulators.clone(),
        usual: row.default_emulator,
        not_for_console,
        only_for_games: only_for_games.collect(),
    })
}

/// Why a listed name can't be written for a whole console, where only its core is. The launcher
/// then takes the core only with the console's usual emulator.
fn why_not_for_console(target: &Target, usual: &str, name: &str) -> Option<String> {
    if !target.console_core_only {
        return None;
    }
    let (emulator, core) = split(name);
    let usual = split(usual).0;
    (emulator != usual || core.is_empty()).then(|| {
        format!(
            "{} keeps only a core for a whole console, and takes it only with its usual \
             emulator, {usual}. Choose {name} for single games.",
            target.name
        )
    })
}

/// Why the target would ignore this name as the choice for a whole console. `None` when it
/// takes it.
pub fn console_refuses(target: &Target, system: &str, name: &str) -> Option<String> {
    let row = systems::folders(&target.folders).and_then(|set| set.for_system(system));
    let console = systems::get(system).map_or(system, |system| system.name);
    let Some(row) = row.filter(|row| row.emulators.contains(&name)) else {
        return Some(format!("{} doesn't list {name} for {console}.", target.name));
    };
    why_not_for_console(target, row.default_emulator, name)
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

/// What the app has at the destination after an export: the emulator choices of
/// [`crate::model::Rendered`] whose files were written, and the earlier values of the others.
pub fn written_after(
    (emulators, files): (&BTreeMap<String, String>, &BTreeMap<String, String>),
    earlier: &BTreeMap<String, String>,
    is_written: impl Fn(&str) -> bool,
) -> BTreeMap<String, String> {
    let mut written = emulators.clone();
    for (key, path) in files {
        if !is_written(path) {
            match earlier.get(key) {
                Some(value) => written.insert(key.clone(), value.clone()),
                None => written.remove(key),
            };
        }
    }
    written
}

/// Lines such as `psx["Voyage (EU).cue"].core=swanstation` for the games that have a choice,
/// by their key. An empty value takes a choice back.
pub(super) fn settings(target: &Target, games: &[&ExportGame]) -> BTreeMap<String, String> {
    let mut lines = BTreeMap::new();
    for game in games {
        for field in [Field::Emulator, Field::Core] {
            if let (Some(key), Some(value)) =
                (game_key(target, game, field), game.fields.get(&field))
            {
                lines.insert(key, value.clone());
            }
        }
    }
    lines
}

/// The key of a game's line in a settings file, such as `psx["Voyage (EU).cue"].core`.
fn game_key(target: &Target, game: &ExportGame, field: Field) -> Option<String> {
    // The device drops the same characters. It doesn't look at subfolders.
    let file = game.entry.rsplit('/').next().unwrap_or_default().replace(['=', '#'], "");
    let rule = target.field(field)?;
    (!file.contains(['\r', '\n'])).then(|| format!("{}[\"{file}\"].{}", game.folder, rule.name))
}

/// Lines such as `psx.core=swanstation` for the consoles with a settled choice, by their key.
/// An empty choice takes it back.
pub(super) fn console_settings(
    target: &Target,
    consoles: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut lines = BTreeMap::new();
    for (folder, name) in consoles {
        for (field, value) in console_values(target, name) {
            let rule = target.field(field).expect("only fields that the target has");
            lines.insert(format!("{folder}.{}", rule.name), value.to_string());
        }
    }
    lines
}

/// The fields that a choice for a whole console sets.
fn console_values<'a>(target: &Target, name: &'a str) -> impl Iterator<Item = (Field, &'a str)> {
    let core_only = target.console_core_only;
    values(target, name).filter(move |(field, _)| !(core_only && *field == Field::Emulator))
}

/// The choice for the console of a game, when the target takes it.
fn console_choice<'a>(
    target: &Target,
    game: &ExportGame,
    consoles: &'a BTreeMap<String, String>,
    left_out: &mut Vec<String>,
) -> Option<&'a str> {
    let name = consoles.get(&game.system)?;
    match console_refuses(target, &game.system, name) {
        Some(why) => {
            left_out.push(why);
            None
        }
        None => Some(name.as_str()),
    }
}

/// Sets each choice against the last export and the destination. A choice that the app wrote
/// and that isn't chosen any more is taken back. One that someone changed there since stays as
/// it is there, until the person says yes. Returns the choices for whole consoles to write, by
/// folder, with an empty one to take it back.
pub(super) fn settle(
    out: &mut Output,
    games: &mut [ExportGame],
    choices: &Choices,
) -> BTreeMap<String, String> {
    let target = out.target;
    let mut there = There::default();
    if target.field(Field::Emulator).is_some() {
        for game in games.iter_mut() {
            let key = format!("{}/{}", game.folder, game.entry);
            let last = choices.written.get(&key);
            let has = |field| game.fields.contains_key(&field);
            if !has(Field::Emulator) && !has(Field::Core) {
                let Some(_) = last else { continue };
                set_choice(target, &mut game.fields, "");
            }
            let ours = joined(values_of(target, &game.fields));
            let path = there.place(out, game);
            let found = last.and(path.as_deref()).and_then(|path| there.game(out, path, game));
            if !settled(out, choices, (key, last), ours, (path, found)) {
                game.fields.remove(&Field::Emulator);
                game.fields.remove(&Field::Core);
            }
        }
    }
    let mut consoles = BTreeMap::new();
    let Some(place) = target.console_emulator.as_deref() else { return consoles };
    let mut seen = HashSet::new();
    for game in games.iter().filter(|game| seen.insert((&game.system, &game.folder))) {
        let key = game.folder.clone();
        let path = match place {
            "list" => out.active_list(game),
            path => Some(path.to_string()),
        };
        let mut left_out = Vec::new();
        let name = console_choice(target, game, &choices.consoles, &mut left_out);
        out.left_out(path.as_deref().unwrap_or(place), left_out);
        let last = choices.written.get(&key);
        let name = match (name, last) {
            (Some(name), _) => name,
            (None, Some(_)) => "",
            (None, None) => continue,
        };
        let ours = match place {
            "list" => name.to_string(),
            _ => joined(console_values(target, name)),
        };
        let found = last.and(path.as_deref()).and_then(|path| there.console(out, path, game));
        if settled(out, choices, (key, last), ours, (path, found)) {
            consoles.insert(game.folder.clone(), name.to_string());
        }
    }
    consoles
}

/// Whether our value can go to the destination. Remembers what the app has there afterwards
/// and the file it is in, and notes a value that someone changed there.
fn settled(
    out: &mut Output,
    choices: &Choices,
    (key, last): (String, Option<&String>),
    ours: String,
    (path, there): (Option<String>, Option<String>),
) -> bool {
    if let Some(path) = &path {
        out.emulator_files.insert(key.clone(), path.clone());
    }
    let changed = match (last, there, path) {
        (Some(last), Some(there), Some(path)) if there != *last && there != ours => {
            Some((last.clone(), there, path))
        }
        _ => None,
    };
    let Some((last, there, path)) = changed else {
        if !ours.is_empty() {
            out.emulators.insert(key, ours);
        }
        return true;
    };
    let yes = choices.replace.contains(&key);
    let shown = |value: &str| match value {
        "" => "the usual one".to_string(),
        value => value.to_string(),
    };
    let text = match yes {
        true => format!("{} replaces {} there, as you said.", shown(&ours), shown(&there)),
        false => format!(
            "Someone chose {} there in place of {}. It stays until you say yes to {}.",
            shown(&there),
            shown(&last),
            shown(&ours)
        ),
    };
    let note_path = Some(path.clone().into());
    out.notes.push(Note { code: "emulator-changed-there".into(), path: note_path, text });
    out.changed_there.push(ChangedThere { key: key.clone(), path, there, ours: ours.clone() });
    // The app still has its last value there, as far as the next export is concerned.
    let kept = if yes { ours } else { last };
    if !kept.is_empty() {
        out.emulators.insert(key, kept);
    }
    yes
}

/// The emulator and core of a choice as one value, such as `libretro/swanstation`. Empty when
/// nothing is chosen.
fn joined<'a>(values: impl Iterator<Item = (Field, &'a str)>) -> String {
    let values: Vec<&str> = values.map(|(_, value)| value).collect();
    match values.iter().all(|value| value.is_empty()) {
        true => String::new(),
        false => values.join("/"),
    }
}

/// A game's choice in the fields that the target has for it.
fn values_of<'a>(target: &Target, fields: &'a Fields) -> impl Iterator<Item = (Field, &'a str)> {
    let fields_of =
        [Field::Emulator, Field::Core].into_iter().filter(|f| target.field(*f).is_some());
    fields_of.map(|field| (field, fields.get(&field).map_or("", String::as_str)))
}

/// The files at the destination as they are, read once each. `None` when one isn't there or
/// can't be read.
#[derive(Default)]
struct There {
    /// The file that the games of a folder have their own choice in.
    places: HashMap<String, Option<String>>,
    lists: HashMap<String, Option<gamelist::List>>,
    settings: HashMap<String, Option<HashMap<String, String>>>,
}

impl There {
    fn list(&mut self, out: &Output, path: &str) -> Option<&gamelist::List> {
        let dialect = Dialect::of(&out.target.product);
        let read = || gamelist::read(&out.read(path)?, dialect).ok();
        self.lists.entry(path.into()).or_insert_with(read).as_ref()
    }

    /// The list with the values that the target keeps in a file beside it.
    fn user_data(
        &mut self,
        out: &Output,
        path: &str,
        game: &ExportGame,
    ) -> Option<&gamelist::List> {
        let read = || {
            let dialect = Dialect::of(&out.target.product);
            let mut list = gamelist::read(&out.read(&out.active_list(game)?)?, dialect).ok()?;
            let data = gamelist::read_user_data(&out.read(path).unwrap_or_default());
            gamelist::with_user_data(&mut list, &data, dialect);
            Some(list)
        };
        self.lists.entry(path.into()).or_insert_with(read).as_ref()
    }

    fn settings(&mut self, out: &Output, path: &str) -> Option<&HashMap<String, String>> {
        let read = || {
            let bytes = out.read(path)?;
            match path.ends_with(".conf") {
                true => Some(line_values(&bytes)),
                false => string_values(&bytes),
            }
        };
        self.settings.entry(path.into()).or_insert_with(read).as_ref()
    }

    /// The file that a game's own choice is in.
    fn place(&mut self, out: &Output, game: &ExportGame) -> Option<String> {
        let place = || out.game_place(game);
        self.places.entry(game.folder.clone()).or_insert_with(place).clone()
    }

    /// A game's choice there.
    fn game(&mut self, out: &Output, path: &str, game: &ExportGame) -> Option<String> {
        let target = out.target;
        let own = target.field(Field::Emulator)?.file.as_deref();
        if own.is_some_and(|file| !file.contains("{folder}")) {
            let values = self.settings(out, path)?;
            let fields = [Field::Emulator, Field::Core].into_iter();
            let fields = fields.filter_map(|field| Some((field, game_key(target, game, field)?)));
            let found: Fields = fields
                .filter_map(|(field, key)| Some((field, values.get(&key)?.clone())))
                .collect();
            return Some(joined(values_of(target, &found)));
        }
        let file = shown(target, &game.entry).path;
        let list = match own {
            Some(_) => self.user_data(out, path, game)?,
            None => self.list(out, path)?,
        };
        let entry = list.entries.iter().find(|entry| entry.file == file && !entry.superseded);
        Some(entry.map_or(String::new(), |entry| joined(values_of(target, &entry.fields))))
    }

    fn console(&mut self, out: &Output, path: &str, game: &ExportGame) -> Option<String> {
        let target = out.target;
        if target.console_emulator.as_deref() == Some("list") {
            return Some(self.list(out, path)?.alternative_emulator.clone().unwrap_or_default());
        }
        let values = self.settings(out, path)?;
        let fields = console_values(target, "").map(|(field, _)| field);
        let found: Vec<(Field, &str)> = fields
            .map(|field| {
                let rule = target.field(field).expect("only fields that the target has");
                let key = format!("{}.{}", game.folder, rule.name);
                (field, values.get(&key).map_or("", String::as_str))
            })
            .collect();
        Some(joined(found.into_iter()))
    }
}

/// The values of `key=value` lines. `auto` is how the device writes that nothing is chosen.
fn line_values(existing: &[u8]) -> HashMap<String, String> {
    let text = String::from_utf8_lossy(existing);
    let pairs = text.lines().filter_map(|line| line.trim().split_once('='));
    let pairs = pairs.map(|(key, value)| (key.trim_end(), value.trim()));
    pairs
        .map(|(key, value)| (key.into(), if value == "auto" { "" } else { value }.into()))
        .collect()
}

/// The values of `<string name="" value="" />` entries in the `<config>` of an XML settings
/// file. `None` when the file can't be read as such.
fn string_values(existing: &[u8]) -> Option<HashMap<String, String>> {
    let whole = std::str::from_utf8(existing).ok()?;
    let top = xml::elements(whole.strip_prefix('\u{feff}').unwrap_or(whole)).ok()?;
    let config = top.iter().find(|element| element.name == "config")?;
    let strings = config.children.iter().filter(|child| child.name == "string");
    let value = |child: &xml::Element, name: &str| {
        child.attributes.iter().find(|(n, _)| n == name).map(|(_, value)| value.clone())
    };
    Some(
        strings.filter_map(|child| Some((value(child, "name")?, value(child, "value")?))).collect(),
    )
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
