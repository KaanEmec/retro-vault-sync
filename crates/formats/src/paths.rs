//! Paths as text with `/`, as lists, the catalog and the rules hold them. They may name files
//! of another computer, so the ones of this system don't fit.

use std::path::Path;

pub fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() { name.to_string() } else { format!("{folder}/{name}") }
}

/// The folder of a path, `""` for the root.
pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

pub fn file_name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// The path without its file type.
pub fn stem(path: &str) -> &str {
    let name_at = path.len() - file_name(path).len();
    path[name_at..].rfind('.').map_or(path, |dot| &path[..name_at + dot])
}

/// The file name without its type, which launchers show for a game without a title.
pub fn file_stem(path: &str) -> &str {
    stem(file_name(path))
}

/// Lower case, without the dot. Empty when there is none.
pub fn extension(path: &str) -> String {
    let name = file_name(path);
    name.rsplit_once('.').map_or(String::new(), |(_, extension)| extension.to_lowercase())
}

/// `None` for a name that isn't Unicode.
pub fn slashed(path: &Path) -> Option<String> {
    let parts: Option<Vec<&str>> = path.iter().map(|part| part.to_str()).collect();
    parts.map(|parts| parts.join("/"))
}

/// Reads `reference` as seen from `folder`. `None` when it leads out of the root of both.
pub fn resolve(folder: &str, reference: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in folder.split('/').chain(reference.split('/')) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    Some(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_path_can_be_written_in_many_ways() {
        assert_eq!(resolve("", "./a//b").as_deref(), Some("a/b"));
        assert_eq!(resolve("a", "./b").as_deref(), Some("a/b"));
        assert_eq!(resolve("a/c", "../b").as_deref(), Some("a/b"));
        assert_eq!(resolve("a", "../../b"), None);
    }

    #[test]
    fn a_dot_in_a_folder_is_no_file_type() {
        assert_eq!(
            (stem("Dr. Sea/Orbit"), extension("Dr. Sea/Orbit")),
            ("Dr. Sea/Orbit", "".into())
        );
        assert_eq!(
            (stem("nes/Orbit.v1.NES"), file_stem("nes/Orbit.v1.NES")),
            ("nes/Orbit.v1", "Orbit.v1")
        );
        assert_eq!(extension("nes/Orbit.v1.NES"), "nes");
    }
}
