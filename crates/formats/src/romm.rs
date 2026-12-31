//! What RomM's `config.yml` says about the folders in its library.
//!
//! `filesystem.structure` holds templates such as `roms/{platform}/{game}`, which RomM calls
//! structure A. In structure B, `{platform}/roms/{game}`, no folder holds the console folders
//! alone, so an export has no place for them. `system.platforms` gives folders another name.

use crate::read::read_file;
use crate::systems::{self, Folder};
use crate::yaml;
use std::collections::BTreeMap;
use std::path::Path;
use yaml_rust2::Yaml;

/// Below the library, or beside it as in RomM's own example for Docker.
const CONFIG: [&str; 3] = ["config/config.yml", "config.yml", "../config/config.yml"];
const USUAL: &str = "roms/{platform}/{game}";

/// Where RomM looks for games. Names of folders are compared as RomM does, without case.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    /// The folder with the console folders, relative to the library. Empty for the library itself.
    pub games: String,
    /// Console folders with templates of their own, and whether RomM finds games directly in them.
    own: BTreeMap<String, bool>,
    /// The other console folders.
    others: bool,
    excluded: Vec<String>,
    /// Console folders by name, with RomM's name for the console.
    named: BTreeMap<String, String>,
}

/// A template, as far as an export needs it.
struct Template {
    /// The folder with the console folders.
    games: String,
    /// What lies between the console folder and the games.
    between: Vec<String>,
}

impl Layout {
    /// Reads the settings of the library in `root`. The error says why games can't go there.
    pub fn read(root: &Path) -> Result<Layout, String> {
        let config = CONFIG.iter().map(|name| root.join(name)).find(|file| file.is_file());
        let yaml = match &config {
            None => Yaml::BadValue,
            Some(file) => {
                let unreadable = |problem| format!("{} can't be read: {problem}.", file.display());
                let bytes = read_file(file).map_err(unreadable)?;
                yaml::load(&String::from_utf8_lossy(&bytes)).map_err(unreadable)?
            }
        };
        let system = &yaml["system"];
        let mut named = lower_case(&system["versions"]);
        named.extend(lower_case(&system["platforms"]));
        let named = named.into_iter().filter_map(|(name, to)| Some((name, to.as_str()?.into())));
        let named: BTreeMap<String, String> = named.collect();

        let mut structure = lower_case(&yaml["filesystem"]["structure"]);
        let default = match structure.remove("default") {
            Some(declared) => templates(declared, None),
            None => vec![on_disk(root, &yaml["filesystem"], &named)?],
        };
        let Some(template) =
            default.iter().find(|template| template.between.is_empty()).or(default.first())
        else {
            return Err("RomM's config.yml has a folder structure that RomM doesn't accept.".into());
        };
        let games = template.games.clone();
        if !games.is_empty() && !games.split('/').all(is_name) {
            return Err(format!(
                "RomM's config.yml names a folder outside its library for the games: {games}."
            ));
        }
        let others = template.between.is_empty();
        structure.remove("firmware");
        let own = structure.into_iter().map(|(folder, declared)| {
            let direct = templates(declared, Some(&folder)).iter().any(|t| t.between.is_empty());
            (folder, direct)
        });
        let own: BTreeMap<String, bool> = own.collect();
        if !others && !own.values().any(|direct| *direct) {
            let between = template.between.join("/");
            return Err(match games.is_empty() {
                true => structure_b(&between),
                false => format!(
                    "RomM's config.yml expects more folders between a console and its games: \
                     {between}. The export puts games directly into the folder of their console, \
                     where this server doesn't look."
                ),
            });
        }
        let excluded = yaml["exclude"]["platforms"].as_vec().into_iter().flatten();
        let excluded = excluded.filter_map(|name| Some(name.as_str()?.into())).collect();
        Ok(Layout { games, own, others, excluded, named })
    }

    /// The folder that this server has for a console. `there` are the folders it has now. `None`
    /// when it has none, and the console gets RomM's usual name.
    pub fn console_folder(&self, usual: &Folder, there: &[String]) -> Option<String> {
        let is_for = |name: &str| match self.named.get(&name.to_lowercase()) {
            Some(console) => usual.names().any(|known| known.eq_ignore_ascii_case(console)),
            None => usual.names().any(|known| known.eq_ignore_ascii_case(name)),
        };
        let mut fitting: Vec<&String> = there.iter().filter(|name| is_for(name)).collect();
        // RomM's usual name first, then the names that the person gave, then the others it takes.
        fitting.sort_by_key(|name| {
            (!name.eq_ignore_ascii_case(usual.name), !self.named.contains_key(&name.to_lowercase()))
        });
        let not_made_yet = || self.named.keys().find(|name| is_name(name) && is_for(name));
        fitting.first().copied().or_else(not_made_yet).cloned()
    }

    /// Why RomM doesn't list the games that lie directly in this console folder. `None` when it does.
    pub fn hides(&self, folder: &str) -> Option<String> {
        if self.excluded.iter().any(|pattern| fits(pattern, folder)) {
            return Some(format!("RomM's config.yml excludes the folder {folder}."));
        }
        let direct = *self.own.get(&folder.to_lowercase()).unwrap_or(&self.others);
        (!direct).then(|| {
            format!("RomM's config.yml expects the games of {folder} in folders below that one.")
        })
    }
}

