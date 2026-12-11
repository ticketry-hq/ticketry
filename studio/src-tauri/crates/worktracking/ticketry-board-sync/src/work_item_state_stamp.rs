//! The board-wide observation of one WorkItem state field.

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct WorkItemStateStamp {
    physical_ms: i64,
    logical: i64,
    mac_id: String,
}

/// Read the state field's winning stamp, even when a replica's derived
/// WorkItem revision differs. A ticket in the pre-sharing baseline may
/// have no stamp until its state first changes after capture is installed.
pub async fn work_item_state_stamp(
    database: &impl ConnectionTrait,
    work_item_id: &str,
) -> Result<Option<WorkItemStateStamp>, DbErr> {
    let uuid = Uuid::parse_str(work_item_id)
        .map_err(|_| DbErr::Custom("invalid WorkItem identity".into()))?;
    let installed = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='board_sync_field_stamps'",
        ))
        .await?
        .is_some();
    if !installed {
        return Ok(None);
    }
    database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT physical_ms, logical, mac_id FROM board_sync_field_stamps
             WHERE table_name = 'worktracker_issue' AND row_id = ? AND field = 'state_id'",
            [uuid.simple().to_string().into()],
        ))
        .await?
        .map(|row| {
            Ok(WorkItemStateStamp {
                physical_ms: row.try_get("", "physical_ms")?,
                logical: row.try_get("", "logical")?,
                mac_id: row.try_get("", "mac_id")?,
            })
        })
        .transpose()
}
