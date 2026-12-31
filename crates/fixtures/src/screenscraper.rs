//! Invented answers of ScreenScraper's API, as it sends them, so that tests need no network.
//! The game, its makers and its member are made up. Keys in the requests it repeats are hidden,
//! as the app hides them.

/// `jeuInfos.php` about Orbit, a game of 4 (Super Nintendo), with the person's limits.
pub const GAME: &str = include_str!("../answers/screenscraper/game.json");
/// `jeuInfos.php` with ScreenScraper's placeholder for a file that is no game.
pub const NOT_A_GAME: &str = include_str!("../answers/screenscraper/notgame.json");
/// `systemesListe.php` with the consoles 1, 3, 4 and 9.
pub const SYSTEMS: &str = include_str!("../answers/screenscraper/systems.json");
