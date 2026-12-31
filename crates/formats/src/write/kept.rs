//! What a launcher shows for the values that an export gives it.

use super::handheld::has_arcade_names;
use super::{emulator, shown};
use crate::attract;
use crate::gamelist::Dialect;
use crate::minui::{self, MapEntry, display_name};
use crate::model::{ExportGame, Field};
use crate::rules::{Target, Writer};
use crate::steam_srm;

#[derive(Debug, Clone, PartialEq)]
pub enum Kept {
    Same,
    /// It shows this instead.
    As(String),
    Nothing,
    /// A file at the destination decides.
    Perhaps,
}

/// For a field that has a place in the target's rule file. A launcher that shows the same
/// without the value, such as no stars for a rating of 0, keeps it.
pub fn kept(target: &Target, game: &ExportGame, field: Field) -> Kept {
    let Some(value) = game.fields.get(&field).filter(|value| !value.is_empty()) else {
        return Kept::Same;
    };
    let by_list = || Dialect::of(&target.product).shown(field, value);
    let there = match target.writer {
        _ if matches!(field, Field::Emulator | Field::Core) => {
            let mut game = game.clone();
            emulator::check(target, &mut game);
            game.fields.remove(&field)
        }
        Writer::Gamelist => by_list(),
        Writer::ImgsFolder if !target.lists.is_empty() => by_list(),
        Writer::ImgsFolder if target.options.contains_key("title-file") => {
            has_arcade_names(game).then(|| value.clone())
        }
        Writer::ImgsFolder => return Kept::Perhaps,
        Writer::Minui if field == Field::Title => Some(map_title(target, game, value)),
        Writer::SteamRomManager if field == Field::Title => Some(steam_srm::title(value)),
        Writer::AttractMode if field != Field::Description => {
            attract::read_value(field, &attract::shown_value(field, value))
        }
        Writer::Minui
        | Writer::Muos
        | Writer::Playlist
        | Writer::Folders
        | Writer::SteamRomManager
        | Writer::AttractMode => Some(value.clone()),
    };
    match there {
        Some(there) if there == *value => Kept::Same,
        Some(there) => Kept::As(there),
        None => Kept::Nothing,
    }
}

fn map_title(target: &Target, game: &ExportGame, title: &str) -> String {
    let file = shown(target, &game.entry).name.to_string();
    let label = display_name(&file);
    let entry = MapEntry { file, title: Some(title.into()), hidden: false };
    let map = minui::render_map(&[], &[entry]);
    minui::parse_map(&map.bytes).pop().map_or(label, |line| line.title)
}
