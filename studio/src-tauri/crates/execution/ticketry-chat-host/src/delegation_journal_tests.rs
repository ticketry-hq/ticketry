use serde_json::json;

use super::*;
use crate::test_store::{self, MODULE};

const TARGET: &str = "33333333333333333333333333333333";
const TARGET_HYPHENATED: &str = "33333333-3333-3333-3333-333333333333";

fn row(command: &str, request: &str) -> DelegationRow {
    DelegationRow {
        command_id: command.into(),
        parent_agent_run_id: "parent-run".into(),
        client_request_id: request.into(),
        input_digest: "digest".into(),
        target_issue_id: TARGET.into(),
        child_agent_run_id: format!("child-run-{command}"),
        child_effect_id: format!("child-effect-{command}"),
        environment_id: "env-fake".into(),
        parent_thread_id: "parent-4086".into(),
        parent_t3_run_id: "run:parent".into(),
        parent_node_id: "node:parent".into(),
        payload: json!({"commandId": command}),
        state: JournalState::Reserved,
        delegated_task_id: None,
        child_thread_id: None,
        error: None,
    }
}

async fn store() -> (tempfile::TempDir, DatabaseConnection) {
    let (directory, database) = test_store::open().await;
    test_store::insert_chat_run(&database, "parent-run", "env-fake", Some("parent-4086")).await;
    (directory, database)
}

#[tokio::test]
async fn a_reservation_is_answered_again_for_the_same_request() {
    let (_directory, database) = store().await;
    let first = row("cmd-1", "req-1");
    assert_eq!(
        reserve(&database, &first).await.unwrap(),
        Reservation::Reserved(first.clone())
    );
    let again = row("cmd-2", "req-1");
    assert_eq!(
        reserve(&database, &again).await.unwrap(),
        Reservation::Existing(first.clone())
    );
    assert_eq!(
        by_request(&database, "parent-run", "req-1").await.unwrap(),
        Some(first)
    );
    assert_eq!(
        by_request(&database, "parent-run", "req-2").await.unwrap(),
        None
    );
}

#[tokio::test]
async fn an_open_delegation_or_live_run_keeps_the_subtask_busy() {
    let (_directory, database) = store().await;
    reserve(&database, &row("cmd-1", "req-1")).await.unwrap();
    assert_eq!(
        reserve(&database, &row("cmd-2", "req-2")).await.unwrap(),
        Reservation::TargetBusy
    );
    assert!(target_busy(&database, TARGET_HYPHENATED, None).await.unwrap());
    assert!(!target_busy(&database, TARGET, Some("child-run-cmd-1"))
        .await
        .unwrap());

    assert!(advance(&database, "cmd-1", JournalState::Rejected, None, None, Some("no"))
        .await
        .unwrap());
    assert!(!target_busy(&database, TARGET, None).await.unwrap());

    database
        .execute_unprepared(&format!(
            "INSERT INTO agent_runs (id, issue_id, agent, status, started_at, scope)
             VALUES ('other', '{TARGET}', 'codex', 'running', 'now', 'task')"
        ))
        .await
        .unwrap();
    assert!(target_busy(&database, TARGET, None).await.unwrap());
    assert!(!target_busy(&database, MODULE, Some("parent-run"))
        .await
        .unwrap());
}

#[tokio::test]
async fn only_an_open_row_advances_and_a_bound_row_names_its_thread() {
    let (_directory, database) = store().await;
    reserve(&database, &row("cmd-1", "req-1")).await.unwrap();
    assert!(advance(&database, "cmd-1", JournalState::Dispatched, None, None, None)
        .await
        .unwrap());
    record_sequence(&database, "cmd-1", Some(7)).await.unwrap();
    assert!(advance(
        &database,
        "cmd-1",
        JournalState::Bound,
        Some("node:task"),
        Some("thread:child"),
        None
    )
    .await
    .unwrap());
    let bound = by_request(&database, "parent-run", "req-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(bound.state, JournalState::Bound);
    assert_eq!(bound.delegated_task_id.as_deref(), Some("node:task"));
    assert_eq!(bound.child_thread_id.as_deref(), Some("thread:child"));
    assert!(!advance(&database, "cmd-1", JournalState::Failed, None, None, Some("late"))
        .await
        .unwrap());
    let sequence = test_store::scalar::<i64>(
        &database,
        "SELECT sequence FROM t3_delegations WHERE command_id = 'cmd-1'",
    )
    .await;
    assert_eq!(sequence, Some(7));
}

#[tokio::test]
async fn a_bound_row_without_a_thread_is_refused_by_the_store() {
    let (_directory, database) = store().await;
    reserve(&database, &row("cmd-1", "req-1")).await.unwrap();
    assert!(advance(&database, "cmd-1", JournalState::Bound, None, None, None)
        .await
        .is_err());
}
