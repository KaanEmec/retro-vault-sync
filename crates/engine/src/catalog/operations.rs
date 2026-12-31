//! Imports and exports, for Activity and for continuing after a stop.

use super::{Catalog, from_json, id_list, named, to_json};
use crate::{Error, Result};
use rusqlite::Row;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

formats::named_enum! {
    OperationKind { Import = "import", Export = "export" }
}

formats::named_enum! {
    OperationState {
        Running = "running",
        /// Stopped or crashed. It can continue.
        Interrupted = "interrupted",
        /// Ended, but not everything worked.
        Partial = "partial",
        Done = "done",
        Discarded = "discarded",
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Operation {
    pub id: i64,
    pub kind: OperationKind,
    pub state: OperationState,
    /// The source or the destination.
    pub place: String,
    pub product: String,
    pub started_at: String,
    pub ended_at: Option<String>,
}

fn operation(r: &Row) -> rusqlite::Result<Operation> {
    Ok(Operation {
        id: r.get("id")?,
        kind: named(r, "kind", OperationKind::parse)?,
        state: named(r, "state", OperationState::parse)?,
        place: r.get("place")?,
        product: r.get("product")?,
        started_at: r.get("started_at")?,
        ended_at: r.get("ended_at")?,
    })
}

const COLUMNS: &str = "id, kind, state, place, product, started_at, ended_at";

/// How far a copy came, for showing it after it was stopped and after a restart.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Reached {
    /// All games it is about.
    pub games: u64,
    pub done: u64,
    pub total: u64,
    /// The last file whose copy was checked.
    pub last_file: Option<String>,
    /// Why it was interrupted. `None` when nothing could note it, such as in a crash.
    #[serde(default)]
    pub stopped: Option<Stopped>,
    /// The systems of an import, in the order they are copied. Empty for an export.
    #[serde(default)]
    pub systems: Vec<String>,
}

formats::named_enum! {
    StopReason {
        Person = "person",
        DiskFull = "disk_full",
        DriveGone = "drive_gone",
        /// The source can't be read any more as it was.
        SourceChanged = "source_changed",
        Other = "other",
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stopped {
    pub reason: StopReason,
    /// The drive or folder that is gone, or what the error said.
    pub detail: String,
}

impl Catalog {
    /// Notes that work starts. `plan` must be enough to continue it later.
    pub fn start_operation(
        &self,
        kind: OperationKind,
        place: &str,
        product: &str,
        plan: &impl Serialize,
    ) -> Result<i64> {
        self.insert(
            "INSERT INTO operations (kind, state, place, product, plan)
             VALUES (?1, 'running', ?2, ?3, ?4)",
            (kind.as_str(), place, product, to_json(plan)?),
        )
    }

    /// Replaces what the operation needs to continue.
    pub(crate) fn set_plan(&self, id: i64, plan: &impl Serialize) -> Result<()> {
        self.execute("UPDATE operations SET plan = ?2 WHERE id = ?1", (id, to_json(plan)?))?;
        Ok(())
    }

    /// Notes which steps of an import are done, in the transaction that stores what they did.
    pub(crate) fn finish_steps(&self, id: i64, keys: &[String]) -> Result<()> {
        self.execute(
            "INSERT OR IGNORE INTO finished_steps (operation_id, key)
             SELECT ?1, value FROM json_each(?2)",
            (id, to_json(&keys)?),
        )?;
        Ok(())
    }

    pub(crate) fn finished_steps(&self, id: i64) -> Result<HashSet<String>> {
        let sql = "SELECT key FROM finished_steps WHERE operation_id = ?1";
        Ok(self.rows(sql, [id], |r| r.get(0))?.into_iter().collect())
    }

    /// Stores how work went on or ended. `report` replaces the earlier one.
    pub fn set_operation(
        &self,
        id: i64,
        state: OperationState,
        report: &impl Serialize,
    ) -> Result<()> {
        self.execute(
            "UPDATE operations SET state = ?2, report = ?3,
               ended_at = iif(?2 = 'running', NULL, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
             WHERE id = ?1",
            (id, state.as_str(), to_json(report)?),
        )?;
        // Only an import that can continue needs them.
        if !matches!(state, OperationState::Running | OperationState::Interrupted) {
            self.execute("DELETE FROM finished_steps WHERE operation_id = ?1", [id])?;
        }
        Ok(())
    }

    pub fn set_reached(&self, id: i64, reached: &Reached) -> Result<()> {
        self.set_meta(&format!("operation {id}"), &to_json(reached)?)
    }

    pub fn reached(&self, id: i64) -> Result<Option<Reached>> {
        let text = self.meta(&format!("operation {id}"))?;
        Ok(text.map(|text| from_json(&text)).transpose()?)
    }

    /// Marks work that was running when the app ended.
    pub(crate) fn interrupt_operations(&self) -> Result<()> {
        self.execute("UPDATE operations SET state = 'interrupted' WHERE state = 'running'", [])?;
        Ok(())
    }

    /// All imports and exports, the newest first, without their plans and reports.
    pub fn operations(&self) -> Result<Vec<Operation>> {
        self.rows(&format!("SELECT {COLUMNS} FROM operations ORDER BY id DESC"), [], operation)
    }

    /// The target of the newest export. Its plan and report hold a line for every file, so they
    /// are not read.
    pub fn last_export_target(&self) -> Result<Option<String>> {
        let found = self.rows(
            "SELECT json_extract(plan, '$.request.target') FROM operations
             WHERE kind = 'export' ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )?;
        Ok(found.into_iter().next().flatten())
    }

    /// The states of the exports begun together with this one: those written before it, itself
    /// and those that go on after it.
    pub(crate) fn states_begun_with(
        &self,
        id: i64,
        earlier: &[i64],
    ) -> Result<Vec<OperationState>> {
        self.rows(
            "SELECT state FROM operations
             WHERE id = ?1 OR id IN (SELECT value FROM json_each(?2))
                OR (id > ?1 AND kind = 'export'
                    AND ?1 IN (SELECT value FROM json_each(plan, '$.earlier')))",
            (id, id_list(earlier)),
            |r| named(r, "state", OperationState::parse),
        )
    }

    /// Whether a later update of this destination came to its end, other than those begun
    /// together with this export.
    pub(crate) fn has_later_update(&self, id: i64, destination: i64) -> Result<bool> {
        let found = self.rows(
            "SELECT 1 FROM operations
             WHERE id > ?1 AND kind = 'export' AND state IN ('done', 'partial')
               AND json_extract(plan, '$.request.update.destination') = ?2
               AND ?1 NOT IN (SELECT value FROM json_each(plan, '$.earlier'))
             LIMIT 1",
            [id, destination],
            |_| Ok(()),
        )?;
        Ok(!found.is_empty())
    }

    /// One import or export with its plan and, once there is one, its report.
    pub fn operation(&self, id: i64) -> Result<(Operation, Value, Option<Value>)> {
        let found = self.rows("SELECT * FROM operations WHERE id = ?1", [id], |r| {
            let report: Option<String> = r.get("report")?;
            Ok((
                operation(r)?,
                from_json(&r.get::<_, String>("plan")?)?,
                report.map(|text| from_json(&text)).transpose()?,
            ))
        })?;
        found.into_iter().next().ok_or_else(|| Error::Invalid(format!("no operation {id}")))
    }
}
