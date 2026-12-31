//! `gamelist-userdata.ini` of Recalbox 10 and later: favourites, play counts and emulator choices
//! beside `gamelist.xml`. A value there wins over the same tag in the list, which is how lists of
//! version 9 still count.

use super::dialect::{Dialect, Value};
use super::{List, text};
use std::collections::HashMap;

/// Path below the system folder, without `./`, to its `(name, value)` pairs in file order.
pub type UserData = HashMap<String, Vec<(String, String)>>;

/// `Sea/Voyage.chd:favorite=true,playcount=4` lines. The path ends at the first `:`, and nothing
/// is escaped, as in `SystemData.cpp`. A line without `:` or text that isn't UTF-8 counts for
/// nothing.
pub fn read_user_data(bytes: &[u8]) -> UserData {
    let mut data = UserData::new();
    let Ok(text) = text(bytes) else { return data };
    for line in text.lines() {
        let Some((path, values)) = line.split_once(':') else { continue };
        let pairs = values.trim().split(',').filter_map(|pair| pair.split_once('='));
        let pairs = pairs.filter(|(name, _)| !name.is_empty());
        let pairs = pairs.map(|(name, value)| (name.to_string(), value.to_string()));
        data.insert(path.trim().to_string(), pairs.collect());
    }
    data
}

/// Puts the values into the entries of the list. Only an entry of the list gets them, because
/// Recalbox ignores a line for a game that its list doesn't name.
pub fn with_user_data(list: &mut List, data: &UserData, dialect: &Dialect) {
    for entry in &mut list.entries {
        for (name, raw) in data.get(&entry.file).into_iter().flatten() {
            entry.extra.retain(|(other, _)| other != name);
            let Some(field) = dialect.field(name) else {
                entry.extra.push((name.clone(), raw.clone()));
                continue;
            };
            entry.fields.remove(&field);
            entry.raw.remove(&field);
            match dialect.decode(field, raw) {
                Value::Known(value) => {
                    if raw.trim() != value {
                        entry.raw.insert(field, raw.clone());
                    }
                    entry.fields.insert(field, value);
                }
                // The program's default, such as `favorite=false`, which also wins over the list.
                Value::NotKnown => {}
                Value::Odd => entry.extra.push((name.clone(), raw.clone())),
            }
        }
    }
}
