//! Each launcher family, with the real rule files and folder tables.

mod attract;
mod desktop;
mod emulationstation;
mod handhelds;
mod hyperspin;
mod pegasus;
mod recalbox_write;
mod retrofe;

use super::*;
use crate::model::{Choices, MediaType, Moved};
use crate::{muos, rules, systems};

/// A destination in memory.
#[derive(Default)]
struct Card(BTreeMap<String, Vec<u8>>);

impl Card {
    fn with(files: &[(&str, &str)]) -> Card {
        Card(files.iter().map(|(path, text)| (path.to_string(), text.as_bytes().into())).collect())
    }

    /// With emulators chosen, and what the last export wrote.
    fn render(
        &self,
        target: &Target,
        root: Option<&str>,
        games: &[ExportGame],
        choices: &Choices,
    ) -> Rendered {
        let read = |path: &str| self.0.get(path).cloned();
        let files = |folder: &str| {
            let below =
                |path: &String| path.strip_prefix(folder)?.strip_prefix('/').map(str::to_string);
            self.0.keys().filter_map(below).filter(|name| !name.contains('/')).collect()
        };
        let destination = Destination {
            root: Path::new(""),
            read: &read,
            files: &files,
            same: &|_, _| false,
            is_ours: &|_| false,
        };
        render(target, root, None, games, choices, &destination).unwrap()
    }

    /// Writes the lists, and checks that writing them again changes nothing.
    fn update(&mut self, id: &str, root: Option<&str>, games: &[ExportGame]) -> Rendered {
        self.update_with(id, root, games, &Choices::default())
    }

    fn update_with(
        &mut self,
        id: &str,
        root: Option<&str>,
        games: &[ExportGame],
        choices: &Choices,
    ) -> Rendered {
        let target = target(id);
        let rendered = self.render(target, root, games, choices);
        self.0.extend(rendered.files.iter().cloned());
        let made = |path: &str| rendered.files.iter().any(|(made, _)| made == path);
        let written = (&rendered.emulators, &rendered.emulator_files);
        let written = written_after(written, &choices.written, made);
        let again = Choices { written, ..choices.clone() };
        let again = self.render(target, root, games, &again).files;
        assert_eq!(again, rendered.files, "{id}: second time");
        rendered
    }

    fn text(&self, path: &str) -> &str {
        let bytes = self.0.get(path).unwrap_or_else(|| panic!("no {path}"));
        std::str::from_utf8(bytes).unwrap()
    }
}

fn target(id: &str) -> &'static Target {
    rules::get(id).unwrap_or_else(|| panic!("no rule file for {id}"))
}

/// A game in the folder that the target has for its console.
fn game(id: &str, system: &str, entry: &str, fields: &[(Field, &str)]) -> ExportGame {
    let row = systems::folders(&target(id).folders).unwrap().for_system(system);
    ExportGame {
        system: system.into(),
        folder: row.unwrap_or_else(|| panic!("{id} has no {system}")).name.into(),
        entry: entry.into(),
        fields: fields.iter().map(|(field, value)| (*field, value.to_string())).collect(),
        ..ExportGame::default()
    }
}

fn titled(id: &str, system: &str, entry: &str, title: &str) -> ExportGame {
    game(id, system, entry, &[(Field::Title, title)])
}

/// Adds a picture in the place that the rule file gives it.
fn with_media(id: &str, mut game: ExportGame, kind: MediaType, ext: &str) -> ExportGame {
    let slot = target(id).media.iter().find(|slot| slot.from.contains(&kind)).unwrap();
    game.media.push((kind, media_place(target(id), slot, &game, ext, false)));
    game
}

fn paths(rendered: &Rendered) -> Vec<&str> {
    rendered.files.iter().map(|(path, _)| path.as_str()).collect()
}

fn codes(rendered: &Rendered) -> Vec<&str> {
    rendered.notes.iter().map(|note| note.code.as_str()).collect()
}
