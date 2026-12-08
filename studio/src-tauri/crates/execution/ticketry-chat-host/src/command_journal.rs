//! The ledger of every T3 command Ticketry sends, written before the first send.
//!
//! A command is `pending` until T3 answers: `accepted` when it applied the
//! command, `rejected` when it refused it. A rejected command never returns to
//! pending; trying again means a new launch with new ids. A lost reply leaves
//! the command pending, and recovery resolves it by reading the thread rather
//! than by minting anything. The tables belong to the chat-journal
//! installation step (`ticketry_runs::install_chat_journal_schema`).

use sea_orm::{ConnectionTrait, DbBackend, DbErr, QueryResult, Statement, Value};
use sha2::{Digest, Sha256};

/// The commands Ticketry journals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CommandKind {
    LaunchThread,
    DispatchMessage,
    InterruptRun,
}

impl CommandKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::LaunchThread => "launch_thread",
            Self::DispatchMessage => "dispatch_message",
            Self::InterruptRun => "interrupt_run",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "launch_thread" => Some(Self::LaunchThread),
            "dispatch_message" => Some(Self::DispatchMessage),
            "interrupt_run" => Some(Self::InterruptRun),
            _ => None,
        }
    }
}

/// One journal row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct JournaledCommand {
    pub(crate) command_id: String,
    pub(crate) agent_run_id: String,
    pub(crate) kind: CommandKind,
    pub(crate) thread_id: String,
    pub(crate) message_id: Option<String>,
    pub(crate) payload_digest: String,
    /// The whole command payload, kept for follow-ups so a resend is exact.
    pub(crate) payload: Option<String>,
    pub(crate) state: String,
    /// 0 for every command but a ticket launch's: 1 for its `thread.create`,
    /// 2 for its first `message.dispatch`. Those two are never replayed as
    /// follow-ups; ticket launch recovery owns them.
    pub(crate) launch_step: i64,
}

/// The sha256 of `parts`, each terminated by a NUL, as lowercase hex.
pub(crate) fn digest(parts: &[&str]) -> String {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update(part.as_bytes());
        hash.update([0]);
    }
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn statement(sql: &str, values: Vec<Value>) -> Statement {
    Statement::from_sql_and_values(DbBackend::Sqlite, sql, values)
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn row(result: &QueryResult) -> Result<Option<JournaledCommand>, DbErr> {
    let kind: String = result.try_get("", "kind")?;
    let Some(kind) = CommandKind::parse(&kind) else {
        return Ok(None);
    };
    Ok(Some(JournaledCommand {
        command_id: result.try_get("", "command_id")?,
        agent_run_id: result.try_get("", "agent_run_id")?,
        kind,
        thread_id: result.try_get("", "thread_id")?,
        message_id: result.try_get("", "message_id")?,
        payload_digest: result.try_get("", "payload_digest")?,
        payload: result.try_get("", "payload")?,
        state: result.try_get("", "state")?,
        launch_step: result.try_get("", "launch_step")?,
    }))
}

const COLUMNS: &str = "command_id, agent_run_id, kind, thread_id, message_id, payload_digest, \
     payload, state, launch_step";

/// One End cleanup still owed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CleanupRow {
    pub(crate) agent_run_id: String,
    pub(crate) state: String,
    pub(crate) attempts: i64,
    /// RFC 3339 once tried; the end transaction's own stamp before.
    pub(crate) updated_at: String,
}

/// Live polls retry a cleanup after `base`, `2·base`, `4·base`; after that
/// only the slow tick does.
pub(crate) const LIVE_CLEANUP_RETRIES: i64 = 3;

impl CleanupRow {
    /// Whether a live poll at `now` should try this cleanup: an untried one
    /// at once, a tried one after its backoff, never past the live retries.
    pub(crate) fn due_on_live_poll(
        &self,
        now: chrono::DateTime<chrono::Utc>,
        base: std::time::Duration,
    ) -> bool {
        if self.attempts == 0 {
            return true;
        }
        if self.attempts > LIVE_CLEANUP_RETRIES {
            return false;
        }
        let Some(tried) = crate::lifecycle_mapping::stored_time(&self.updated_at) else {
            return true;
        };
        let wait = base.saturating_mul(1 << (self.attempts - 1));
        chrono::Duration::from_std(wait).is_ok_and(|wait| now >= tried + wait)
    }
}

