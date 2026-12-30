//! An invented game database: 2,000 entries for each console, and none of them is in the vault.

use crate::Result;
use crate::library::{Dice, SYSTEMS, title};
use engine::reference::Reference;
use std::fmt::Write;
use std::path::Path;

const ENTRIES: usize = 2000;
/// Tells which list belongs to which console: `source, list, system, download`.
const LISTS: &str = include_str!("../../../data/gamedb/lists.tsv");

pub fn build(folder: &Path, seed: u64) -> Result<Reference> {
    let rows = LISTS.lines().map(|line| line.split('\t').collect::<Vec<_>>());
    let rows: Vec<_> = rows.filter(|row| SYSTEMS.contains(&row[2])).collect();
    for (at, system) in SYSTEMS.into_iter().enumerate() {
        let Some(row) = rows.iter().find(|row| row[2] == system) else { continue };
        let mut text = format!("<datafile><header><name>{}</name></header>\n", row[1]);
        for entry in 0..ENTRIES {
            // Numbers beyond those of the vault, so that names are alike and never the same.
            let number = 1_000_000 + at * ENTRIES + entry;
            let name = title(number, &mut Dice(seed ^ number as u64));
            writeln!(
                text,
                "<game name=\"{name} (Europe)\"><rom name=\"{name}.bin\" size=\"9\" \
                 crc=\"{number:08x}\" sha1=\"ff{number:038x}\"/></game>"
            )?;
        }
        text.push_str("</datafile>\n");
        fixtures::write(folder, &format!("lists/{}/{system}.dat", row[0]), text.as_bytes());
    }
    let output = folder.join("games.sqlite");
    gamedb::build(&folder.join("lists"), &output)?;
    Ok(Reference::open(&output)?)
}
