//! An invented RetroArch setup of another computer: playlists of tiny games with paths on
//! `D:`, thumbnails for half of them, play time for a tenth and a few favourites.

use std::fmt::Write;
use std::path::Path;

pub const GAMES: usize = 50_000;

const SYSTEMS: [(&str, &str, &str); 5] = [
    ("nes", "nes", "Nintendo - Nintendo Entertainment System"),
    ("snes", "sfc", "Nintendo - Super Nintendo Entertainment System"),
    ("gb", "gb", "Nintendo - Game Boy"),
    ("gba", "gba", "Nintendo - Game Boy Advance"),
    ("megadrive", "md", "Sega - Mega Drive - Genesis"),
];

/// The setup is in `RetroArch`, its games in `Games`.
pub fn write(root: &Path) {
    let mut favourites = Vec::new();
    for (at, (folder, kind, database)) in SYSTEMS.into_iter().enumerate() {
        let mut items = Vec::new();
        for game in (at..GAMES).step_by(SYSTEMS.len()) {
            let name = format!("Game {game} (World)");
            fixtures::write(root, &format!("Games/{folder}/{name}.{kind}"), b"");
            if game % 2 == 0 {
                let place =
                    format!("RetroArch/thumbnails/{database}/Named_Boxarts/Game {game}.png");
                fixtures::write(root, &place, b"");
            }
            if game % 10 == 0 {
                let log = r#"{"runtime": "1:00:00", "last_played": "2024-05-06 07:08:09"}"#;
                fixtures::write(
                    root,
                    &format!("RetroArch/playlists/logs/{name}.lrtl"),
                    log.as_bytes(),
                );
            }
            let item = format!(
                r#"{{"path": "D:\\Games\\{folder}\\{name}.{kind}", "label": "{name}", "core_path": "DETECT", "core_name": "DETECT", "crc32": "00000000|crc", "db_name": "{database}.lpl"}}"#
            );
            if game % 50 == 0 {
                favourites.push(item.clone());
            }
            items.push(item);
        }
        fixtures::write(root, &format!("RetroArch/playlists/{database}.lpl"), &list(&items));
    }
    fixtures::write(root, "RetroArch/playlists/builtin/content_favorites.lpl", &list(&favourites));
    fixtures::write(root, "RetroArch/retroarch.cfg", b"");
}

fn list(items: &[String]) -> Vec<u8> {
    let mut text = String::from("{\"version\": \"1.5\", \"items\": [\n");
    let _ = write!(text, "{}", items.join(",\n"));
    text.push_str("\n]}\n");
    text.into_bytes()
}