/// Ledger operations over `t3_thread_commands` and `t3_cleanup_journal`.
pub(crate) struct CommandJournal;

impl CommandJournal {
    /// Records a pending command on `connection`, which is the launch
    /// transaction for a launch and the database for a follow-up.
    pub(crate) async fn record_in<C: ConnectionTrait>(
        connection: &C,
        command: &JournaledCommand,
    ) -> Result<(), DbErr> {
        connection
            .execute_raw(statement(
                "INSERT INTO t3_thread_commands
                 (command_id, agent_run_id, kind, thread_id, message_id, payload_digest,
                  payload, state, created_at, launch_step)
                 VALUES (?, ?, ?, ?, ?, ?, ?, 'pending', ?, ?)",
                vec![
                    command.command_id.clone().into(),
                    command.agent_run_id.clone().into(),
                    command.kind.as_str().into(),
                    command.thread_id.clone().into(),
                    command.message_id.clone().into(),
                    command.payload_digest.clone().into(),
                    command.payload.clone().into(),
                    now().into(),
                    command.launch_step.into(),
                ],
            ))
            .await?;
        Ok(())
    }

    /// Settles a pending command as accepted. False when it was not pending.
    pub(crate) async fn mark_accepted<C: ConnectionTrait>(
        connection: &C,
        command_id: &str,
        sequence: Option<i64>,
    ) -> Result<bool, DbErr> {
        let result = connection
            .execute_raw(statement(
                "UPDATE t3_thread_commands SET state = 'accepted', sequence = ?, settled_at = ?
                 WHERE command_id = ? AND state = 'pending'",
                vec![sequence.into(), now().into(), command_id.into()],
            ))
            .await?;
        Ok(result.rows_affected() == 1)
    }

    /// Settles a pending command as rejected. False when it was not pending.
    pub(crate) async fn mark_rejected<C: ConnectionTrait>(
        connection: &C,
        command_id: &str,
        error: &str,
    ) -> Result<bool, DbErr> {
        let result = connection
            .execute_raw(statement(
                "UPDATE t3_thread_commands SET state = 'rejected', error = ?, settled_at = ?
                 WHERE command_id = ? AND state = 'pending'",
                vec![error.into(), now().into(), command_id.into()],
            ))
            .await?;
        Ok(result.rows_affected() == 1)
    }

    /// The run's commands still waiting for an answer, oldest first.
    pub(crate) async fn pending_for_run<C: ConnectionTrait>(
        connection: &C,
        agent_run_id: &str,
    ) -> Result<Vec<JournaledCommand>, DbErr> {
        let rows = connection
            .query_all_raw(statement(
                &format!(
                    "SELECT {COLUMNS} FROM t3_thread_commands
                     WHERE agent_run_id = ? AND state = 'pending'
                     ORDER BY created_at, rowid"
                ),
                vec![agent_run_id.into()],
            ))
            .await?;
        let mut commands = Vec::new();
        for result in &rows {
            commands.extend(row(result)?);
        }
        Ok(commands)
    }

    /// The run's launch command, whatever its state.
    pub(crate) async fn launch_command<C: ConnectionTrait>(
        connection: &C,
        agent_run_id: &str,
    ) -> Result<Option<JournaledCommand>, DbErr> {
        let found = connection
            .query_one_raw(statement(
                &format!(
                    "SELECT {COLUMNS} FROM t3_thread_commands
                     WHERE agent_run_id = ? AND kind = 'launch_thread'
                     ORDER BY created_at, rowid LIMIT 1"
                ),
                vec![agent_run_id.into()],
            ))
            .await?;
        match found {
            Some(result) => row(&result),
            None => Ok(None),
        }
    }

