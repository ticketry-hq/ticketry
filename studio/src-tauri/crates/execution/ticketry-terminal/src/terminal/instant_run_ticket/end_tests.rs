use super::super::chat_test_store::{code, count, open, text, CHAT, TERMINAL};
use super::*;

#[tokio::test]
async fn end_records_the_end_and_a_pending_cleanup_without_the_host() {
    let (_directory, database) = open().await;
    let run = end_chat_run(&database, CHAT).await.unwrap();
    assert_eq!(run.status, "terminated");
    assert!(run.ended_at.is_some());
    assert_eq!(
        text(&database, "SELECT state FROM t3_cleanup_journal")
            .await
            .as_deref(),
        Some("pending")
    );
    let ended = count(
        &database,
        &format!("SELECT COUNT(*) FROM runs_status_events WHERE agent_run_id = '{CHAT}' AND event_kind = 'agent_run.terminal'"),
    )
    .await;
    assert_eq!(ended, 1);

    let again = end_chat_run(&database, CHAT).await.unwrap();
    assert_eq!(again, run, "a second end returns the model unchanged");
    assert_eq!(
        count(&database, "SELECT COUNT(*) FROM t3_cleanup_journal").await,
        1
    );
}

#[tokio::test]
async fn a_terminal_run_is_pointed_at_terminal_session_update() {
    let (_directory, database) = open().await;
    let error = end_chat_run(&database, TERMINAL).await.unwrap_err();
    assert_eq!(code(&error), "agent_run_end_unsupported");
    assert!(error.message.contains("terminal_session_update"));
    assert_eq!(
        text(
            &database,
            &format!("SELECT ended_at FROM agent_runs WHERE id = '{TERMINAL}'")
        )
        .await,
        None
    );
}
