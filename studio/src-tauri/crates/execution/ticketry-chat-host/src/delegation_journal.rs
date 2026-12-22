//! Reads and writes `t3_delegations` (DDL in `ticketry-runs`).
//!
//! A reservation is one IMMEDIATE transaction: it answers an earlier row of
//! the same parent run and request id, or refuses a subtask that already has
//! a live run or an unresolved delegation, or writes the new row with every
//! id the delegation will use. Nothing here holds a transaction across a
//! call to T3.

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DbBackend, DbErr, QueryResult, SqliteTransactionMode,
    Statement, TransactionOptions, TransactionTrait,
};
use serde_json::Value;
use ticketry_runs::work_item_id_forms;

/// Where a delegation stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JournalState {
    /// Written before the first send; the command may never have reached T3.
    Reserved,
    /// T3 accepted the command.
    Dispatched,
    /// The child thread was verified and its run bound.
    Bound,
    /// T3 refused the command.
    Rejected,
    /// The child contradicted the request, or could not be bound.
    Failed,
}

impl JournalState {
    fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "reserved" => Self::Reserved,
            "dispatched" => Self::Dispatched,
            "bound" => Self::Bound,
            "rejected" => Self::Rejected,
            "failed" => Self::Failed,
            _ => return None,
        })
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Reserved => "reserved",
            Self::Dispatched => "dispatched",
            Self::Bound => "bound",
            Self::Rejected => "rejected",
            Self::Failed => "failed",
        }
    }
}

/// One delegation row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DelegationRow {
    pub(crate) command_id: String,
    pub(crate) parent_agent_run_id: String,
    pub(crate) client_request_id: String,
    pub(crate) input_digest: String,
    pub(crate) target_issue_id: String,
    pub(crate) child_agent_run_id: String,
    pub(crate) child_effect_id: String,
    pub(crate) environment_id: String,
    pub(crate) parent_thread_id: String,
    pub(crate) parent_t3_run_id: String,
    pub(crate) parent_node_id: String,
    pub(crate) payload: Value,
    pub(crate) state: JournalState,
    pub(crate) delegated_task_id: Option<String>,
    pub(crate) child_thread_id: Option<String>,
    pub(crate) error: Option<String>,
}

const COLUMNS: &str = "command_id, parent_agent_run_id, client_request_id, input_digest,
    target_issue_id, child_agent_run_id, child_effect_id, environment_id, parent_thread_id,
    parent_t3_run_id, parent_node_id, payload, state, delegated_task_id, child_thread_id, error";

fn decode(row: &QueryResult) -> Result<DelegationRow, DbErr> {
    let text = |name: &str| row.try_get::<String>("", name);
    let optional = |name: &str| row.try_get::<Option<String>>("", name);
    let state = text("state")?;
    Ok(DelegationRow {
        command_id: text("command_id")?,
        parent_agent_run_id: text("parent_agent_run_id")?,
        client_request_id: text("client_request_id")?,
        input_digest: text("input_digest")?,
        target_issue_id: text("target_issue_id")?,
        child_agent_run_id: text("child_agent_run_id")?,
        child_effect_id: text("child_effect_id")?,
        environment_id: text("environment_id")?,
        parent_thread_id: text("parent_thread_id")?,
        parent_t3_run_id: text("parent_t3_run_id")?,
        parent_node_id: text("parent_node_id")?,
        payload: serde_json::from_str(&text("payload")?)
            .map_err(|error| DbErr::Custom(error.to_string()))?,
        state: JournalState::parse(&state)
            .ok_or_else(|| DbErr::Custom(format!("unknown delegation state {state}")))?,
        delegated_task_id: optional("delegated_task_id")?,
        child_thread_id: optional("child_thread_id")?,
        error: optional("error")?,
    })
}

fn statement(sql: &str, values: Vec<sea_orm::Value>) -> Statement {
    Statement::from_sql_and_values(DbBackend::Sqlite, sql, values)
}

/// The row of `parent_agent_run_id`'s request `client_request_id`.
pub(crate) async fn by_request(
    database: &impl ConnectionTrait,
    parent_agent_run_id: &str,
    client_request_id: &str,
) -> Result<Option<DelegationRow>, DbErr> {
    database
        .query_one_raw(statement(
            &format!(
                "SELECT {COLUMNS} FROM t3_delegations
                 WHERE parent_agent_run_id = ? AND client_request_id = ?"
            ),
            vec![parent_agent_run_id.into(), client_request_id.into()],
        ))
        .await?
        .map(|row| decode(&row))
        .transpose()
}

/// What a reservation found.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Reservation {
    /// The row was written now.
    Reserved(DelegationRow),
    /// The same parent run already sent this request id.
    Existing(DelegationRow),
    /// The subtask has a live run, or an unresolved delegation of its own.
    TargetBusy,
}

