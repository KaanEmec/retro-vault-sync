//! RetroFE's settings, as its `Configuration.cpp` reads them. A collection is a folder below
//! `collections`, and its settings can move its games and each kind of its artwork.

use std::collections::HashMap;

/// The lines that count, without comments. RetroFE takes everything behind a `#` as one.
pub(crate) fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(|line| line.split('#').next().unwrap_or_default().trim())
        .filter(|line| !line.is_empty())
}

/// `key = value` lines of several files. A later one wins.
fn values<'a>(texts: impl IntoIterator<Item = &'a str>) -> HashMap<String, String> {
    let pairs = texts.into_iter().flat_map(lines).filter_map(|line| line.split_once('='));
    pairs.map(|(key, value)| (key.trim().into(), value.trim().into())).collect()
}

/// The settings for everything, `settings.conf`.
pub(crate) struct Settings(HashMap<String, String>);

impl Settings {
    pub fn new<'a>(texts: impl IntoIterator<Item = &'a str>) -> Settings {
        Settings(values(texts))
    }

    pub fn value(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(String::as_str).filter(|value| !value.is_empty())
    }

    /// One collection with its own files on top.
    pub fn collection<'a>(
        &'a self,
        name: &'a str,
        texts: impl IntoIterator<Item = &'a str>,
    ) -> Collection<'a> {
        Collection { settings: self, name, own: values(texts) }
    }
}

pub(crate) struct Collection<'a> {
    settings: &'a Settings,
    pub name: &'a str,
    own: HashMap<String, String>,
}

impl Collection<'_> {
    pub fn value(&self, key: &str) -> Option<String> {
        let base = |key| self.settings.value(key).unwrap_or("collections");
        let value = self.own.get(key)?;
        let value = value
            .replace("%ITEM_COLLECTION_NAME%", self.name)
            .replace("%BASE_ITEM_PATH%", base("baseItemPath"))
            .replace("%BASE_MEDIA_PATH%", base("baseMediaPath"));
        Some(value).filter(|value| !value.is_empty())
    }

    pub fn is_on(&self, key: &str) -> bool {
        self.value(key).is_some_and(|value| {
            ["yes", "true", "on"].iter().any(|yes| value.eq_ignore_ascii_case(yes))
        })
    }

    /// Where the games are, relative to RetroFE's own folder or absolute. `None` for the usual
    /// folder. Several folders have a `;` between them.
    pub fn games(&self) -> Option<String> {
        let base = || self.settings.value("baseItemPath");
        self.value("list.path").or_else(|| Some(format!("{}/{}", base()?, self.name)))
    }

    /// The same for one kind of artwork, such as `logo`.
    pub fn artwork(&self, kind: &str) -> Option<String> {
        let base = || self.settings.value("baseMediaPath");
        let usual = || Some(format!("{}/{}/medium_artwork/{kind}", base()?, self.name));
        self.value(&format!("media.{kind}")).or_else(usual)
    }

    /// The name of the lists in `meta` with the details of its games.
    pub fn details(&self) -> String {
        self.value("metadata.type").unwrap_or_else(|| self.name.into())
    }

    /// File types of the games, without the dot.
    pub fn types(&self) -> Vec<String> {
        let types = self.value("list.extensions").unwrap_or_default();
        let types = types.split(',').map(str::trim).filter(|kind| !kind.is_empty());
        types.map(str::to_string).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retrofe_settings_move_games_and_artwork_and_a_later_file_wins() {
        let none = Settings::new([]);
        let usual = none.collection("Moss", ["# list.path = X\nlist.extensions = zip, SFC # all"]);
        assert_eq!((usual.games(), usual.artwork("logo")), (None, None));
        assert_eq!(
            (usual.details(), usual.types()),
            ("Moss".into(), vec!["zip".into(), "SFC".into()])
        );

        let global = ["baseItemPath = D:/roms\nbaseMediaPath=D:/media", "baseItemPath=E:/roms\r\n"];
        let settings = Settings::new(global);
        let moved = settings.collection("Moss", []);
        assert_eq!(moved.games().unwrap(), "E:/roms/Moss");
        assert_eq!(moved.artwork("logo").unwrap(), "D:/media/Moss/medium_artwork/logo");
        let text = "list.path=%BASE_ITEM_PATH%/%ITEM_COLLECTION_NAME%/a;../b\nmedia.logo = logos\n\
                    metadata.type = MAME\nlist.romHierarchy = Yes\nlist.menuSort = no";
        let own = settings.collection("Moss", [text]);
        assert_eq!(own.games().unwrap(), "E:/roms/Moss/a;../b");
        assert_eq!((own.artwork("logo").unwrap(), own.details()), ("logos".into(), "MAME".into()));
        assert!(own.is_on("list.romHierarchy") && !own.is_on("list.menuSort"));
    }
}
