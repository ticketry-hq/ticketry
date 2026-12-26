//! The `conversationTitle` patch of `update_agent_run`: a person names a live
//! Conversation.
//!
//! The name and an `agent_run.terminal_activity` frame (`type: "renamed"`)
//! are written in one transaction, so every page watching the status stream
//! learns that the title is worth reading again, whichever page saved it. The
//! frame carries the run's holding and no title: the title stays with
//! `instant_run_tickets`. A refused rename writes nothing and streams nothing.

use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseConnection, DatabaseTransaction, EntityTrait,
    IntoActiveModel, QueryFilter, Set, SqliteTransactionMode, TransactionOptions, TransactionTrait,
};
use seaography::async_graphql::{Error, Result};
use serde_json::json;
use ticketry_entities::{agent_run, launch_material};
use ticketry_runs::{run_holding_in, NewStatusEvent, RunsPersistenceError, RunsServices};

use super::update::typed;

pub(super) async fn rename_conversation(
    database: &DatabaseConnection,
    id: &str,
    title: &str,
) -> Result<agent_run::Model> {
    let title = title.trim();
    if title.is_empty() {
        return Err(typed(
            "conversation_title_invalid",
            "Enter a conversation name.",
        ));
    }
    let transaction = database
        .begin_with_options(TransactionOptions {
            sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
            ..TransactionOptions::default()
        })
        .await
        .map_err(storage)?;
    let Some((material, Some(run))) = launch_material::Entity::find()
        .find_also_related(agent_run::Entity)
        .filter(launch_material::Column::AgentRunId.eq(id))
        .filter(launch_material::Column::Scope.eq("instant"))
        .filter(launch_material::Column::DocRelPath.is_null())
        .filter(agent_run::Column::Scope.eq("instant"))
        .filter(agent_run::Column::EndedAt.is_null())
        .one(&transaction)
        .await
        .map_err(storage)?
    else {
        return Err(ineligible());
    };
    if material.issue_id != run.issue_id
        || material.project_id.trim().is_empty()
        || material.module_id.trim().is_empty()
    {
        return Err(ineligible());
    }
    // IntoActiveModel leaves existing columns Unchanged: the title is the only
    // Set field. Provider, lifecycle and durable terminal identities stay owned
    // by their existing writers.
    let mut patch = run.into_active_model();
    patch.conversation_title = Set(Some(title.to_owned()));
    let run = patch.update(&transaction).await.map_err(storage)?;
    let runs = RunsServices::new(database.clone());
    append_renamed_frame(&transaction, &runs, &run, &material.project_id)
        .await
        .map_err(storage)?;
    transaction.commit().await.map_err(storage)?;
    runs.lifecycle().events().wake_committed();
    Ok(run)
}

/// A run whose module is gone has no holding and no page showing it, and
/// appends nothing.
async fn append_renamed_frame(
    transaction: &DatabaseTransaction,
    runs: &RunsServices,
    run: &agent_run::Model,
    project_id: &str,
) -> std::result::Result<(), RunsPersistenceError> {
    let at = chrono::Utc::now().to_rfc3339();
    let Some(holding) = run_holding_in(transaction, &run.id, &at).await? else {
        return Ok(());
    };
    let payload = json!({"type": "renamed", "at": at, "run": holding});
    let event_id = uuid::Uuid::new_v4().simple().to_string();
    runs.lifecycle()
        .events()
        .append(
            transaction,
            NewStatusEvent {
                event_id: &event_id,
                project_id,
                event_kind: "agent_run.terminal_activity",
                payload_version: 1,
                subject_kind: "agent_run",
                subject_id: &run.id,
                agent_run_id: Some(&run.id),
                automation_attempt_id: None,
                work_item_id: Some(&run.issue_id),
                payload: &payload,
            },
        )
        .await?;
    Ok(())
}

fn ineligible() -> Error {
    typed(
        "conversation_title_ineligible",
        "This Instant conversation cannot be renamed.",
    )
}

fn storage(_: impl std::fmt::Display) -> Error {
    typed(
        "conversation_title_write_failed",
        "The conversation name could not be saved.",
    )
}

#[cfg(test)]
#[path = "rename_tests.rs"]
mod tests;
