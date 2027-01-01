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

/// Whether a path names a folder on a server that nobody chose. Windows contacts a server only to
/// say whether a file is there, and can send the person's sign-in along. A path from a list or
/// from settings is text from anywhere, so ask this before the disk. `known` holds the folders
/// that the person chose. This compares text and never touches the disk.
pub fn is_on_unknown_server<'a>(path: &Path, known: impl IntoIterator<Item = &'a Path>) -> bool {
    let is_slash = |char| char == '/' || char == '\\';
    let parts = |path: &Path| -> Vec<String> {
        let path = path.to_string_lossy().to_lowercase();
        path.split(is_slash).filter(|part| !part.is_empty()).map(str::to_string).collect()
    };
    let is_on_server =
        |path: &Path| path.to_string_lossy().chars().take_while(|&c| is_slash(c)).count() > 1;
    cfg!(windows)
        && is_on_server(path)
        && !known
            .into_iter()
            .any(|folder| is_on_server(folder) && parts(path).starts_with(&parts(folder)))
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

/// Whether a path can come from a pattern such as `roms/{folder}/images/{stem}-thumb.{ext}`.
pub fn fits(pattern: &str, path: &str) -> bool {
    let mut fixed = pattern.split('{').map(|part| part.split_once('}').map_or(part, |p| p.1));
    let Some(mut rest) = fixed.next().and_then(|start| path.strip_prefix(start)) else {
        return false;
    };
    let all = fixed.all(|part| match rest.rfind(part) {
        // `{stem}` can itself contain the next fixed part, so take the last one that is left.
        Some(at) if !part.is_empty() => {
            rest = &rest[at + part.len()..];
            true
        }
        _ => part.is_empty(),
    });
    all && (rest.is_empty() || pattern.ends_with('}'))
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
    fn only_a_server_that_the_person_chose_is_known() {
        let nas = [Path::new(r"\\nas\Games\"), Path::new(r"D:\RetroArch")];
        let is_unknown = |path: &str| is_on_unknown_server(Path::new(path), nas);
        for path in [r"\\192.0.2.1\x\Star.sfc", "//192.0.2.1/x", r"/\other\x", r"\\nas\Gamesroom\x"]
        {
            assert_eq!(is_unknown(path), cfg!(windows), "{path}");
        }
        for path in [r"\\nas\Games", "//NAS/games/snes/Star.sfc", r"C:\nas\x", r"\x", "/x", "x", ""]
        {
            assert!(!is_unknown(path), "{path}");
        }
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

    #[test]
    fn a_path_fits_a_pattern_only_to_its_end() {
        let list = ".config/retroarch/playlists/{libretro}.lpl";
        assert!(fits(list, ".config/retroarch/playlists/Sony - PlayStation.lpl"));
        assert!(!fits(list, ".config/retroarch/playlists/Sony - PlayStation.lpl.bak"));
        assert!(!fits(list, ".config/retroarch/thumbnails/Kite.png"));
        assert!(fits(
            "roms/{folder}/images/{stem}-thumb.{ext}",
            "roms/gba/images/a-thumb-thumb.png"
        ));
    }
}
