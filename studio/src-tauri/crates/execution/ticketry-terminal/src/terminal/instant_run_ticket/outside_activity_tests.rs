use super::super::chat_test_store::{code, mark_outside_activity, open, CHAT, TERMINAL};
use super::*;

#[tokio::test]
async fn acknowledging_clears_the_mark_and_then_changes_nothing() {
    let (_directory, database) = open().await;
    mark_outside_activity(&database, "2026-12-08T09:00:00.000Z").await;
    let cleared = acknowledge_outside_activity(&database, CHAT).await.unwrap();
    assert_eq!(cleared.t3_outside_activity_at, None);
    assert_eq!(cleared.status, "terminated");
    let again = acknowledge_outside_activity(&database, CHAT).await.unwrap();
    assert_eq!(again, cleared);
}

#[tokio::test]
async fn a_terminal_run_is_refused() {
    let (_directory, database) = open().await;
    let error = acknowledge_outside_activity(&database, TERMINAL)
        .await
        .unwrap_err();
    assert_eq!(code(&error), "agent_run_outside_activity_unsupported");
}
