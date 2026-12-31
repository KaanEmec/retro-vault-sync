//! Compares signs with real folders. Names are compared without case, because cards and
//! desktop drives mostly ignore it.

use super::Found;
use crate::rules::Sign;
use crate::systems::numbers;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Folder listings, each read only once.
#[derive(Default)]
pub(super) struct Probe(HashMap<PathBuf, Rc<Vec<String>>>);

impl Probe {
    pub(super) fn names(&mut self, folder: &Path) -> Rc<Vec<String>> {
        let list = self.0.entry(folder.to_path_buf()).or_insert_with(|| {
            let children = fs::read_dir(folder).into_iter().flatten().flatten();
            let mut names: Vec<String> =
                children.map(|child| child.file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            Rc::new(names)
        });
        Rc::clone(list)
    }

    /// The first real path that fits a pattern such as `Roms/*/Imgs`.
    fn find(&mut self, root: &Path, pattern: &str) -> Option<String> {
        let (first, rest) = match pattern.split_once('/') {
            Some((first, rest)) => (first, Some(rest)),
            None => (pattern, None),
        };
        for name in self.names(root).iter().filter(|name| fits(first, name)) {
            match rest {
                None => return Some(name.clone()),
                Some(rest) => {
                    if let Some(found) = self.find(&root.join(name), rest) {
                        return Some(format!("{name}/{found}"));
                    }
                }
            }
        }
        None
    }

    /// Adds what the sign shows to `found`. False when it doesn't fit.
    pub(super) fn check(&mut self, sign: &Sign, root: &Path, found: &mut Found) -> bool {
        let mut evidence = Vec::new();
        if let Some(volume) = &sign.volume {
            // A drive is shown as a folder with its name, except on Windows.
            let name = root.file_name().unwrap_or_default().to_string_lossy();
            // Many folders are called `games`, so a whole name counts in its own case.
            if name != volume.as_str() && !(volume.contains('*') && fits(volume, &name)) {
                return false;
            }
            evidence.push(name.into_owned());
        }
        for pattern in &sign.all {
            match self.find(root, pattern) {
                Some(path) => evidence.push(path),
                None => return false,
            }
        }
        if sign.none.iter().any(|pattern| self.find(root, pattern).is_some())
            || !sign.contains.iter().all(|(file, text)| self.contains(root, file, text))
        {
            return false;
        }
        let file = sign.version_file.as_ref().and_then(|file| self.find(root, file));
        let version = file.and_then(|file| version(&root.join(file)));
        if let Some(named) = version.as_deref().map(numbers).filter(|named| !named.is_empty()) {
            let since = sign.since.as_deref().is_some_and(|since| named < numbers(since));
            let before = sign.before.as_deref().is_some_and(|before| named >= numbers(before));
            if since || before {
                return false;
            }
        }
        found.is_weak &= !sign.strong;
        found.version = found.version.take().or(version).or_else(|| sign.version.clone());
        for path in evidence {
            if !found.evidence.contains(&path) {
                found.evidence.push(path);
            }
        }
        true
    }

    fn contains(&mut self, root: &Path, file: &str, text: &str) -> bool {
        let Some(file) = self.find(root, file) else { return false };
        start_of(&root.join(file), 64 * 1024)
            .is_some_and(|start| String::from_utf8_lossy(&start).contains(text))
    }
}

/// `*` stands for any part of a name.
pub(super) fn fits(pattern: &str, name: &str) -> bool {
    let (pattern, name) = (pattern.to_lowercase(), name.to_lowercase());
    let Some((start, rest)) = pattern.split_once('*') else { return pattern == name };
    let Some(mut name) = name.strip_prefix(start) else { return false };
    let mut parts: Vec<&str> = rest.split('*').collect();
    let end = parts.pop().unwrap_or_default();
    for part in parts {
        let Some(at) = name.find(part) else { return false };
        name = &name[at + part.len()..];
    }
    name.ends_with(end)
}

fn start_of(file: &Path, bytes: u64) -> Option<Vec<u8>> {
    let mut start = Vec::new();
    File::open(file).ok()?.take(bytes).read_to_end(&mut start).ok()?;
    Some(start)
}

/// The version in a JSON file, a `version=` line, a Windows program or a line of text.
fn version(file: &Path) -> Option<String> {
    if file.extension().is_some_and(|e| e.eq_ignore_ascii_case("dll")) {
        return program_version(&start_of(file, 64 * 1024 * 1024)?);
    }
    let bytes = start_of(file, 64 * 1024)?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_start_matches('\u{feff}').trim();
    let version = match serde_json::from_str(text) {
        Ok(serde_json::Value::Object(json)) => {
            let value = json.get("version").or_else(|| json.get("Version"))?;
            value.as_str().map_or_else(|| value.to_string(), str::to_string)
        }
        _ => {
            let line = text.lines().find_map(|line| line.trim().strip_prefix("version="));
            line.or_else(|| text.lines().next())?.trim_matches(['"', ' ']).to_string()
        }
    };
    Some(version).filter(|v| !v.is_empty() && v.len() <= 60 && !v.contains(char::is_control))
}

/// Windows programs hold `ProductVersion`, a zero, padding and the version as UTF-16 text.
fn program_version(bytes: &[u8]) -> Option<String> {
    let key: Vec<u8> = "ProductVersion\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let at = bytes.windows(key.len()).position(|part| part == key)? + key.len();
    let units = bytes[at..].as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit));
    let text: Vec<u16> = units.skip_while(|u| *u == 0).take_while(|u| *u != 0).take(60).collect();
    String::from_utf16(&text).ok().filter(|v| v.starts_with(|c: char| c.is_ascii_digit()))
}
