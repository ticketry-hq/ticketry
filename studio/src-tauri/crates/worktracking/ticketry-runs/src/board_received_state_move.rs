//! The moment this Mac received another Mac's state move (CDN-3688, H11).
//!
//! Transition occurrences stay on the Mac that made a move, and a close then
//! reopen made while this Mac was away leaves only the reopened state behind.
//! Applying each received `state_id` change records the authored destination
//! group and this Mac's receipt time, so the closed-ticket pass can end the runs
//! this Mac owned when it received a close. Both times come from this Mac's
//! clock, and a run started after the receipt is never ended by it. The rows
//! are local; nothing here is board data.

use sea_orm::{ConnectionTrait, DbBackend, DbErr, FromQueryResult, Statement};

pub const MIGRATION_ID: &str = "20261211-0091-board-received-state-moves";

const TABLE: &str = "board_received_state_moves";

/// One received move, keyed by the change that carried it.
#[derive(Clone, Debug, Eq, PartialEq, FromQueryResult)]
pub struct BoardReceivedStateMove {
    pub change_id: String,
    pub issue_id: String,
    pub state_id: String,
    pub received_at: String,
}

pub async fn install(database: &impl ConnectionTrait) -> Result<(), DbErr> {
    database
        .execute_unprepared(
            "CREATE TABLE IF NOT EXISTS board_received_state_moves (
                change_id TEXT NOT NULL PRIMARY KEY,
                issue_id TEXT NOT NULL,
                state_id TEXT NOT NULL,
                author_mac_id TEXT NOT NULL,
                received_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS board_received_state_moves_issue
                ON board_received_state_moves(issue_id);",
        )
        .await?;
    // Earlier candidate databases already have the table. Their existing
    // receipts retain a null group just like changes from older journals.
    if database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM pragma_table_info('board_received_state_moves') WHERE name = 'destination_group'",
        ))
        .await?
        .is_none()
    {
        database
            .execute_unprepared(
                "ALTER TABLE board_received_state_moves ADD COLUMN destination_group TEXT",
            )
            .await?;
    }
    Ok(())
}

/// Record a received move once, inside the apply transaction. A replayed
/// change keeps its first receipt. Before the migration has run there is
/// nothing to record into.
pub async fn record_in(
    transaction: &impl ConnectionTrait,
    change_id: &str,
    issue_id: &str,
    state_id: &str,
    destination_group: Option<&str>,
    author_mac_id: &str,
) -> Result<(), DbErr> {
    if !installed(transaction).await? {
        return Ok(());
    }
    let received_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, true);
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT OR IGNORE INTO board_received_state_moves
                (change_id, issue_id, state_id, author_mac_id, received_at, destination_group)
             VALUES (?, ?, ?, ?, ?, ?)",
            [
                change_id.into(),
                issue_id.into(),
                state_id.into(),
                author_mac_id.into(),
                received_at.into(),
                destination_group.into(),
            ],
        ))
        .await?;
    Ok(())
}

/// Received moves into any of `groups` for these ticket identities.
pub async fn received_into_groups(
    database: &impl ConnectionTrait,
    issue_ids: &[String],
    groups: &[&str],
) -> Result<Vec<BoardReceivedStateMove>, DbErr> {
    if issue_ids.is_empty() || groups.is_empty() || !installed(database).await? {
        return Ok(Vec::new());
    }
    let issues = placeholders(issue_ids.len());
    let group_marks = placeholders(groups.len());
    let values = issue_ids
        .iter()
        .map(|id| id.clone().into())
        .chain(groups.iter().map(|group| (*group).into()))
        .collect::<Vec<sea_orm::Value>>();
    BoardReceivedStateMove::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        format!(
            "SELECT moved.change_id, moved.issue_id, moved.state_id, moved.received_at
             FROM board_received_state_moves moved
             LEFT JOIN worktracker_state state ON moved.destination_group IS NULL AND state.id = moved.state_id
             WHERE moved.issue_id IN ({issues})
               AND COALESCE(moved.destination_group, state.\"group\") IN ({group_marks})"
        ),
        values,
    ))
    .all(database)
    .await
}

/// Forget received moves that can no longer end a run: every run they could
/// have ended has ended, or they lead to a known state outside `groups`.
/// A legacy move whose state has not arrived yet is kept until it can be judged.
pub async fn prune(database: &impl ConnectionTrait, groups: &[&str]) -> Result<(), DbErr> {
    if groups.is_empty() || !installed(database).await? {
        return Ok(());
    }
    let group_marks = placeholders(groups.len());
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            format!(
                "DELETE FROM board_received_state_moves
                 WHERE COALESCE(destination_group, (
                     SELECT state.\"group\" FROM worktracker_state state
                     WHERE state.id = board_received_state_moves.state_id
                 )) NOT IN ({group_marks})
                 OR NOT EXISTS (
                     SELECT 1 FROM agent_runs run
                     WHERE run.ended_at IS NULL AND run.scope = 'task'
                       AND replace(run.issue_id, '-', '') = board_received_state_moves.issue_id
                 )"
            ),
            groups.iter().map(|group| (*group).into()),
        ))
        .await?;
    Ok(())
}

async fn installed(database: &impl ConnectionTrait) -> Result<bool, DbErr> {
    Ok(database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?",
            [TABLE.into()],
        ))
        .await?
        .is_some())
}

fn placeholders(count: usize) -> String {
    vec!["?"; count].join(", ")
}

#[cfg(test)]
#[path = "board_received_state_move_tests.rs"]
mod tests;
