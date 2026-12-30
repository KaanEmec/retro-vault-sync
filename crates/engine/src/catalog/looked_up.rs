//! Which games were looked up in the game database, so that a start doesn't ask again for the
//! whole vault. Games are looked up in the order of their ids, and an id is never used again.

use super::Catalog;
use crate::Result;

/// Key in the `meta` table.
const LOOKED_UP: &str = "looked_up";

impl Catalog {
    /// The last game that was looked up in this database, or 0.
    pub(crate) fn looked_up(&self, database: &str) -> Result<i64> {
        let found = self.looked_up_in()?.filter(|(known, _)| known == database);
        Ok(found.map_or(0, |(_, last)| last))
    }

    pub(crate) fn set_looked_up(&self, database: &str, last: i64) -> Result<()> {
        self.set_meta(LOOKED_UP, &serde_json::json!([database, last]).to_string())
    }

    /// Call it when a game got something that the database may know, such as another system or
    /// file. The games after it are looked up again too, which costs time but does no harm.
    pub(crate) fn look_up_again(&self, release: i64) -> Result<()> {
        match self.looked_up_in()? {
            Some((database, last)) if release <= last => self.set_looked_up(&database, release - 1),
            _ => Ok(()),
        }
    }

    pub(crate) fn look_up_all_again(&self) -> Result<()> {
        self.delete_meta(LOOKED_UP)
    }

    fn looked_up_in(&self) -> Result<Option<(String, i64)>> {
        let text = self.meta(LOOKED_UP)?;
        // One that can't be read only means that all games are looked up again.
        Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
    }
}
