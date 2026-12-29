//! The small lists beside the `Imgs` folder firmwares: Koriki alias files, the arcade
//! title table `mame.csv`, and favourites with one JSON object per line.

use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// Reads `stem=Title` lines. SimpleMenu drops the text after a second `=`.
pub fn parse_alias(text: &str) -> Vec<(String, String)> {
    text.trim_start_matches('\u{feff}').lines().filter_map(alias_line).collect()
}

fn alias_line(line: &str) -> Option<(String, String)> {
    let mut parts = line.split('=');
    let (stem, title) = (parts.next()?, parts.next()?);
    (!stem.is_empty() && !title.is_empty()).then(|| (stem.to_string(), title.to_string()))
}

/// Sets the given titles (stem to title) and keeps every other line as it is.
/// An `=` in a title becomes `-`. A stem that holds `=` can't have a title.
pub fn render_alias(existing: &str, titles: &BTreeMap<String, String>) -> String {
    let mut missing: BTreeMap<&str, String> = titles
        .iter()
        .filter(|(stem, _)| !stem.contains(['=', '\r', '\n']))
        .map(|(stem, title)| (stem.as_str(), one_line(title).replace('=', "-")))
        .filter(|(_, title)| !title.is_empty())
        .collect();
    let ours: BTreeSet<&str> = missing.keys().copied().collect();
    let mut out = String::new();
    for line in existing.trim_start_matches('\u{feff}').lines() {
        match alias_line(line).filter(|(stem, _)| ours.contains(stem.as_str())) {
            // A second line for the same game is dropped.
            Some((stem, _)) => {
                if let Some(title) = missing.remove(stem.as_str()) {
                    out += &format!("{stem}={title}\n");
                }
            }
            None => {
                out += line;
                out.push('\n');
            }
        }
    }
    for (stem, title) in missing {
        out += &format!("{stem}={title}\n");
    }
    out
}

/// Reads `short name,title` lines. There is no header and no quoting, and a title
/// may hold more commas.
pub fn parse_mame_csv(bytes: &[u8]) -> Vec<(String, String)> {
    let text = String::from_utf8_lossy(bytes);
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|line| line.split_once(','))
        .filter(|(set, _)| !set.is_empty())
        .map(|(set, title)| (set.to_string(), title.to_string()))
        .collect()
}

/// Appends a line for each set that the file doesn't name. Existing bytes are never
/// changed: the file may hold titles a person edited.
pub fn append_mame_csv(existing: &[u8], titles: &BTreeMap<String, String>) -> Vec<u8> {
    let known: BTreeSet<String> =
        parse_mame_csv(existing).into_iter().map(|(set, _)| set.to_lowercase()).collect();
    let end = if existing.windows(2).any(|pair| pair == b"\r\n") { "\r\n" } else { "\n" };
    let mut out = existing.to_vec();
    for (set, title) in titles {
        let title = one_line(title);
        if set.contains([',', '\r', '\n'])
            || title.is_empty()
            || known.contains(&set.to_lowercase())
        {
            continue;
        }
        if !out.is_empty() && !out.ends_with(b"\n") {
            out.extend_from_slice(end.as_bytes());
        }
        out.extend_from_slice(format!("{set},{title}{end}").as_bytes());
    }
    out
}

fn one_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ").trim().to_string()
}

/// One line of `favourite.json` (Onion) or `favourite2.json` (TrimUI).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Favourite {
    pub label: String,
    /// Absolute device path of the game, with `..` steps resolved.
    pub rompath: String,
    pub imgpath: Option<String>,
}

/// Reads favourites. The file as a whole is not JSON, so each line is read alone and
/// a line that can't be read is skipped.
pub fn parse_favourites(text: &str) -> Vec<Favourite> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|line| {
            serde_json::from_str::<Favourite>(line.trim().trim_end_matches(',')).ok()
        })
        .filter(|favourite| !favourite.rompath.is_empty())
        .map(|favourite| Favourite {
            rompath: resolve(&favourite.rompath),
            imgpath: favourite.imgpath.as_deref().map(resolve),
            ..favourite
        })
        .collect()
}

/// Onion writes `Emu/GBA/../../Roms/GBA/Orbit.gba`.
fn resolve(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "." => {}
            ".." if parts.last().is_some_and(|last| !last.is_empty()) => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn an_alias_file_round_trips_and_loses_text_after_a_second_equals_sign() {
        let text = "orbit=Orbit: Night Run\ndrift=Drift = Fast\nnot a line\n";
        assert_eq!(
            parse_alias(text),
            [("orbit".into(), "Orbit: Night Run".into()), ("drift".into(), "Drift ".into())]
        );
        assert_eq!(render_alias(text, &BTreeMap::new()), text);
    }

    #[test]
    fn alias_titles_are_set_by_stem_and_other_lines_stay() {
        let out = render_alias(
            "orbit=Old\r\n# mine\r\nother=Kept\r\norbit=Again\r\n",
            &titles(&[("orbit", "Orbit = Moon"), ("drift", "Drift\nRun"), ("a=b", "No")]),
        );
        assert_eq!(out, "orbit=Orbit - Moon\n# mine\nother=Kept\ndrift=Drift Run\n");
    }

    #[test]
    fn an_arcade_title_is_split_at_the_first_comma() {
        assert_eq!(
            parse_mame_csv(b"driftrc,Drift Racer (World, set 1)\n"),
            [("driftrc".into(), "Drift Racer (World, set 1)".into())]
        );
    }

    #[test]
    fn existing_arcade_lines_stay_and_only_missing_sets_are_added() {
        let existing = b"driftrc,My Name\r\nodd\xff,Latin\r\norbit,Orbit";
        let wanted = titles(&[("DriftRC", "Drift Racer"), ("voyage", "Voyage, The")]);
        let out = append_mame_csv(existing, &wanted);
        assert!(out.starts_with(existing));
        assert_eq!(&out[existing.len()..], b"\r\nvoyage,Voyage, The\r\n");
        assert_eq!(append_mame_csv(&out, &wanted), out);
    }

    #[test]
    fn favourites_are_read_line_by_line_and_their_paths_resolved() {
        let text = concat!(
            r#"{"label":"Orbit","launch":"/mnt/SDCARD/Emu/GBA/../../Emu/GBA/launch.sh","type":5,"#,
            r#""imgpath":"/mnt/SDCARD/Emu/GBA/../../Roms/GBA/Imgs/Orbit.png","#,
            r#""rompath":"/mnt/SDCARD/Emu/GBA/../../Roms/GBA/Orbit.gba"}"#,
            "\nbroken {\n",
            r#"{"label":"Drift","rompath":"/mnt/SDCARD/Roms/GBA/Drift.gba"},"#,
            "\n"
        );
        let read = parse_favourites(text);
        assert_eq!(read.len(), 2);
        assert_eq!(read[0].rompath, "/mnt/SDCARD/Roms/GBA/Orbit.gba");
        assert_eq!(read[0].imgpath.as_deref(), Some("/mnt/SDCARD/Roms/GBA/Imgs/Orbit.png"));
        assert_eq!(read[1].label, "Drift");
    }
}
