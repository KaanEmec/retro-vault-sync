//! Emulator settings in a source, sorted into kinds, without anything that can hold a login.

use super::sources::Found;
use crate::Result;
use crate::hash;
use crate::progress::Progress;
use crate::scan::{extension, file_name, note, scan, stem};
use formats::model::SettingsFile;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Real settings files have a few kilobytes.
const MAX_SIZE: u64 = 1 << 20;

#[derive(Debug, Clone, PartialEq)]
pub struct FoundSettings {
    pub path: PathBuf,
    pub sha256: String,
    /// `retroarch`, or `retroarch/Snes9x` for what only one core uses.
    pub emulator: String,
    /// `settings`, `core-options`, `override`, `remap` or `shader`. RetroArch stacks overrides
    /// and uses only one file of the others, so they are never mixed.
    pub kind: String,
    /// Path below the emulator's own folder, with `/`.
    pub place: String,
    pub system: Option<String>,
    pub entry_key: Option<String>,
    /// The game or games folder that the file's name stands for.
    pub content: Option<String>,
}

/// Adds the settings behind one hint of a reader. A RetroArch folder stands for everything
/// worth keeping in it.
pub(super) fn collect(
    hint: &SettingsFile,
    found: &mut Found,
    progress: &dyn Progress,
) -> Result<()> {
    if !hint.path.is_dir() {
        let place = hint.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let settings = FoundSettings {
            path: hint.path.clone(),
            sha256: String::new(),
            emulator: hint.emulator.clone(),
            kind: hint.kind.clone(),
            place,
            system: hint.system.clone(),
            entry_key: hint.entry_key.clone(),
            content: None,
        };
        match hint.emulator == "retroarch" && is_main_file(&settings.place) {
            true => leave_out(&settings.path, found),
            false => keep_if_safe(settings, found),
        }
        return Ok(());
    }
    if hint.emulator != "retroarch" {
        return Ok(());
    }
    let scan = scan(&hint.path, progress)?;
    progress.check()?;
    for file in &scan.files {
        let path = scan.full_path(&file.path);
        if is_main_file(&file.path) {
            leave_out(&path, found);
        } else if let Some(settings) = of_retroarch(path, &file.path) {
            keep_if_safe(settings, found);
        }
    }
    Ok(())
}

/// `retroarch.cfg` and `retroarch-keychain.cfg` hold the logins for achievements, streaming
/// and cloud saves.
fn is_main_file(path: &str) -> bool {
    let name = file_name(path).to_lowercase();
    name.starts_with("retroarch") && name.ends_with(".cfg") && name != "retroarch-core-options.cfg"
}

/// `config/<Core>/<name>`, `config/remaps/<Core>/<name>` and two files for all cores.
fn of_retroarch(path: PathBuf, place: &str) -> Option<FoundSettings> {
    let parts: Vec<&str> = place.split('/').collect();
    let kind = match extension(place).as_str() {
        "rmp" => "remap",
        "opt" => "core-options",
        "cfg" if place == "retroarch-core-options.cfg" => "core-options",
        "cfg" => "override",
        "slangp" | "glslp" | "cgp" => "shader",
        _ => return None,
    };
    let core = match (parts.as_slice(), kind) {
        ([_], "core-options") | (["config", _], "shader") => None,
        (["config", "remaps", core, _], "remap") => Some(*core),
        (["config", core, _], _) if kind != "remap" => Some(*core),
        _ => return None,
    };
    let name = stem(file_name(place));
    Some(FoundSettings {
        path,
        sha256: String::new(),
        emulator: core.map_or("retroarch".into(), |core| format!("retroarch/{core}")),
        kind: kind.into(),
        place: place.into(),
        system: None,
        entry_key: None,
        content: core.filter(|core| *core != name).map(|_| name.to_string()),
    })
}

