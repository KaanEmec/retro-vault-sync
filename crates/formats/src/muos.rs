//! muOS name files (`MUOS/info/name/<Folder>.json`, `global.json`) and the
//! descriptions in the art catalogue.

use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// A names file that is not one JSON object. It must be left alone.
#[derive(Debug, thiserror::Error, PartialEq)]
#[error("{file} names file: not a JSON object")]
pub struct UnreadableNames {
    /// `folder` or `global`.
    pub file: &'static str,
}

fn object(bytes: &[u8], file: &'static str) -> Result<Map<String, Value>, UnreadableNames> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    serde_json::from_slice(bytes).map_err(|_| UnreadableNames { file })
}

/// Lower-case file stem (or folder name, in `folder.json`) to title.
pub fn parse_names(bytes: &[u8]) -> Result<BTreeMap<String, String>, UnreadableNames> {
    Ok(object(bytes, "folder")?
        .into_iter()
        .filter_map(|(key, value)| match value {
            Value::String(title) => Some((key.to_lowercase(), title)),
            _ => None,
        })
        .collect())
}

/// The new `<Folder>.json` with the given titles (file stem to title), or `None` when
/// muOS already shows them all.
///
/// A folder's own file replaces `global.json`, so a new one starts from the global
/// titles. An existing one already hides them.
pub fn render_names(
    folder: Option<&[u8]>,
    global: Option<&[u8]>,
    titles: &BTreeMap<String, String>,
) -> Result<Option<Vec<u8>>, UnreadableNames> {
    let mut names = match (folder, global) {
        (Some(bytes), _) => object(bytes, "folder")?,
        (None, Some(bytes)) => object(bytes, "global")?,
        (None, None) => Map::new(),
    };
    let mut changed = false;
    // muOS looks names up by the lower-case stem.
    let mut spellings: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for name in names.keys() {
        spellings.entry(name.to_lowercase()).or_default().push(name.clone());
    }
    for (stem, title) in titles {
        let key = stem.to_lowercase();
        let old = spellings.remove(&key).unwrap_or_default();
        let shown = old.first().and_then(|name| names[name].as_str()).unwrap_or(stem);
        if title.trim().is_empty() || shown == title {
            continue;
        }
        for name in old.iter().filter(|name| **name != key) {
            names.shift_remove(name);
        }
        names.insert(key, Value::String(title.clone()));
        changed = true;
    }
    if !changed {
        return Ok(None);
    }
    let mut bytes = serde_json::to_vec_pretty(&names).unwrap_or_default();
    bytes.push(b'\n');
    Ok(Some(bytes))
}

/// The description in `catalogue/<name>/text/<stem>.txt`.
pub fn parse_text(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    text.trim_start_matches('\u{feff}').replace("\r\n", "\n").trim_end().to_string()
}

/// The new text file, or `None` when there is nothing to write: no description, or
/// the card's file already says it.
pub fn render_text(existing: Option<&[u8]>, description: &str) -> Option<Vec<u8>> {
    let wanted = parse_text(description.as_bytes());
    if wanted.is_empty() || existing.is_some_and(|bytes| parse_text(bytes) == wanted) {
        return None;
    }
    Some(format!("{wanted}\n").into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    fn written(folder: Option<&str>, global: Option<&str>, wanted: &[(&str, &str)]) -> String {
        let bytes =
            render_names(folder.map(str::as_bytes), global.map(str::as_bytes), &titles(wanted));
        String::from_utf8(bytes.unwrap().unwrap()).unwrap()
    }

    #[test]
    fn the_card_fixture_round_trips() {
        let file = br#"{"orbit (world)": "Orbit"}"#;
        assert_eq!(parse_names(file).unwrap(), titles(&[("orbit (world)", "Orbit")]));
        let same = titles(&[("Orbit (World)", "Orbit")]);
        assert_eq!(render_names(Some(file), None, &same), Ok(None));
    }

    #[test]
    fn a_title_only_in_the_global_file_is_still_shown_with_a_new_folder_file() {
        let global = r#"{"voyage": "The Voyage"}"#;
        let out = written(None, Some(global), &[("Drift", "Drift: Night Run")]);
        assert_eq!(
            parse_names(out.as_bytes()).unwrap(),
            titles(&[("drift", "Drift: Night Run"), ("voyage", "The Voyage")])
        );
    }

    #[test]
    fn keys_are_lower_case_and_other_entries_keep_their_order() {
        let folder = r#"{"zed": "Z", "Orbit": "Old", "other": 1}"#;
        let out = written(Some(folder), Some(r#"{"hidden": "x"}"#), &[("ORBIT", "New")]);
        assert_eq!(out, "{\n  \"zed\": \"Z\",\n  \"other\": 1,\n  \"orbit\": \"New\"\n}\n");
    }

    #[test]
    fn no_file_is_written_when_every_title_is_the_file_name() {
        assert_eq!(render_names(None, None, &titles(&[("Drift", "Drift")])), Ok(None));
    }

    #[test]
    fn a_broken_names_file_is_left_alone() {
        let wanted = titles(&[("a", "b")]);
        assert_eq!(
            render_names(Some(b"{oops"), None, &wanted),
            Err(UnreadableNames { file: "folder" })
        );
        assert_eq!(
            render_names(None, Some(b"[]"), &wanted),
            Err(UnreadableNames { file: "global" })
        );
    }

    #[test]
    fn a_description_round_trips_and_is_not_rewritten() {
        let file = b"\xef\xbb\xbfA fictional racer.\r\n";
        assert_eq!(parse_text(file), "A fictional racer.");
        assert_eq!(render_text(Some(file), "A fictional racer."), None);
        assert_eq!(render_text(Some(file), ""), None);
        assert_eq!(render_text(None, "A racer."), Some(b"A racer.\n".to_vec()));
    }
}
