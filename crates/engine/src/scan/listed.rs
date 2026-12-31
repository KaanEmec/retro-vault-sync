//! Which files of a folder with other things in it belong to the games that a launcher lists.

use formats::paths::{extension, file_name, join, parent, stem};
use std::collections::HashSet;

/// Games by their path below the root of the scan. Upper and lower case count as the same,
/// because a cue sheet from Windows doesn't care.
#[derive(Default)]
pub struct Listed {
    /// Each game with and without its file type.
    names: HashSet<String>,
    /// The folders on the way to them.
    folders: HashSet<String>,
}

impl Listed {
    /// False when it was known already.
    pub fn add(&mut self, path: &str) -> bool {
        let path = path.to_lowercase();
        let mut folder = parent(&path);
        while !folder.is_empty() && self.folders.insert(folder.to_string()) {
            folder = parent(folder);
        }
        self.names.insert(stem(&path).to_string());
        self.names.insert(path)
    }

    /// Whether a file or folder is a game, leads to one or has the name of one, such as
    /// `Orbit.ips`, `Orbit.zip.keys`, `Orbit-1.pcm` and the folder `Orbit` beside `Orbit.zip`.
    pub(super) fn takes(&self, path: &str) -> bool {
        let path = path.to_lowercase();
        self.folders.contains(&path)
            || std::iter::successors(Some(path.as_str()), |path| Some(parent(path)))
                .take_while(|path| !path.is_empty())
                .any(|path| self.is_named(path))
    }

    fn is_named(&self, path: &str) -> bool {
        let (folder, name) = (parent(path), file_name(path));
        let known = |name: &str| self.names.contains(&join(folder, name));
        let sound = (extension(name) == "pcm").then(|| name.rsplit_once('-')).flatten();
        known(name)
            || sound.is_some_and(|(game, _)| known(game))
            || name.match_indices('.').any(|(dot, _)| known(&name[..dot]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_listed_game_and_what_has_its_name_is_taken() {
        let mut listed = Listed::default();
        assert!(listed.add("Games/Dr. Sea.zip"));
        assert!(!listed.add("Games/Dr. Sea.zip"));
        for path in [
            "Games",
            "Games/Dr. Sea.zip",
            "games/dr. sea.ZIP",
            "Games/Dr. Sea.zip.keys",
            "Games/Dr. Sea.ips",
            "Games/Dr. Sea-12.pcm",
            "Games/Dr. Sea/disk.chd",
        ] {
            assert!(listed.takes(path), "{path}");
        }
        for path in ["Taxes.pdf", "Games/Dr. Seal.zip", "Games/Dr.zip", "Dr. Sea.zip", "Games/Dr"] {
            assert!(!listed.takes(path), "{path}");
        }
    }
}
