//! An invented ES-DE library to import: tiny games in a few folders, each with a cover.

use crate::library::Dice;
use std::fmt::Write;
use std::path::Path;

const SYSTEMS: [(&str, &str); 5] =
    [("nes", "nes"), ("snes", "sfc"), ("gb", "gb"), ("gba", "gba"), ("megadrive", "md")];

/// `number` tells libraries with different games apart.
pub fn write(root: &Path, seed: u64, number: u64, games: usize) {
    let mut dice = Dice(seed.wrapping_add(number << 32));
    for (at, (system, kind)) in SYSTEMS.into_iter().enumerate() {
        let mut list = String::from("<?xml version=\"1.0\"?>\n<gameList>\n");
        for game in (at..games).step_by(SYSTEMS.len()) {
            let name = format!("Shelf {number} Game {game}");
            // Sizes of real games are few, so many of these are equal too.
            let content = fixtures::bytes(dice.below(u64::MAX), 2048 << (game / 5 % 4));
            fixtures::write(root, &format!("ROMs/{system}/{name}.{kind}"), &content);
            // Every cover has a colour of its own.
            let [_, colour @ ..] = (number as u32 * 100_000 + game as u32).to_be_bytes();
            let cover = fixtures::png(12, 16, colour);
            let place = format!("ES-DE/downloaded_media/{system}/covers/{name}.png");
            fixtures::write(root, &place, &cover);
            let _ = writeln!(
                list,
                "<game><path>./{name}.{kind}</path><name>{name}</name><rating>0.5</rating>\
                 <genre>Puzzle</genre><desc>An invented game.</desc></game>"
            );
        }
        list.push_str("</gameList>\n");
        fixtures::write(root, &format!("ES-DE/gamelists/{system}/gamelist.xml"), list.as_bytes());
    }
}
