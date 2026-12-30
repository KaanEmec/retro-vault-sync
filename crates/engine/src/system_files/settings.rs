//! Emulator settings in a source, sorted into kinds, without anything that can hold a login.
//!
//! A path such as `/Users/ada/Saves` names a person, and it isn't a login. Such a file is kept
//! as it is, and a note says so. The vault is the person's own and an export takes no settings.
//! Without the line the emulator would do something else, and the copy would no longer match
//! its source.

use super::sources::Found;
use crate::Result;
use crate::hash;
use crate::progress::Progress;
use crate::scan::{note, scan};
use formats::model::SettingsFile;
use formats::paths::{extension, file_name, file_stem};
use std::path::{Path, PathBuf};

/// Real settings files have a few kilobytes.
const MAX_SIZE: u64 = 1 << 20;

#[derive(Debug, Clone, PartialEq)]
pub struct FoundSettings {
    pub path: PathBuf,
    pub sha256: String,
    /// Of the bytes that were looked at, so that a plan needn't read the file again.
    pub size: u64,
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
    let mut personal = Vec::new();
    if !hint.path.is_dir() {
        let place = hint.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let settings = FoundSettings {
            path: hint.path.clone(),
            sha256: String::new(),
            size: 0,
            emulator: hint.emulator.clone(),
            kind: hint.kind.clone(),
            place,
            system: hint.system.clone(),
            entry_key: hint.entry_key.clone(),
            content: None,
        };
        match hint.emulator == "retroarch" && is_main_file(&settings.place) {
            true => leave_out(&settings.path, found),
            false => keep_if_safe(settings, found, &mut personal),
        }
        note_personal(personal, found);
        return Ok(());
    }
    if hint.emulator != "retroarch" {
        return Ok(());
    }
    let scan = scan(&hint.path, progress)?;
    for file in &scan.files {
        let path = scan.full_path(&file.path);
        if is_main_file(&file.path) {
            leave_out(&path, found);
        } else if let Some(settings) = of_retroarch(path, &file.path) {
            keep_if_safe(settings, found, &mut personal);
        }
    }
    note_personal(personal, found);
    Ok(())
}

fn note_personal(files: Vec<PathBuf>, found: &mut Found) {
    let Some(first) = files.first() else { return };
    let name = first.file_name().unwrap_or_default().to_string_lossy();
    let text = format!(
        "Settings that name a personal folder of this computer: {}, such as {name}. They are \
         kept as they are, so a user name can be in them.",
        files.len()
    );
    found.left_out.push(note("personal-path", first.clone(), &text));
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
    let name = file_stem(place);
    Some(FoundSettings {
        path,
        sha256: String::new(),
        size: 0,
        emulator: core.map_or("retroarch".into(), |core| format!("retroarch/{core}")),
        kind: kind.into(),
        place: place.into(),
        system: None,
        entry_key: None,
        content: core.filter(|core| *core != name).map(|_| name.to_string()),
    })
}

fn keep_if_safe(mut settings: FoundSettings, found: &mut Found, personal: &mut Vec<PathBuf>) {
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
            if names_a_person(&bytes) {
                personal.push(path.clone());
            }
            // Of the bytes that were looked at, so that a later login is never copied.
            settings.sha256 = hash::sha256_of(&bytes);
            settings.size = bytes.len() as u64;
            found.settings.push(settings);
        }
    }
}

fn leave_out(path: &Path, found: &mut Found) {
    let text = "This file can hold a login, so it was left out.";
    found.left_out.push(note("login", path.to_path_buf(), text));
}

