//! Per-game launch choices kept outside the game lists. These files also hold account names,
//! passwords and Wi-Fi keys, so only the keys named here are ever kept.

use super::super::read_file;
use quick_xml::Reader;
use quick_xml::events::Event;
use std::collections::HashMap;
use std::path::Path;

const KEPT: [&str; 10] = [
    "emulator",
    "core",
    "ratio",
    "bezel",
    "shaderset",
    "smooth",
    "rewind",
    "autosave",
    "integerscale",
    "videomode",
];

/// Choices of one library, from `batocera.conf`, `knulli.conf` or RetroBat's settings.
#[derive(Default)]
pub(super) struct Settings {
    /// System name and game name to the options chosen for it.
    games: HashMap<(String, String), Vec<(&'static str, String)>>,
    /// Emulator or core set for a whole system.
    pub systems: Vec<(String, &'static str, String)>,
}

impl Settings {
    /// `key=value` lines of `batocera.conf` and `knulli.conf`.
    pub fn conf(path: &Path) -> Option<Settings> {
        let bytes = read_file(path).ok()?;
        let mut settings = Settings::default();
        for line in String::from_utf8_lossy(&bytes).lines() {
            let line = line.trim();
            if let Some((key, value)) = line.split_once('=')
                && !line.starts_with(['#', ';'])
            {
                settings.add(key.trim(), value.trim());
            }
        }
        Some(settings)
    }

    /// `<string name="..." value="..."/>` elements of RetroBat's `es_settings.cfg`.
    pub fn es_settings(path: &Path) -> Option<Settings> {
        let bytes = read_file(path).ok()?;
        let text = String::from_utf8_lossy(&bytes);
        let mut reader = Reader::from_str(&text);
        let mut settings = Settings::default();
        // A broken file keeps what came before the break.
        while let Ok(event) = reader.read_event() {
            let tag = match event {
                Event::Eof => break,
                Event::Start(tag) | Event::Empty(tag) if tag.name().as_ref() == b"string" => tag,
                _ => continue,
            };
            let attribute = |name: &str| {
                let attribute = tag.try_get_attribute(name).ok().flatten()?;
                let raw = String::from_utf8_lossy(&attribute.value).into_owned();
                Some(quick_xml::escape::unescape(&raw).map(|v| v.into_owned()).unwrap_or(raw))
            };
            if let (Some(key), Some(value)) = (attribute("name"), attribute("value")) {
                settings.add(&key, &value);
            }
        }
        Some(settings)
    }

    /// `psx["Game.cue"].core` for a game, `psx.core` for a system.
    fn add(&mut self, key: &str, value: &str) {
        let Some((scope, option)) = key.rsplit_once('.') else { return };
        let Some(&option) = KEPT.iter().find(|kept| **kept == option) else { return };
        if value.is_empty() || value == "auto" {
            return;
        }
        match scope.split_once("[\"") {
            Some((system, game)) => {
                // `psx.folder["..."]` is a whole folder, not one game.
                let Some(game) = game.strip_suffix("\"]") else { return };
                if !system.contains('.') {
                    let options = self.games.entry((system.into(), game.into())).or_default();
                    options.retain(|(name, _)| *name != option);
                    options.push((option, value.into()));
                }
            }
            None if !scope.contains('.') && matches!(option, "emulator" | "core") => {
                self.systems.push((scope.into(), option, value.into()));
            }
            None => {}
        }
    }

    /// The game is named by its file, without folder, `=` and `#`.
    pub fn game(&self, system: &str, file: &str) -> &[(&'static str, String)] {
        let name = file.rsplit('/').next().unwrap_or(file).replace(['=', '#'], "");
        self.games.get(&(system.into(), name)).map_or(&[], Vec::as_slice)
    }
}

/// `name = "value"` lines of RetroPie's `emulators.cfg`.
pub(super) fn emulators_cfg(path: &Path) -> HashMap<String, String> {
    let bytes = read_file(path).unwrap_or_default();
    String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim().into(), value.trim().trim_matches('"').into()))
        .collect()
}

/// RetroPie's key for one game: everything outside `[A-Za-z0-9_-]` is removed.
pub(super) fn retropie_key(system: &str, file: &str) -> String {
    let name = file.rsplit('/').next().unwrap_or(file);
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let kept = |c: &char| c.is_ascii_alphanumeric() || *c == '_' || *c == '-';
    format!("{system}_{stem}").replace('/', "_").chars().filter(kept).collect()
}
