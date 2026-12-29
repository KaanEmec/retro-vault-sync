//! BIOS, firmware, support files and emulator settings.

use super::files::{StoredFile, check_relative, stored_file};
use super::{Catalog, named};
use crate::Result;
use serde::{Deserialize, Serialize};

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
}
