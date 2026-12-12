//! Workflow revisions are local stale-write guards.

use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, DbErr, Statement};
use ticketry_runs::StatusEventRepository;

use super::{field_merge, ApplyPermit};
use crate::{change::Change, classification::Table};

pub(crate) async fn discard_legacy_stamps(db: &impl ConnectionTrait) -> Result<(), DbErr> {
    db.execute_unprepared(
        "DELETE FROM board_sync_field_stamps
         WHERE table_name = 'worktracker_issuetype' AND field = 'workflow_revision'",
    )
    .await?;
    Ok(())
}

pub(super) async fn apply_issue_type(
    permit: &ApplyPermit<'_>,
    events: &StatusEventRepository,
    table: &Table,
    change: &Change,
) -> Result<(), DbErr> {
    let affects_workflow = change
        .fields
        .iter()
        .any(|field| matches!(field.as_str(), "start_state_id" | "is_pathfind"));
    let tx = permit.transaction();
    let previous = if affects_workflow {
        issue_type_policy(tx, &change.row_id).await?
    } else {
        None
    };
    field_merge::apply_fields(permit, events, table, change).await?;
    if let Some(previous) = previous {
        if issue_type_policy(tx, &change.row_id).await? != Some(previous) {
            advance(tx, &change.row_id).await?;
        }
    }
    Ok(())
}

async fn issue_type_policy(
    tx: &DatabaseTransaction,
    issue_type: &str,
) -> Result<Option<(Option<String>, bool)>, DbErr> {
    tx.query_one_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "SELECT start_state_id, is_pathfind FROM worktracker_issuetype WHERE id = ?",
        [issue_type.into()],
    ))
    .await?
    .map(|row| {
        Ok((
            row.try_get("", "start_state_id")?,
            row.try_get("", "is_pathfind")?,
        ))
    })
    .transpose()
}

pub(super) async fn advance(tx: &DatabaseTransaction, issue_type: &str) -> Result<(), DbErr> {
    tx.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "UPDATE worktracker_issuetype SET workflow_revision = workflow_revision + 1 WHERE id = ?",
        [issue_type.into()],
    ))
    .await?;
    Ok(())
}

pub(super) async fn local_revisions(tx: &DatabaseTransaction) -> Result<Vec<(String, i64)>, DbErr> {
    tx.query_all_raw(Statement::from_string(
        DbBackend::Sqlite,
        "SELECT id, workflow_revision FROM worktracker_issuetype",
    ))
    .await?
    .into_iter()
    .map(|row| {
        Ok((
            row.try_get("", "id")?,
            row.try_get("", "workflow_revision")?,
        ))
    })
    .collect()
}

pub(super) async fn advance_replaced_revisions(
    tx: &DatabaseTransaction,
    prior_workflows: Vec<(String, i64)>,
) -> Result<(), DbErr> {
    for (id, revision) in prior_workflows {
        tx.execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE worktracker_issuetype SET workflow_revision = ? + 1 WHERE id = ?",
            [revision.into(), id.into()],
        ))
        .await?;
    }
    Ok(())
}