fn keep_if_safe(mut settings: FoundSettings, found: &mut Found) {
    let path = &settings.path;
    let size = std::fs::metadata(path).map_or(u64::MAX, |about| about.len());
    let bytes = if size > MAX_SIZE { None } else { std::fs::read(path).ok() };
    match bytes {
        None => {
            let text = "This settings file is too large or can't be read, so it was left out.";
            found.left_out.push(note("unreadable", path.clone(), text));
        }
        Some(bytes) if holds_login(&bytes) => leave_out(path, found),
        Some(bytes) => {
            // Of the bytes that were looked at, so that a later login is never copied.
            settings.sha256 = hash::hex(&Sha256::digest(&bytes));
            found.settings.push(settings);
        }
    }
}

fn leave_out(path: &Path, found: &mut Found) {
    let text = "This file can hold a login, so it was left out.";
    found.left_out.push(note("login", path.to_path_buf(), text));
}

/// Whether a name that stands for a login is followed by a value on its line. It rather
/// leaves out a harmless file.
fn holds_login(bytes: &[u8]) -> bool {
    const WORDS: [&str; 10] = [
        "password",
        "passwd",
        "username",
        "login",
        "token",
        "secret",
        "apikey",
        "api_key",
        "stream_key",
        "credential",
    ];
    // Without the zeros, UTF-16 text reads like any other.
    let bytes: Vec<u8> = bytes.iter().copied().filter(|byte| *byte != 0).collect();
    let text = String::from_utf8_lossy(&bytes).to_lowercase();
    let followed_by_value = |line: &str| {
        WORDS.iter().filter_map(|word| Some(&line[line.find(word)? + word.len()..])).any(|rest| {
            let name_end = rest.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(0);
            rest[name_end..].contains(char::is_alphanumeric)
        })
    };
    text.lines().any(followed_by_value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_login_is_found_in_every_way_of_writing_it() {
        for text in [
            "cheevos_password = \"invented\"",
            "CHEEVOS_TOKEN=invented",
            "global.retroachievements.password=invented",
            "<string name=\"ScraperUsername\" value=\"invented\" />",
            "youtube_stream_key = \"invented\"",
            "\"api_key\": \"invented\"",
        ] {
            assert!(holds_login(text.as_bytes()), "{text}");
            let wide: Vec<u8> = text.bytes().flat_map(|byte| [byte, 0]).collect();
            assert!(holds_login(&wide), "{text}");
        }
        for text in ["cheevos_password = \"\"", "video_smooth = \"true\"", ""] {
            assert!(!holds_login(text.as_bytes()), "{text}");
        }
    }

    #[test]
    fn the_layers_of_retroarch_are_different_kinds() {
        let read = |place: &str| {
            of_retroarch(place.into(), place).map(|s| (s.kind, s.emulator, s.content))
        };
        let of = |kind: &str, emulator: &str, content: Option<&str>| {
            Some((kind.to_string(), emulator.to_string(), content.map(String::from)))
        };
        let snes9x = "retroarch/Snes9x";
        assert_eq!(read("config/Snes9x/Snes9x.cfg"), of("override", snes9x, None));
        assert_eq!(read("config/Snes9x/Orbit.cfg"), of("override", snes9x, Some("Orbit")));
        assert_eq!(read("config/Snes9x/Orbit.opt"), of("core-options", snes9x, Some("Orbit")));
        assert_eq!(read("config/remaps/Snes9x/Orbit.rmp"), of("remap", snes9x, Some("Orbit")));
        assert_eq!(read("config/Snes9x/snes.slangp"), of("shader", snes9x, Some("snes")));
        assert_eq!(read("config/global.slangp"), of("shader", "retroarch", None));
        assert_eq!(read("retroarch-core-options.cfg"), of("core-options", "retroarch", None));
        assert_eq!(read("autoconfig/udev/Pad.cfg"), None);
        assert_eq!(read("saves/Orbit.srm"), None);
    }
}
