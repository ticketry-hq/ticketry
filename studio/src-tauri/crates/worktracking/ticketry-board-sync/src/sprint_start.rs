//! A project keeps its latest sprint start even after that sprint completes.
//! This makes an earlier offline start lose regardless of delivery order.

use std::borrow::Cow;

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};
use ticketry_entities::{SPRINT_ACTIVE, SPRINT_PLANNED};

use crate::{apply::ApplyPermit, change::Change};

const PROJECT: &str = "worktracker_project";
const SPRINT: &str = "worktracker_sprint";
const START_MARKER: &str = "_latest_sprint_start";

pub(crate) fn valid_marker(table: &str, row: &str, field: &str) -> bool {
    table == PROJECT && field == START_MARKER && uuid::Uuid::parse_str(row).is_ok()
}

pub(crate) async fn seed_existing(database: &impl ConnectionTrait) -> Result<(), DbErr> {
    let old_capture = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            format!(
                "SELECT 1 FROM sqlite_schema
                 WHERE name = 'board_sync_{SPRINT}_UPDATE'
                   AND instr(sql, '{START_MARKER}') = 0"
            ),
        ))
        .await?
        .is_some();
    if old_capture {
        // An installed board can still hold starts from before this marker
        // existed. A live sprint also retains its status stamp after compaction.
        let starts = format!(
            "SELECT '{PROJECT}', json_extract(row_json, '$.project_id'), '{START_MARKER}',
                    physical_ms, logical, mac_id
             FROM board_sync_changes
             WHERE table_name = '{SPRINT}' AND present = 1
               AND json_extract(row_json, '$.status') = '{SPRINT_ACTIVE}'
               AND EXISTS (SELECT 1 FROM json_each(fields) WHERE value = 'status')
             UNION ALL
             SELECT '{PROJECT}', sprint.project_id, '{START_MARKER}',
                    stamp.physical_ms, stamp.logical, stamp.mac_id
             FROM {SPRINT} sprint JOIN board_sync_field_stamps stamp
                  ON stamp.table_name = '{SPRINT}' AND stamp.row_id = sprint.id
                 AND stamp.field = 'status'
             WHERE sprint.status = '{SPRINT_ACTIVE}'"
        );
        database.execute_unprepared(&upsert(&starts)).await?;
    }
    Ok(())
}

pub(crate) fn capture_sql(table: &str, record: &str, fields: &str) -> String {
    if table != SPRINT {
        return String::new();
    }
    upsert(&format!(
        "SELECT '{PROJECT}', {record}.project_id, '{START_MARKER}', physical_ms, logical, mac_id
         FROM board_sync_clock WHERE singleton = 1 AND {record}.status = '{SPRINT_ACTIVE}'
           AND EXISTS (SELECT 1 FROM json_each({fields}) WHERE value = 'status')"
    ))
}

#[derive(Default)]
pub(crate) struct Settlement {
    planned: bool,
    pub(crate) displaced: Option<String>,
}

impl Settlement {
    pub(crate) fn row_for_write<'a>(&self, change: &'a Change) -> Cow<'a, Change> {
        if self.planned {
            let mut projected = change.clone();
            projected.row["status"] = SPRINT_PLANNED.into();
            Cow::Owned(projected)
        } else {
            Cow::Borrowed(change)
        }
    }
}

pub(crate) async fn settle(permit: &ApplyPermit<'_>, change: &Change) -> Result<Settlement, DbErr> {
    if change.table_name != SPRINT || change.row["status"] != SPRINT_ACTIVE {
        return Ok(Settlement::default());
    }
    // Update envelopes include the whole row. An active value on an edit
    // without the status field cannot claim the active sprint slot.
    let mut settlement = Settlement {
        planned: true,
        displaced: None,
    };
    if !change.fields.iter().any(|field| field == "status") {
        return Ok(settlement);
    }
    let project = change.row["project_id"]
        .as_str()
        .expect("validated sprint project");
    let transaction = permit.transaction();
    let advanced = transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            upsert(&format!(
                "VALUES ('{PROJECT}', ?, '{START_MARKER}', ?, ?, ?)"
            )),
            [
                project.into(),
                change.physical_ms.into(),
                change.logical.into(),
                change.mac_id.as_str().into(),
            ],
        ))
        .await?
        .rows_affected()
        != 0;
    if advanced {
        settlement.planned = false;
        settlement.displaced = transaction
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                format!(
                    "UPDATE {SPRINT} SET status = ? WHERE project_id = ? AND status = ?
                     AND id <> ? RETURNING id"
                ),
                [
                    SPRINT_PLANNED.into(),
                    project.into(),
                    SPRINT_ACTIVE.into(),
                    change.row_id.as_str().into(),
                ],
            ))
            .await?
            .map(|row| row.try_get("", "id"))
            .transpose()?;
    }
    Ok(settlement)
}

fn upsert(source: &str) -> String {
    format!(
        "INSERT INTO board_sync_field_stamps(table_name, row_id, field, physical_ms, logical, mac_id)
         {source}
         ON CONFLICT(table_name, row_id, field) DO UPDATE SET
             physical_ms = excluded.physical_ms, logical = excluded.logical, mac_id = excluded.mac_id
         WHERE (excluded.physical_ms, excluded.logical, excluded.mac_id) > (physical_ms, logical, mac_id);"
    )
}
