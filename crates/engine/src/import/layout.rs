//! What a game looks like in the vault: where its files go, and the details it starts with.

use super::source::FoundGame;
use super::stage::Wanted;
use crate::catalog::edits::Imported;
use formats::arcade::has_sets;
use formats::model::{Field, Fields, SourceEntry};
use formats::paths::stem;

/// What the source says about a game, and what the app works out for the gaps.
pub(super) fn details(game: &FoundGame, source: i64) -> (Imported, Imported) {
    let entry = &game.entries[0];
    let mut fields = entry.fields.clone();
    add_play_of_discs(&mut fields, &game.entries[1..]);
    let mut guesses = game.guesses.clone();
    // Launchers without a title show `orbitk`. The name in the arcade list says more.
    let title = fields.get(&Field::Title);
    if title.is_some_and(|title| title.eq_ignore_ascii_case(stem(&game.name)))
        && guesses.contains_key(&Field::Title)
    {
        fields.remove(&Field::Title);
    }
    if fields.contains_key(&Field::Title) {
        // These two come from the file name's title and would contradict the source's.
        guesses.remove(&Field::SortTitle);
        guesses.remove(&Field::AltTitles);
    }
    guesses.retain(|field, _| !fields.contains_key(field));
    (
        Imported { source: Some(source), values: fields, raw: entry.raw.clone() },
        Imported { source: None, values: guesses, raw: Fields::new() },
    )
}

/// A person can mark or start a single disc of a game. That counts for the game. Its own play
/// time counts alone, because after an export it holds that of the discs already.
fn add_play_of_discs(fields: &mut Fields, discs: &[SourceEntry]) {
    let is_played = |field| fields.get(&field).is_some_and(|value| value.trim() != "0");
    let has_own = is_played(Field::PlayTime) || is_played(Field::PlayCount);
    for disc in discs {
        for (&field, value) in &disc.fields {
            let known = fields.get(&field);
            let number = |text: &str| text.parse::<u64>().ok();
            let both = match field {
                Field::Favorite if value.eq_ignore_ascii_case("true") => value.clone(),
                Field::PlayTime | Field::PlayCount if !has_own => match known {
                    None => value.clone(),
                    Some(known) => match (number(known), number(value)) {
                        (Some(a), Some(b)) => (a + b).to_string(),
                        _ => continue,
                    },
                },
                Field::LastPlayed if known.is_none_or(|known| known < value) => value.clone(),
                _ => continue,
            };
            fields.insert(field, both);
        }
    }
}

/// Paths for new files of a game. A single file lies in the console's folder. Several share a
/// folder of their own, and additions to a game in the vault go into a folder of that name.
pub(super) fn part_paths(
    game: &FoundGame,
    system: &str,
    names: &[&str],
    is_addition: bool,
    number: u32,
) -> Wanted {
    let console = format!("roms/{system}");
    let own = format!("{console}/{}{}", stem(&game.name), numbered(number));
    let in_folder = |folder: &str| names.iter().map(|name| format!("{folder}/{name}")).collect();
    // The names of arcade sets and of folders that are games must stay.
    if has_sets(system) || game.is_folder {
        let folder = if number == 1 { &console } else { &own };
        let own_folder = (game.is_folder && !is_addition).then_some(3);
        return Wanted { files: in_folder(folder), own_folder };
    }
    match names {
        [name] if game.parts.len() == 1 => {
            let (stem, kind) = name.split_at(stem(name).len());
            let file = format!("{console}/{stem}{}{kind}", numbered(number));
            Wanted { files: vec![file], own_folder: None }
        }
        _ => Wanted { files: in_folder(&own), own_folder: (!is_addition).then_some(3) },
    }
}

pub(super) fn numbered(number: u32) -> String {
    if number == 1 { String::new() } else { format!(" ({number})") }
}
