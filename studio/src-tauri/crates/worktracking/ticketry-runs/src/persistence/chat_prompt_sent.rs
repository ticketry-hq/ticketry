//! Whether a chat run was already given one prompt, read from the chat
//! journal without a chat host (CDN-3634).
//!
//! Every message Ticketry sends to a chat is a `dispatch_message` row of
//! `t3_thread_commands`, journaled with its whole payload before it is sent:
//! a launch's first message (`launch_step = 2`, the run-tools preamble
//! followed by the prompt) and every follow-up (the prompt alone). A row
//! counts while it is pending or accepted; a rejected one never reached the
//! chat. The payload digest cannot answer this, because it hashes fresh
//! command and message ids, so the message text is compared instead.

use chrono::{DateTime, Utc};
use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};

use super::error::RunsPersistenceError;

/// True when `agent_run_id`'s chat was sent a message ending with `prompt`
/// at or after `since` (any time when `None`). A row whose time cannot be
/// read counts, so an unreadable stamp never sends a prompt twice. False
/// when the chat journal is not installed.
pub async fn chat_prompt_sent_since(
    database: &DatabaseConnection,
    agent_run_id: &str,
    since: Option<DateTime<Utc>>,
    prompt: &str,
) -> Result<bool, RunsPersistenceError> {
    let installed = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 't3_thread_commands'",
        ))
        .await?
        .is_some();
    if !installed || prompt.is_empty() {
        return Ok(false);
    }
    let rows = database
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT payload, created_at FROM t3_thread_commands
             WHERE agent_run_id = ? AND kind = 'dispatch_message'
               AND state IN ('pending', 'accepted') AND payload IS NOT NULL",
            [agent_run_id.into()],
        ))
        .await?;
    for row in rows {
        let payload: String = row.try_get("", "payload")?;
        let created_at: String = row.try_get("", "created_at")?;
        if sent_at_or_after(&created_at, since) && carries(&payload, prompt) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn sent_at_or_after(created_at: &str, since: Option<DateTime<Utc>>) -> bool {
    let Some(since) = since else {
        return true;
    };
    DateTime::parse_from_rfc3339(created_at)
        .map(|sent| sent.with_timezone(&Utc) >= since)
        .unwrap_or(true)
}

/// Whether a `message.dispatch` payload's text is `prompt`, or ends with it
/// (a launch's first message puts the run-tools preamble in front).
fn carries(payload: &str, prompt: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(payload)
        .ok()
        .and_then(|value| {
            value
                .get("text")?
                .as_str()
                .map(|text| text.ends_with(prompt))
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use sea_orm::{ConnectionTrait, Database, DatabaseConnection};

    use super::*;

    async fn journal() -> DatabaseConnection {
        let database = Database::connect("sqlite::memory:").await.unwrap();
        database
            .execute_unprepared(
                "CREATE TABLE t3_thread_commands (
                    command_id TEXT PRIMARY KEY NOT NULL,
                    agent_run_id TEXT NOT NULL,
                    kind TEXT NOT NULL,
                    payload TEXT,
                    state TEXT NOT NULL,
                    created_at TEXT NOT NULL
                )",
            )
            .await
            .unwrap();
        database
    }

    async fn row(
        database: &DatabaseConnection,
        id: &str,
        kind: &str,
        text: &str,
        state: &str,
        at: &str,
    ) {
        let payload = serde_json::json!({"type": "message.dispatch", "text": text}).to_string();
        database
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "INSERT INTO t3_thread_commands VALUES (?, 'run-1', ?, ?, ?, ?)",
                [
                    id.into(),
                    kind.into(),
                    payload.into(),
                    state.into(),
                    at.into(),
                ],
            ))
            .await
            .unwrap();
    }

    fn moved() -> Option<DateTime<Utc>> {
        Some(Utc.with_ymd_and_hms(2026, 12, 9, 13, 0, 0).unwrap())
    }

    #[tokio::test]
    async fn a_first_message_after_the_move_counts_through_its_preamble() {
        let database = journal().await;
        row(
            &database,
            "c1",
            "dispatch_message",
            "Tools are on r7.\n\nDo it.",
            "accepted",
            "2026-12-09T13:00:00.120Z",
        )
        .await;
        assert!(
            chat_prompt_sent_since(&database, "run-1", moved(), "Do it.")
                .await
                .unwrap()
        );
        assert!(
            !chat_prompt_sent_since(&database, "run-1", moved(), "Do another.")
                .await
                .unwrap()
        );
        assert!(
            !chat_prompt_sent_since(&database, "run-2", moved(), "Do it.")
                .await
                .unwrap()
        );
    }

    #[tokio::test]
    async fn a_follow_up_from_before_the_move_does_not_count() {
        let database = journal().await;
        row(
            &database,
            "c1",
            "dispatch_message",
            "Do it.",
            "accepted",
            "2026-12-09T12:59:59.900Z",
        )
        .await;
        assert!(
            !chat_prompt_sent_since(&database, "run-1", moved(), "Do it.")
                .await
                .unwrap()
        );
        assert!(chat_prompt_sent_since(&database, "run-1", None, "Do it.")
            .await
            .unwrap());
    }

    #[tokio::test]
    async fn a_pending_follow_up_counts_and_a_rejected_one_does_not() {
        let database = journal().await;
        row(
            &database,
            "c1",
            "dispatch_message",
            "Do it.",
            "rejected",
            "2026-12-09T13:01:00.000Z",
        )
        .await;
        assert!(
            !chat_prompt_sent_since(&database, "run-1", moved(), "Do it.")
                .await
                .unwrap()
        );
        row(
            &database,
            "c2",
            "dispatch_message",
            "Do it.",
            "pending",
            "2026-12-09T13:02:00.000Z",
        )
        .await;
        assert!(
            chat_prompt_sent_since(&database, "run-1", moved(), "Do it.")
                .await
                .unwrap()
        );
    }

    #[tokio::test]
    async fn interrupts_never_count_and_no_journal_answers_false() {
        let database = journal().await;
        row(
            &database,
            "c1",
            "interrupt_run",
            "Do it.",
            "accepted",
            "2026-12-09T13:01:00.000Z",
        )
        .await;
        assert!(
            !chat_prompt_sent_since(&database, "run-1", moved(), "Do it.")
                .await
                .unwrap()
        );
        let empty = Database::connect("sqlite::memory:").await.unwrap();
        assert!(!chat_prompt_sent_since(&empty, "run-1", None, "Do it.")
            .await
            .unwrap());
    }
}
