//! The `agent_runs` and `automation_attempts` columns this build reads, and
//! the additive reconciliation that brings an older store up to that shape.

use std::collections::BTreeSet;

use sea_orm::ConnectionTrait;

use super::super::RunsPersistenceError;
use super::{columns, storage};

pub const AGENT_RUN_COLUMNS: &[&str] = &[
    "id",
    "issue_id",
    "ticket_seq",
    "agent",
    "status",
    "started_at",
    "ended_at",
    "exit_code",
    "error",
    "cwd",
    "provider_session_id",
    "lifecycle_state",
    "lifecycle_updated_at",
    "design_dir",
    "resumed_from",
    "scope",
    "launch_state",
    "launch_model",
    "initial_prompt",
    "launch_reasoning",
    "launch_unattended",
    "attention_reason",
    "conversation_title",
    "stage_skill_availability",
    "host",
    "t3_environment_id",
    "t3_thread_id",
    "t3_watch_ordinal",
    "t3_watch_sequence",
    "t3_outside_activity_at",
    "mcp_handshake_at",
    "mcp_handshake_cwd",
    "t3_first_turn_pending_at",
    "closed_at",
    "workflow_chat",
];

/// Additive `agent_runs` columns. The definitions are the exact text both
/// the rebuild DDL and `ALTER TABLE … ADD COLUMN` use, so a fresh store and an
/// upgraded store have one column shape.
pub(crate) const AGENT_RUN_RECONCILED_COLUMNS: &[(&str, &str)] = &[
    ("attention_reason", "text NULL"),
    ("conversation_title", "text NULL"),
    ("stage_skill_availability", "text NULL"),
    ("host", "varchar(16) NOT NULL DEFAULT 'terminal'"),
    ("t3_environment_id", "varchar(64) NULL"),
    ("t3_thread_id", "varchar(64) NULL"),
    ("t3_watch_ordinal", "integer NULL"),
    ("t3_watch_sequence", "integer NULL"),
    ("t3_outside_activity_at", "varchar NULL"),
    // A run's first authenticated MCP handshake and the bridge's folder
    // (`mcp_handshake.rs`). Internal: written and read by raw SQL only, never
    // part of the generated entity or the GraphQL contract.
    ("mcp_handshake_at", "varchar NULL"),
    ("mcp_handshake_cwd", "text NULL"),
    // Set when a ticket chat's first turn ended before its agent reached
    // Ticketry; while set the chat host re-checks on each poll
    // (`ticketry-chat-host` `first_turn_check.rs`). Internal: raw SQL only.
    ("t3_first_turn_pending_at", "varchar NULL"),
    // Set when a person closed a chat-hosted run: it leaves the
    // Conversations list and the ticket's Chat tab. Only `t3_thread` runs
    // carry it; outside activity in T3 Code clears it (CDN-3622).
    ("closed_at", "varchar NULL"),
    ("workflow_chat", "bool NOT NULL DEFAULT 0"),
];

/// How a copy or digest of `agent_runs` reads a column an older store may
/// lack. A store from before the chat host has only terminal runs, so an
/// absent `host` reads `'terminal'`, exactly what the reconciled column holds.
pub(crate) fn agent_run_source_expression(column: &str, installed: &BTreeSet<String>) -> String {
    if installed.contains(column) {
        format!("\"{column}\"")
    } else if column == "launch_model" && installed.contains("model") {
        "\"model\"".to_owned()
    } else if column == "launch_reasoning" && installed.contains("reasoning") {
        "\"reasoning\"".to_owned()
    } else if column == "launch_unattended" {
        "0".to_owned()
    } else if column == "workflow_chat" && installed.contains("scope") {
        "CASE WHEN scope = 'task' THEN 1 ELSE 0 END".to_owned()
    } else if column == "workflow_chat" {
        "0".to_owned()
    } else if column == "host" {
        "'terminal'".to_owned()
    } else {
        "NULL".to_owned()
    }
}

pub(crate) async fn reconcile_agent_run_columns(
    database: &impl ConnectionTrait,
) -> Result<(), RunsPersistenceError> {
    let installed = columns(database, "agent_runs").await?;
    if installed.is_empty() {
        return Ok(());
    }
    for (column, definition) in AGENT_RUN_RECONCILED_COLUMNS {
        if !installed.contains(*column) {
            database
                .execute_unprepared(&format!(
                    "ALTER TABLE agent_runs ADD COLUMN {column} {definition};"
                ))
                .await
                .map_err(storage)?;
        }
    }
    if !installed.contains("workflow_chat") && installed.contains("scope") {
        database
            .execute_unprepared("UPDATE agent_runs SET workflow_chat = 1 WHERE scope = 'task'")
            .await
            .map_err(storage)?;
    }
    super::super::run_host_reconciliation::reconcile(database).await
}

pub const ATTEMPT_BASE_COLUMNS: &[&str] = &[
    "id",
    "transition_id",
    "issue_id",
    "from_state_id",
    "to_state_id",
    "workflow_revision",
    "status",
    "agent",
    "agent_run_id",
    "error",
    "retry_of_id",
    "root_attempt_id",
    "created_at",
    "updated_at",
];

/// Columns this application adds to the adopted `automation_attempts` table
/// after the Django bridge has run. They are nullable and carry no history, so
/// they are reconciled additively on every adopted store rather than defining a
/// new ownership generation: an older database simply gains the column, and a
/// database that already has it is left alone.
pub(crate) const ATTEMPT_RECONCILED_COLUMNS: &[(&str, &str)] =
    &[("delivery_mode", "varchar(16) NULL")];

/// Bring an adopted `automation_attempts` table up to the column shape this
/// build reads. Safe to call on every startup and inside an adoption
/// transaction: it only adds columns that are missing.
pub(crate) async fn reconcile_attempt_columns(
    database: &impl ConnectionTrait,
) -> Result<(), RunsPersistenceError> {
    let installed = columns(database, "automation_attempts").await?;
    // A store that never provisioned the table has nothing to reconcile. It
    // will be created with the current column shape when it does arrive, so
    // reconciliation stays a no-op rather than a failed ALTER.
    if installed.is_empty() {
        return Ok(());
    }
    for (column, definition) in ATTEMPT_RECONCILED_COLUMNS {
        if installed.contains(*column) {
            continue;
        }
        database
            .execute_unprepared(&format!(
                "ALTER TABLE automation_attempts ADD COLUMN {column} {definition};"
            ))
            .await
            .map_err(storage)?;
    }
    Ok(())
}
