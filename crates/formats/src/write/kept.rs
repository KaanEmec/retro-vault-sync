//! What a launcher shows for the values that an export gives it.

use super::handheld::has_arcade_names;
use super::{emulator, shown};
use crate::attract;
use crate::gamelist::{self, Dialect};
use crate::hyperspin;
use crate::launchbox::values;
use crate::minui::{self, Launcher, MapEntry};
use crate::model::{ExportGame, Field};
use crate::pegasus;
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
    if gamelist::has_no_form(target, game, field) {
        return Kept::Nothing;
    }
    let by_list = || {
        let value = target.field(field)?.known(value)?;
        Dialect::of(&target.product).shown(field, &value)
    };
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
        Writer::Minui if field == Field::Title => map_title(target, game, value),
        Writer::SteamRomManager if field == Field::Title => Some(steam_srm::title(value)),
        Writer::Hyperspin | Writer::Retrofe => hyperspin::shown(field, value),
        Writer::Launchbox => values::shown(field, value),
        Writer::AttractMode if field != Field::Description => {
            attract::read_value(field, &attract::shown_value(field, value))
        }
        Writer::Pegasus => pegasus::shown(field, value),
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

fn map_title(target: &Target, game: &ExportGame, title: &str) -> Option<String> {
    let launcher = Launcher::of(&target.product);
    let shown = shown(target, &game.entry);
    let file = shown.name.to_string();
    if launcher == Launcher::Cannoli && shown.is_folder {
        return Some(minui::without_brackets(&file));
    }
    let label = launcher.display_name(&file);
    if !launcher.takes_titles_for(&file) {
        return (label == title).then_some(label);
    }
    let entry = MapEntry { file, title: Some(title.into()), ..MapEntry::default() };
    let map = minui::render_map(launcher, &[], &[entry]);
    Some(minui::parse_map(launcher, &map.bytes).pop().map_or(label, |line| line.title))
}
