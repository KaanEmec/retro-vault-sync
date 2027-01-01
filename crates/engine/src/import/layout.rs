//! What a game looks like in the vault: where its files go, and the details it starts with.

use super::source::FoundGame;
use super::stage::Wanted;
use crate::catalog::edits::Imported;
use formats::arcade::has_sets;
use formats::model::{Field, Fields, SourceEntry};
use formats::names::disc_name;
use formats::paths::{extension, stem};

/// What the source says about a game, and what the app works out for the gaps.
pub(super) fn details(game: &FoundGame, source: i64) -> (Imported, Imported) {
    let entry = &game.entries[0];
    let mut fields = entry.fields.clone();
    add_play_of_discs(&mut fields, game);
    let mut guesses = game.guesses.clone();
    // Launchers without a title show `orbitk`. The name in the arcade list says more, but a title
    // that only has other capitals than the file, such as `Drift`, is a real one.
    let file = stem(&game.name);
    if let (Some(title), Some(guess)) = (fields.get(&Field::Title), guesses.get(&Field::Title))
        && title.eq_ignore_ascii_case(file)
        && (title == file || !guess.eq_ignore_ascii_case(title))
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

/// The fields that [`details`] finds in the source. A plan counts them for every new game, so
/// no value is copied here.
pub(super) fn given(game: &FoundGame) -> impl Iterator<Item = Field> {
    let (entry, others) = (&game.entries[0], &game.entries[1..]);
    let is_favorite = |entry: &SourceEntry| {
        entry.fields.get(&Field::Favorite).is_some_and(|value| value.eq_ignore_ascii_case("true"))
    };
    let of_a_disc = !entry.fields.contains_key(&Field::Favorite) && others.iter().any(is_favorite);
    entry.fields.keys().copied().chain(of_a_disc.then_some(Field::Favorite))
}

/// A person can mark or start a single disc of a game. That counts for the game. The discs add
/// up, and after an export the game's own entry holds that sum already, so the larger one counts.
fn add_play_of_discs(fields: &mut Fields, game: &FoundGame) {
    let [_, others @ ..] = &game.entries[..] else { return };
    for (&field, value) in others.iter().flat_map(|entry| &entry.fields) {
        let is_new = match field {
            Field::Favorite => value.eq_ignore_ascii_case("true"),
            Field::LastPlayed => fields.get(&field).is_none_or(|known| known < value),
            _ => false,
        };
        if is_new {
            fields.insert(field, value.clone());
        }
    }
    // Without a playlist, the first disc stands for the game, and its entry is that of a disc.
    let is_disc = extension(&game.name) != "m3u" && disc_name(&game.name).is_some();
    let is_own = |entry: &SourceEntry| {
        !is_disc && entry.path.file_name().is_some_and(|name| name.eq_ignore_ascii_case(&game.name))
    };
    for field in [Field::PlayTime, Field::PlayCount] {
        let of = |entry: &SourceEntry| entry.fields.get(&field)?.trim().parse::<u64>().ok();
        let (own, discs): (Vec<_>, Vec<_>) = game.entries.iter().partition(|entry| is_own(entry));
        let own = own.into_iter().filter_map(of).max().unwrap_or(0);
        let played = own.max(discs.into_iter().filter_map(of).sum());
        if played > 0 {
            fields.insert(field, played.to_string());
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
