//! Titles in the menu caches of Miyoo and TrimUI handhelds.

use formats::read::handheld::CacheRow;
use rusqlite::{Connection, OpenFlags};
use std::path::Path;

/// The rows of a cache such as `GBA_cache7.db`. SQLite writes nothing beside it, because an
/// immutable database needs neither a lock nor a log.
pub(super) fn rows(cache: &Path) -> rusqlite::Result<Vec<CacheRow>> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI;
    let db = Connection::open_with_flags(uri(cache), flags)?;
    let tables: Vec<String> = db
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name LIKE '%\\_roms' ESCAPE '\\'")?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut rows = Vec::new();
    for table in tables {
        let table = table.replace('"', "\"\"");
        let mut query = db.prepare(&format!("SELECT disp, path, type FROM \"{table}\""))?;
        let found = query.query_map([], |row| {
            let text = |column| row.get::<_, Option<String>>(column).map(Option::unwrap_or_default);
            let kind: Option<i64> = row.get(2)?;
            Ok(CacheRow { title: text(0)?, path: text(1)?, folder: kind == Some(1) })
        })?;
        rows.extend(found.collect::<rusqlite::Result<Vec<_>>>()?);
    }
    Ok(rows)
}

fn uri(path: &Path) -> String {
    let mut uri = String::from("file:");
    let path = path.to_string_lossy().replace('\\', "/");
    // `C:/card` needs a slash in front.
    if !path.starts_with('/') {
        uri.push('/');
    }
    for byte in path.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b':' | b'.' | b'-' | b'_' => {
                uri.push(byte as char);
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri + "?immutable=1"
}
