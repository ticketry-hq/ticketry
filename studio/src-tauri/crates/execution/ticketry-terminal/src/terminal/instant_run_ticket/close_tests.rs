use super::super::chat_test_store::{code, count, open, text, CHAT, TERMINAL};
use sea_orm::ConnectionTrait;

use super::super::end::end_chat_run;
use super::*;

async fn terminal_events(database: &DatabaseConnection) -> i64 {
    count(
        database,
        &format!("SELECT COUNT(*) FROM runs_status_events WHERE agent_run_id = '{CHAT}' AND event_kind = 'agent_run.terminal'"),
    )
    .await
}

/// The run's `closed_at` as the last close frame's holding carries it, and
/// whether that frame follows every `agent_run.terminal` frame of the run.
async fn closed_frame(database: &DatabaseConnection) -> (Option<String>, bool) {
    let held = text(
        database,
        &format!(
            "SELECT json_extract(payload, '$.run.closed_at') FROM runs_status_events
             WHERE agent_run_id = '{CHAT}' AND event_kind = 'agent_run.terminal_activity'
               AND json_extract(payload, '$.type') = 'closed'
             ORDER BY cursor DESC LIMIT 1"
        ),
    )
    .await;
    let last = text(
        database,
        &format!(
            "SELECT event_kind FROM runs_status_events WHERE agent_run_id = '{CHAT}'
             ORDER BY cursor DESC LIMIT 1"
        ),
    )
    .await;
    (held, last.as_deref() == Some("agent_run.terminal_activity"))
}

#[tokio::test]
async fn a_close_puts_its_mark_on_the_status_stream_after_the_end() {
    let (_directory, database) = open().await;
    let live = close_chat_run(&database, CHAT).await.unwrap();
    assert_eq!(
        closed_frame(&database).await,
        (live.closed_at.clone(), true)
    );

    // An ended run appends no terminal frame, but its close is still streamed.
    database
        .execute_unprepared(&format!(
            "UPDATE agent_runs SET closed_at = NULL WHERE id = '{CHAT}'"
        ))
        .await
        .unwrap();
    let ended = close_chat_run(&database, CHAT).await.unwrap();
    assert_ne!(ended.closed_at, None);
    assert_eq!(closed_frame(&database).await, (ended.closed_at, true));
}

#[tokio::test]
async fn closing_a_live_chat_ends_it_and_marks_it_closed_without_the_host() {
    let (_directory, database) = open().await;
    let run = close_chat_run(&database, CHAT).await.unwrap();
    assert_eq!(run.status, "terminated");
    assert!(run.ended_at.is_some());
    assert!(run.closed_at.is_some());
    assert_eq!(
        text(&database, "SELECT state FROM t3_cleanup_journal")
            .await
            .as_deref(),
        Some("pending")
    );
    assert_eq!(terminal_events(&database).await, 1);
}

#[tokio::test]
async fn closing_an_ended_chat_only_marks_it_closed_and_a_second_close_is_unchanged() {
    let (_directory, database) = open().await;
    let ended = end_chat_run(&database, CHAT).await.unwrap();
    assert_eq!(ended.closed_at, None, "End alone never closes");

    let closed = close_chat_run(&database, CHAT).await.unwrap();
    assert!(closed.closed_at.is_some());
    assert_eq!(closed.ended_at, ended.ended_at);
    assert_eq!(closed.status, ended.status);
    assert_eq!(terminal_events(&database).await, 1);
    assert_eq!(
        count(&database, "SELECT COUNT(*) FROM t3_cleanup_journal").await,
        1
    );

    let again = close_chat_run(&database, CHAT).await.unwrap();
    assert_eq!(again, closed, "a second close returns the model unchanged");
}

#[tokio::test]
async fn a_chat_reopened_by_outside_activity_closes_again() {
    let (_directory, database) = open().await;
    let first = close_chat_run(&database, CHAT).await.unwrap();
    database
        .execute_unprepared(&format!(
            "UPDATE agent_runs SET closed_at = NULL, t3_outside_activity_at = '2026-12-09T09:00:00Z'
             WHERE id = '{CHAT}'"
        ))
        .await
        .unwrap();
    let again = close_chat_run(&database, CHAT).await.unwrap();
    assert!(again.closed_at.is_some());
    assert_eq!(again.ended_at, first.ended_at);
}

#[tokio::test]
async fn closing_a_terminal_run_is_refused_with_ends_code() {
    let (_directory, database) = open().await;
    let error = close_chat_run(&database, TERMINAL).await.unwrap_err();
    assert_eq!(code(&error), "agent_run_end_unsupported");
    assert!(error.message.contains("terminal_session_update"));
    assert_eq!(
        text(
            &database,
            &format!(
                "SELECT COALESCE(ended_at, closed_at) FROM agent_runs WHERE id = '{TERMINAL}'"
            )
        )
        .await,
        None
    );
}

#[tokio::test]
async fn an_unknown_run_is_not_found() {
    let (_directory, database) = open().await;
    let error = close_chat_run(&database, "missing").await.unwrap_err();
    assert_eq!(code(&error), "agent_run_not_found");
}

#[test]
fn a_storage_failure_gives_a_reason_and_a_next_step() {
    let error = write_failed("database is locked");
    assert_eq!(code(&error), "agent_run_close_failed");
    assert_eq!(
        error.message,
        "Ticketry could not save the close. Try again."
    );
}