/// The layout when `config.yml` declares none. RomM up to 5.2 had two settings for the names of
/// the folders and looked at the library for the rest, and newer versions still follow them.
fn on_disk(
    root: &Path,
    filesystem: &Yaml,
    named: &BTreeMap<String, String>,
) -> Result<Template, String> {
    let folder = filesystem["roms_folder"].as_str().unwrap_or("roms");
    let folder = folder.trim_matches('/');
    let inside: Vec<String> = match root.join(folder).is_dir() {
        true => Vec::new(),
        false => {
            let folders = std::fs::read_dir(root).into_iter().flatten().flatten();
            let folders = folders.filter(|entry| entry.path().join(folder).is_dir());
            folders.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect()
        }
    };
    let is_console =
        |name: &str| named.contains_key(&name.to_lowercase()) || systems::is_known(name);
    match inside.first() {
        Some(_) if inside.iter().any(|name| is_console(name)) => Err(structure_b(folder)),
        // The folders in it are consoles, or games of a console with a name nobody knows.
        Some(library) => {
            let mut below =
                std::fs::read_dir(root.join(library).join(folder)).into_iter().flatten();
            let is_library = below
                .any(|entry| entry.is_ok_and(|e| is_console(&e.file_name().to_string_lossy())));
            Err(match is_library {
                true => format!(
                    "The games of this server lie in {library}/{folder}. Choose the folder \
                     {library} instead."
                ),
                false => structure_b(folder),
            })
        }
        None => {
            let games = if folder == "." { String::new() } else { folder.to_string() };
            Ok(Template { games, between: Vec::new() })
        }
    }
}

/// Whether this is the name of one folder, which never leads out of the one it is in.
fn is_name(name: &str) -> bool {
    !["", ".", ".."].contains(&name) && !name.contains(['/', '\\', ':'])
}

/// Whether a name fits a pattern of `exclude.platforms`, which RomM reads with Python's `fnmatch`:
/// `*`, `?`, `[a-c]` and `[!a-c]`.
fn fits(pattern: &str, name: &str) -> bool {
    let name: Vec<char> = name.chars().collect();
    let pattern: Vec<char> = pattern.chars().collect();
    // Whether the pattern so far fits the first characters of the name, for each number of them.
    let mut fits = vec![false; name.len() + 1];
    fits[0] = true;
    let mut rest = &pattern[..];
    while let [first, after @ ..] = rest {
        rest = after;
        if *first == '*' {
            (0..name.len()).for_each(|at| fits[at + 1] |= fits[at]);
            continue;
        }
        let negated = after.first() == Some(&'!');
        let set = &after[usize::from(negated)..];
        // A `]` right at the start is one of the characters.
        let end = set.iter().skip(1).position(|c| *c == ']').filter(|_| *first == '[');
        if let Some(end) = end {
            rest = &set[end + 2..];
        }
        for at in (0..name.len()).rev() {
            let one = match end {
                Some(end) => in_set(&set[..=end], name[at]) != negated,
                None => *first == '?' || *first == name[at],
            };
            fits[at + 1] = fits[at] && one;
        }
        fits[0] = false;
    }
    fits[name.len()]
}

fn in_set(set: &[char], wanted: char) -> bool {
    match set {
        [low, '-', high, rest @ ..] => (low..=high).contains(&&wanted) || in_set(rest, wanted),
        [one, rest @ ..] => *one == wanted || in_set(rest, wanted),
        [] => false,
    }
}

fn structure_b(between: &str) -> String {
    format!(
        "This server keeps its games in a folder {between} inside the folder of each console \
         (RomM's structure B). The app can only export to the usual structure, {USUAL}. Change \
         the server to it, or choose another library."
    )
}

/// The templates that RomM accepts. One of a console can have the folder's own name in it.
fn templates(declared: &Yaml, console: Option<&str>) -> Vec<Template> {
    let several = declared.as_vec().map_or(std::slice::from_ref(declared), Vec::as_slice);
    let parse = |template: &Yaml| {
        let parts: Vec<&str> = template.as_str()?.split('/').filter(|p| !p.is_empty()).collect();
        let is_macro = |part: &str, name: &str| {
            let inner = part.strip_prefix('{').and_then(|part| part.strip_suffix('}'));
            inner.is_some_and(|inner| inner.trim() == name)
        };
        let (game, parts) = parts.split_last()?;
        let at = parts.iter().position(|part| {
            is_macro(part, "platform") || console.is_some_and(|c| c.eq_ignore_ascii_case(part))
        })?;
        let (above, between) = (&parts[..at], &parts[at + 1..]);
        let is_valid = is_macro(game, "game")
            && !above.iter().any(|part| part.contains(['{', '}']))
            && !parts.iter().any(|part| [".", ".."].contains(part));
        is_valid.then(|| Template {
            games: above.join("/"),
            between: between.iter().map(|part| part.to_string()).collect(),
        })
    };
    several.iter().filter_map(parse).collect()
}

/// The entries of a block. RomM compares these keys without case.
fn lower_case(block: &Yaml) -> BTreeMap<String, &Yaml> {
    let entries = block.as_hash().into_iter().flatten();
    let key = |key: &Yaml| match key {
        // `3do` is a text and `64` a number.
        Yaml::Integer(number) => Some(number.to_string()),
        other => Some(other.as_str()?.to_lowercase()),
    };
    entries.filter_map(|(name, value)| Some((key(name)?, value))).collect()
}

#[cfg(test)]
mod tests;