    /// Runs with a follow-up or interrupt still waiting for an answer. A
    /// ticket launch's own rows are not follow-ups.
    pub(crate) async fn runs_with_pending_follow_ups<C: ConnectionTrait>(
        connection: &C,
    ) -> Result<Vec<String>, DbErr> {
        let rows = connection
            .query_all_raw(statement(
                "SELECT DISTINCT agent_run_id FROM t3_thread_commands
                 WHERE state = 'pending' AND kind <> 'launch_thread' AND launch_step = 0",
                Vec::new(),
            ))
            .await?;
        rows.iter()
            .map(|result| result.try_get::<String>("", "agent_run_id"))
            .collect()
    }

    /// Ended chat runs whose T3 work still has to be interrupted, least
    /// recently tried first.
    pub(crate) async fn pending_cleanups<C: ConnectionTrait>(
        connection: &C,
    ) -> Result<Vec<CleanupRow>, DbErr> {
        let rows = connection
            .query_all_raw(statement(
                "SELECT agent_run_id, state, attempts, updated_at FROM t3_cleanup_journal
                 WHERE state IN ('pending', 'interrupted') ORDER BY updated_at",
                Vec::new(),
            ))
            .await?;
        rows.iter()
            .map(|result| {
                Ok(CleanupRow {
                    agent_run_id: result.try_get("", "agent_run_id")?,
                    state: result.try_get("", "state")?,
                    attempts: result.try_get("", "attempts")?,
                    updated_at: result.try_get("", "updated_at")?,
                })
            })
            .collect()
    }

    /// Records one cleanup pass: `confirmed` ends it, `failed` too; any other
    /// state keeps it due. Every pass counts as an attempt.
    pub(crate) async fn mark_cleanup<C: ConnectionTrait>(
        connection: &C,
        agent_run_id: &str,
        state: &str,
        interrupt_command_id: Option<&str>,
    ) -> Result<(), DbErr> {
        connection
            .execute_raw(statement(
                "UPDATE t3_cleanup_journal
                 SET state = ?, attempts = attempts + 1, updated_at = ?,
                     interrupt_command_id = COALESCE(?, interrupt_command_id)
                 WHERE agent_run_id = ?",
                vec![
                    state.into(),
                    now().into(),
                    interrupt_command_id.map(str::to_owned).into(),
                    agent_run_id.into(),
                ],
            ))
            .await?;
        Ok(())
    }

    /// Every message id Ticketry journaled for the run, whatever its state.
    pub(crate) async fn journaled_message_ids<C: ConnectionTrait>(
        connection: &C,
        agent_run_id: &str,
    ) -> Result<Vec<String>, DbErr> {
        let rows = connection
            .query_all_raw(statement(
                "SELECT message_id FROM t3_thread_commands
                 WHERE agent_run_id = ? AND message_id IS NOT NULL",
                vec![agent_run_id.into()],
            ))
            .await?;
        rows.iter()
            .map(|result| result.try_get::<String>("", "message_id"))
            .collect()
    }

    /// The run's cleanup state, if the end transaction journaled one.
    pub(crate) async fn cleanup_state<C: ConnectionTrait>(
        connection: &C,
        agent_run_id: &str,
    ) -> Result<Option<String>, DbErr> {
        connection
            .query_one_raw(statement(
                "SELECT state FROM t3_cleanup_journal WHERE agent_run_id = ?",
                vec![agent_run_id.into()],
            ))
            .await?
            .map(|row| row.try_get("", "state"))
            .transpose()
    }

    /// The cleanup is done: T3 holds no active run for this Agent Run.
    pub(crate) async fn mark_cleanup_done<C: ConnectionTrait>(
        connection: &C,
        agent_run_id: &str,
    ) -> Result<(), DbErr> {
        Self::mark_cleanup(connection, agent_run_id, "confirmed", None).await
    }
}

#[path = "command_journal_launch.rs"]
mod launch;
pub(crate) use launch::{LaunchSteps, PayloadSave};

#[path = "command_journal_keyed.rs"]
mod keyed;
pub(crate) use keyed::KeyedRecord;

#[cfg(test)]
#[path = "command_journal_tests.rs"]
mod tests;
