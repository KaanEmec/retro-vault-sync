//! The queue of games to look up at each site online, and what the sites didn't find.

use super::{Catalog, to_json};
use crate::Result;

impl Catalog {
    /// Adds games to the end of a site's queue. A game that waits there already keeps its place.
    pub fn queue_lookups(&self, site: &str, releases: &[i64]) -> Result<()> {
        self.batch(|| {
            for release in releases {
                self.execute(
                    "INSERT OR IGNORE INTO online_queue (site, release_id) VALUES (?1, ?2)",
                    (site, release),
                )?;
            }
            Ok(())
        })
    }

    /// The games that wait for a site, oldest first.
    pub fn queued_lookups(&self, site: &str) -> Result<Vec<i64>> {
        self.rows("SELECT release_id FROM online_queue WHERE site = ?1 ORDER BY id", [site], |r| {
            r.get(0)
        })
    }

    /// Those of these games that the person didn't delete since.
    pub fn still_there(&self, games: &[i64]) -> Result<Vec<i64>> {
        self.rows(
            "SELECT id FROM releases WHERE id IN (SELECT value FROM json_each(?1))",
            [to_json(&games)?],
            |r| r.get(0),
        )
    }

    pub fn finish_lookup(&self, site: &str, release: i64) -> Result<()> {
        self.execute(
            "DELETE FROM online_queue WHERE site = ?1 AND release_id = ?2",
            (site, release),
        )?;
        Ok(())
    }

    /// Notes that a site found nothing for `asked`, such as `sha1:<hex>`, so that it isn't asked
    /// again for `days`.
    pub fn remember_miss(&self, site: &str, asked: &str, days: u32) -> Result<()> {
        self.forget_old_misses()?;
        self.execute(
            "INSERT OR REPLACE INTO online_misses (site, asked, until)
             VALUES (?1, ?2, strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?3))",
            (site, asked, format!("+{days} days")),
        )?;
        Ok(())
    }

    /// Whether a site found nothing for `asked` not long ago.
    pub fn is_miss(&self, site: &str, asked: &str) -> Result<bool> {
        let found: Vec<i64> = self.rows(
            "SELECT 1 FROM online_misses WHERE site = ?1 AND asked = ?2
               AND until > strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
            (site, asked),
            |r| r.get(0),
        )?;
        Ok(!found.is_empty())
    }

    fn forget_old_misses(&self) -> Result<()> {
        self.execute(
            "DELETE FROM online_misses WHERE until <= strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
            [],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_forget_misses_once_they_expire() {
        let catalog = Catalog::in_memory().unwrap();
        catalog.remember_miss("pretend", "sha1:aa", 0).unwrap();
        catalog.remember_miss("pretend", "sha1:bb", 30).unwrap();
        assert!(!catalog.is_miss("pretend", "sha1:aa").unwrap());
        let kept: Vec<String> =
            catalog.rows("SELECT asked FROM online_misses", [], |r| r.get(0)).unwrap();
        assert_eq!(kept, ["sha1:bb"]);
    }
}
