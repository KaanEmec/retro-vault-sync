//! An invented Skyscraper cache of one platform, written as Skyscraper writes it: `db.xml`,
//! `quickid.xml`, `priorities.xml`, and media files without a file type below
//! `<type>s/<source>/<id>`.

use crate::{jpeg, png, tree, write};
use std::path::Path;

/// One game of an invented cache.
pub struct CachedGame<'a> {
    /// The cache id: SHA-1 of the game file, or of its name.
    pub id: &'a str,
    /// The path that `quickid.xml` names, from the computer that ran Skyscraper. Empty for none.
    pub rom: &'a str,
    pub title: &'a str,
}

/// 2026-01-01T00:00:00Z and 2026-02-01T00:00:00Z in milliseconds, as Skyscraper writes times.
pub const JANUARY: u64 = 1_767_225_600_000;
pub const FEBRUARY: u64 = 1_769_904_000_000;

/// Writes the cache into `folder`, such as `cache/snes`. Each game has a title, two descriptions
/// (`priorities.xml` puts the older one first), a release date, genres, players, a rating, a
/// cover of 800 by 600, a screenshot, fanart of 1280 by 720 and an older one of 1920 by 1080 from
/// another site, and a wheel whose file is missing.
pub fn skyscraper_cache(folder: &Path, games: &[CachedGame]) {
    let mut db = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<resources>\n");
    let mut quick = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<quickids>\n");
    for game in games {
        let id = game.id;
        let mut resource = |kind: &str, source: &str, time: u64, value: &str| {
            db.push_str(&format!(
                "    <resource id=\"{id}\" type=\"{kind}\" source=\"{source}\" \
                 timestamp=\"{time}\">{value}</resource>\n"
            ));
        };
        let description = format!("Invented story of {} &amp; friends.", game.title);
        resource("title", "screenscraper", JANUARY, game.title);
        resource("description", "screenscraper", JANUARY, &description);
        resource("description", "thegamesdb", FEBRUARY, "A newer invented story.");
        resource("releasedate", "thegamesdb", FEBRUARY, "1994-03-01");
        resource("tags", "screenscraper", JANUARY, "Action, Platform");
        resource("players", "screenscraper", JANUARY, "1-2");
        resource("rating", "screenscraper", JANUARY, "0.8");
        resource("platform", "screenscraper", JANUARY, "Super Nintendo");
        for (kind, bytes) in [
            ("cover", png(800, 600, [40, 80, 160])),
            ("screenshot", png(256, 224, [10, 120, 30])),
            ("fanart", jpeg(1280, 720, [90, 20, 20])),
        ] {
            let path = format!("{kind}s/screenscraper/{id}");
            write(folder, &path, &bytes);
            resource(kind, "screenscraper", JANUARY, &path);
        }
        let older = format!("fanarts/thegamesdb/{id}");
        write(folder, &older, &png(1920, 1080, [200, 180, 40]));
        resource("fanart", "thegamesdb", JANUARY - 1000, &older);
        resource("wheel", "screenscraper", JANUARY, &format!("wheels/screenscraper/{id}"));
        if !game.rom.is_empty() {
            quick.push_str(&format!(
                "    <quickid filepath=\"{}\" timestamp=\"{JANUARY}\" id=\"{id}\"/>\n",
                game.rom
            ));
        }
    }
    db.push_str("</resources>\n");
    quick.push_str("</quickids>\n");
    let priorities = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<priorities>\n  \
        <order type=\"description\">\n    <source>screenscraper</source>\n    \
        <source>thegamesdb</source>\n  </order>\n</priorities>\n";
    tree(
        folder,
        &[
            ("db.xml", db.as_bytes()),
            ("quickid.xml", quick.as_bytes()),
            ("priorities.xml", priorities.as_bytes()),
        ],
    );
}
