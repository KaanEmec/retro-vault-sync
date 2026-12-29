//! BIOS, firmware, support files and emulator settings.

use super::files::{Affected, StoredFile, affected, check_relative, stored_file};
use super::{Catalog, named, to_json};
use crate::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

formats::named_enum! {
    SystemGroup { Bios = "bios", Firmware = "firmware", Support = "support" }
}

/// One use of a system file. The same file may serve several emulators.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SystemUse {
    pub system: String,
    /// Empty when any emulator can use it.
    pub emulator: String,
    pub group: SystemGroup,
    /// The name the emulator wants, may have folders.
    pub name: String,
}

/// One use of a settings file.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SettingsUse {
    pub emulator: String,
    pub preset: String,
    /// `settings`, `core-options`, `override`, `remap`, `shader`.
    pub kind: String,
    pub system: Option<String>,
    pub release: Option<i64>,
}

impl Catalog {
    pub fn add_system_use(&self, file: i64, use_: &SystemUse) -> Result<()> {
        check_relative(&use_.name)?;
        self.execute(
            "INSERT OR REPLACE INTO system_files (file_id, system, emulator, grp, name)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            (file, &use_.system, &use_.emulator, use_.group.as_str(), &use_.name),
        )?;
        Ok(())
    }

    /// Every use of every system file, by system and name.
    pub fn system_files(&self) -> Result<Vec<(StoredFile, SystemUse)>> {
        self.rows(
            "SELECT * FROM system_files JOIN files ON id = file_id
             ORDER BY system, name, emulator, id",
            [],
            |r| {
                let use_ = SystemUse {
                    system: r.get("system")?,
                    emulator: r.get("emulator")?,
                    group: named(r, "grp", SystemGroup::parse)?,
                    name: r.get("name")?,
                };
                Ok((stored_file(r)?, use_))
            },
        )
    }

    pub fn add_settings_use(&self, file: i64, use_: &SettingsUse) -> Result<()> {
        self.execute(
            "INSERT OR REPLACE INTO settings_files
               (file_id, emulator, preset, kind, system, release_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            (file, &use_.emulator, &use_.preset, &use_.kind, &use_.system, use_.release),
        )?;
        Ok(())
    }

    pub fn settings_files(&self) -> Result<Vec<(StoredFile, SettingsUse)>> {
        self.rows(
            "SELECT files.*, emulator, preset, settings_files.kind AS settings_kind, system,
               release_id
             FROM settings_files JOIN files ON id = file_id ORDER BY emulator, preset, path",
            [],
            |r| {
                let use_ = SettingsUse {
                    emulator: r.get("emulator")?,
                    preset: r.get("preset")?,
                    kind: r.get("settings_kind")?,
                    system: r.get("system")?,
                    release: r.get("release_id")?,
                };
                Ok((stored_file(r)?, use_))
            },
        )
    }

    /// Patches, and the arcade BIOS and device sets that are kept for other games, as
    /// `(file, release, system, is a patch)`.
    pub(crate) fn support_files(&self) -> Result<Vec<(StoredFile, i64, String, bool)>> {
        self.rows(
            "SELECT files.*, releases.id AS release_id, system, role = 'patch' AS is_patch
             FROM release_files JOIN releases ON releases.id = release_id
               JOIN files ON files.id = file_id
             WHERE role = 'patch' OR releases.kind = 'needed'
             GROUP BY files.id ORDER BY system, name",
            [],
            |r| Ok((stored_file(r)?, r.get("release_id")?, r.get("system")?, r.get("is_patch")?)),
        )
    }

    /// How many games each console has of each region, as `((system, region), games)`.
    pub(crate) fn games_by_region(&self) -> Result<Vec<((String, String), u64)>> {
        self.rows(
            "SELECT system, region, count(*) FROM listing GROUP BY system, region
             ORDER BY system, region",
            [],
            |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)),
        )
    }

    /// The games of these consoles and regions, and one more, in list order.
    pub(crate) fn games_in(
        &self,
        groups: &BTreeSet<(String, String)>,
        game: Option<i64>,
    ) -> Result<Vec<Affected>> {
        self.rows(
            "SELECT release_id, title, system FROM listing
             WHERE release_id = ?2 OR (system, region) IN (
               SELECT value ->> 0, value ->> 1 FROM json_each(?1))
             ORDER BY sort_key, release_id",
            (to_json(groups)?, game),
            affected,
        )
    }
}
