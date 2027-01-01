//! The version behind a title, such as `Orbit Kite (bootleg)`, which tells games with one title
//! apart in a launcher's list (D-140). The title in the vault stays as it is.

use crate::model::{ExportGame, Field};
use crate::rules::Target;
use crate::write::{Kept, kept};
use std::collections::{BTreeSet, HashMap};

/// The title with the version behind it, unless it ends with that already.
pub fn with_version(title: &str, version: &str) -> String {
    let version = version.trim();
    match version.is_empty() || plain(title, version).is_some() {
        true => title.to_string(),
        false => format!("{title} ({version})"),
    }
}

/// The title before this version behind it. `None` when it doesn't end with that.
pub fn plain<'a>(title: &'a str, version: &str) -> Option<&'a str> {
    let rest = title.strip_suffix(')')?.strip_suffix(version.trim())?.strip_suffix(" (")?;
    (!version.trim().is_empty() && !rest.trim().is_empty()).then_some(rest)
}

/// Puts the version behind each title that several games in one console's list share, where their
/// versions differ and the target shows it. Only what the lists say changes, no file name.
pub fn tell_apart(target: &Target, games: &mut [&mut ExportGame]) {
    if target.field(Field::Title).is_none() {
        return;
    }
    let text = |game: &ExportGame, field| {
        game.fields.get(&field).map_or("", |value: &String| value.trim()).to_string()
    };
    let mut sharing: HashMap<(String, String), Vec<usize>> = HashMap::new();
    for (at, game) in games.iter().enumerate() {
        let title = text(game, Field::Title).to_lowercase();
        if !title.is_empty() {
            sharing.entry((game.folder.clone(), title)).or_default().push(at);
        }
    }
    for sharing in sharing.into_values().filter(|sharing| sharing.len() > 1) {
        let version = |at: &usize| text(games[*at], Field::Revision);
        let versions: Vec<String> = sharing.iter().map(version).collect();
        // The same version behind each of them would tell nothing apart.
        if versions.iter().collect::<BTreeSet<_>>().len() < 2 {
            continue;
        }
        for (at, version) in sharing.into_iter().zip(versions) {
            let game = &mut *games[at];
            let title = game.fields[&Field::Title].clone();
            let longer = with_version(&title, &version);
            let before = shown(target, game);
            game.fields.insert(Field::Title, longer.clone());
            // A launcher can cut a title or leave out its brackets.
            if longer == title || shown(target, game) == before {
                game.fields.insert(Field::Title, title);
            } else {
                game.plain_title = Some(title);
            }
        }
    }
}

/// The title that the launcher shows. `None` when it shows none of the vault's.
fn shown(target: &Target, game: &ExportGame) -> Option<String> {
    match kept(target, game, Field::Title) {
        Kept::Same | Kept::Perhaps => game.fields.get(&Field::Title).cloned(),
        Kept::As(title) => Some(title),
        Kept::Nothing => None,
    }
}

#[cfg(test)]
mod tests;
