//! Applied creation receipts are durable provenance for indexed worktrees.
//! Keep them as long as the corresponding Worktree ID can be read or removed.

use sea_orm::{
    ColumnTrait, ConnectionTrait, DbBackend, DbErr, EntityTrait, QueryFilter, QuerySelect,
    Statement,
};
use serde_json::Value;
use ticketry_entities::{operation, worktree};

use crate::WorkspaceOperationKind;

use super::create::identity::resource_key;

/// Decode the creation receipt for its exact Worktree ID.
pub(crate) fn receipt_origin(result: &Value) -> Option<(&str, &'static str)> {
    let id = result.get("worktreeId")?.as_str()?;
    let provenance = match (
        result.get("origin").and_then(Value::as_str),
        result.get("adopted").and_then(Value::as_bool),
    ) {
        (Some("t3"), Some(true)) => "t3",
        (_, Some(false)) => "ticketry",
        _ => return None,
    };
    Some((id, provenance))
}

pub(crate) async fn adopted_from_t3(
    database: &impl ConnectionTrait,
    row: &worktree::Model,
) -> Result<bool, DbErr> {
    let receipts = operation::Entity::find()
        .filter(operation::Column::Kind.eq(WorkspaceOperationKind::WorktreeCreate.code()))
        .filter(operation::Column::ResourceKey.eq(resource_key(&row.task_id)))
        .filter(operation::Column::State.eq("applied"))
        .select_only()
        .column(operation::Column::ResultSummary)
        .into_tuple::<Option<String>>()
        .all(database)
        .await?;
    for receipt in receipts {
        let result: Value = receipt
            .and_then(|receipt| serde_json::from_str(&receipt).ok())
            .ok_or_else(|| DbErr::Custom("A worktree receipt could not be read.".to_owned()))?;
        if receipt_origin(&result) == Some((row.id.as_str(), "t3")) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Status can read a legacy index before the journal is installed.
pub(super) async fn journal_installed(database: &impl ConnectionTrait) -> Result<bool, DbErr> {
    Ok(database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='workspace_operations'",
        ))
        .await?
        .is_some())
}