/// Reserves `row.target_issue_id` for `row`, in one IMMEDIATE transaction.
pub(crate) async fn reserve(
    database: &DatabaseConnection,
    row: &DelegationRow,
) -> Result<Reservation, DbErr> {
    let transaction = database
        .begin_with_options(TransactionOptions {
            sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
            ..TransactionOptions::default()
        })
        .await?;
    if let Some(existing) =
        by_request(&transaction, &row.parent_agent_run_id, &row.client_request_id).await?
    {
        transaction.commit().await?;
        return Ok(Reservation::Existing(existing));
    }
    if target_busy(&transaction, &row.target_issue_id, None).await? {
        transaction.commit().await?;
        return Ok(Reservation::TargetBusy);
    }
    let now = ticketry_runs::format_timestamp(chrono::Utc::now());
    transaction
        .execute_raw(statement(
            "INSERT INTO t3_delegations
             (command_id, parent_agent_run_id, client_request_id, input_digest, target_issue_id,
              child_agent_run_id, child_effect_id, environment_id, parent_thread_id,
              parent_t3_run_id, parent_node_id, payload, state, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'reserved', ?, ?)",
            vec![
                row.command_id.clone().into(),
                row.parent_agent_run_id.clone().into(),
                row.client_request_id.clone().into(),
                row.input_digest.clone().into(),
                row.target_issue_id.clone().into(),
                row.child_agent_run_id.clone().into(),
                row.child_effect_id.clone().into(),
                row.environment_id.clone().into(),
                row.parent_thread_id.clone().into(),
                row.parent_t3_run_id.clone().into(),
                row.parent_node_id.clone().into(),
                row.payload.to_string().into(),
                now.clone().into(),
                now.into(),
            ],
        ))
        .await?;
    transaction.commit().await?;
    Ok(Reservation::Reserved(DelegationRow {
        state: JournalState::Reserved,
        ..row.clone()
    }))
}

/// True when `target` has a live run other than `except`, or a reserved or
/// dispatched delegation other than the one whose child run is `except`.
pub(crate) async fn target_busy(
    connection: &impl ConnectionTrait,
    target: &str,
    except: Option<&str>,
) -> Result<bool, DbErr> {
    let [hyphenated, simple] = work_item_id_forms(target);
    let except = except.unwrap_or("").to_owned();
    let busy = connection
        .query_one_raw(statement(
            "SELECT 1 FROM agent_runs
             WHERE issue_id IN (?, ?) AND ended_at IS NULL AND id <> ?
             UNION ALL
             SELECT 1 FROM t3_delegations
             WHERE target_issue_id IN (?, ?) AND state IN ('reserved', 'dispatched')
               AND child_agent_run_id <> ?
             LIMIT 1",
            vec![
                hyphenated.clone().into(),
                simple.clone().into(),
                except.clone().into(),
                hyphenated.into(),
                simple.into(),
                except.into(),
            ],
        ))
        .await?;
    Ok(busy.is_some())
}

/// Moves a reserved or dispatched row to `state`, keeping what is known.
pub(crate) async fn advance(
    connection: &impl ConnectionTrait,
    command_id: &str,
    state: JournalState,
    delegated_task_id: Option<&str>,
    child_thread_id: Option<&str>,
    error: Option<&str>,
) -> Result<bool, DbErr> {
    let changed = connection
        .execute_raw(statement(
            "UPDATE t3_delegations
             SET state = ?, delegated_task_id = COALESCE(?, delegated_task_id),
                 child_thread_id = COALESCE(?, child_thread_id), error = ?, updated_at = ?
             WHERE command_id = ? AND state IN ('reserved', 'dispatched')",
            vec![
                state.as_str().into(),
                delegated_task_id.map(str::to_owned).into(),
                child_thread_id.map(str::to_owned).into(),
                error.map(str::to_owned).into(),
                ticketry_runs::format_timestamp(chrono::Utc::now()).into(),
                command_id.into(),
            ],
        ))
        .await?
        .rows_affected();
    Ok(changed == 1)
}

/// Records the reply's sequence; a sequence is never an identity.
pub(crate) async fn record_sequence(
    database: &DatabaseConnection,
    command_id: &str,
    sequence: Option<i64>,
) -> Result<(), DbErr> {
    database
        .execute_raw(statement(
            "UPDATE t3_delegations SET sequence = COALESCE(?, sequence) WHERE command_id = ?",
            vec![sequence.into(), command_id.into()],
        ))
        .await?;
    Ok(())
}

#[cfg(test)]
#[path = "delegation_journal_tests.rs"]
mod tests;