/// Without the zeros, UTF-16 text reads like any other.
fn text_of(bytes: &[u8]) -> String {
    let bytes: Vec<u8> = bytes.iter().copied().filter(|byte| *byte != 0).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Whether a name that stands for a login is followed by a value. It rather leaves out a
/// harmless file.
fn holds_login(bytes: &[u8]) -> bool {
    let text = text_of(bytes);
    let mut lines = text.lines().filter(|line| !line.trim().is_empty()).peekable();
    while let Some(line) = lines.next() {
        for rest in after_login_names(line) {
            // JSON, YAML and XML can have the value on the next line. An INI file can't.
            let goes_on = matches!(rest.trim(), "" | "\"" | "'")
                || rest.trim_end().ends_with([':', '>', '[', '|']);
            let next = lines.peek().filter(|_| goes_on);
            if [Some(&rest), next].into_iter().flatten().any(|t| t.contains(char::is_alphanumeric))
            {
                return true;
            }
        }
    }
    false
}

/// What follows each name in this line that stands for a login.
fn after_login_names(line: &str) -> Vec<&str> {
    const ANYWHERE: [&str; 14] = [
        "password",
        "passwd",
        "passphrase",
        "username",
        "login",
        "email",
        "token",
        "secret",
        "apikey",
        "api_key",
        "stream_key",
        "credential",
        "authorization",
        "bearer",
    ];
    // Only as the end of a name: `cheevos_user`, and neither `user_language` nor `bypass`.
    const AT_THE_END: [&str; 10] = [
        "user",
        "pass",
        "pwd",
        "psk",
        "auth",
        "wifi.key",
        "wifi2.key",
        "wifi3.key",
        "wifi_key",
        "wpa_key",
    ];
    let lower = line.to_ascii_lowercase();
    let mut found = Vec::new();
    for word in ANYWHERE {
        for (at, _) in lower.match_indices(word) {
            let rest = &line[at + word.len()..];
            let name_end = rest.find(|c: char| !c.is_alphanumeric() && c != '_');
            found.push(&rest[name_end.unwrap_or(rest.len())..]);
        }
    }
    for word in AT_THE_END {
        for (at, _) in lower.match_indices(word) {
            let (before, rest) = (&line[..at], &line[at + word.len()..]);
            // `ScraperUser` starts a new word with its capital letter.
            let starts = !before.ends_with(char::is_alphanumeric)
                || before.ends_with(char::is_lowercase)
                    && line[at..].starts_with(char::is_uppercase);
            // A shader preset numbers its passes.
            let is_shader = before.ends_with("feedback_");
            let after = rest.trim_start_matches(['"', '\'', ' ', '\t']);
            let is_name = after.is_empty() || after.starts_with([':', '=', '>']);
            if starts && !is_shader && (is_name || after.starts_with("value")) {
                found.push(rest);
            }
        }
    }
    found
}

/// Whether a path leads through someone's own folder.
fn names_a_person(bytes: &[u8]) -> bool {
    // Every computer or handheld of a kind has these.
    const NOBODY: [&str; 7] = ["shared", "public", "default", "deck", "pi", "ark", "odroid"];
    text_of(bytes).to_lowercase().lines().any(|line| {
        let mut folders = line.split(['/', '\\']).filter(|part| !part.is_empty()).peekable();
        while let Some(folder) = folders.next() {
            let is_above = matches!(folder, "users" | "home");
            let own = folders.peek().filter(|_| is_above);
            let own = own.map(|name| name.trim_end_matches(['"', '\'', ';', ' ', '\r']));
            if own.is_some_and(|name| !name.is_empty() && !NOBODY.contains(&name)) {
                return true;
            }
        }
        false
    })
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
            "user=invented",
            "pass=invented",
            "cheevos_user=invented",
            "pwd=invented",
            "Email = invented@example.org",
            "auth: invented",
            "wifi.key=invented",
            "<string name=\"ScraperUser\" value=\"invented\" />",
            "{\n  \"password\":\n    \"invented\"\n}",
            "{ \"user\":\r\n\r\n \"invented\" }",
            "<password>\n  invented\n</password>",
            "password: |\n  invented",
            "username_hint = \"\"\nold_password = \"\" # password = invented",
        ] {
            assert!(holds_login(text.as_bytes()), "{text}");
            let wide: Vec<u8> = text.bytes().flat_map(|byte| [byte, 0]).collect();
            assert!(holds_login(&wide), "{text}");
        }
        for text in [
            "cheevos_password = \"\"",
            "cheevos_password = \"\"\nvideo_smooth = \"true\"",
            "wifi.key=\nwifi.enabled=0",
            "video_smooth = \"true\"",
            "user_language = \"0\"",
            "snes_audio_bypass = \"enabled\"",
            "feedback_pass = \"3\"",
            "# The user can press any button",
            "",
        ] {
            assert!(!holds_login(text.as_bytes()), "{text}");
        }
    }

    #[test]
    fn a_path_through_a_personal_folder_is_recognised() {
        for text in [
            "savefile_directory = \"/Users/ada/Saves\"",
            "path=/home/ada",
            "path=C:\\Users\\Ada\\Saves",
            r#"{"path": "C:\\Users\\Ada"}"#,
        ] {
            assert!(names_a_person(text.as_bytes()), "{text}");
        }
        for text in ["path=~/Saves", "path=/home/deck/Saves", "path=/Users/Shared/x", "home = 1"] {
            assert!(!names_a_person(text.as_bytes()), "{text}");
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
