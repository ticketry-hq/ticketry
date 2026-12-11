//! The launch menu's task path (`createTerminalSession` with kind `task`)
//! starts beside a ticket's live run (ADR 0016). It never ends that run, and
//! it takes the Workflow role only when the ticket has no live Workflow chat.

use std::sync::Arc;

use sea_orm::ConnectionTrait;
use ticketry_launch::TerminalLaunchKind;

use super::common::submitted_launch_authority::launch_service;
use super::common::terminal_lifecycle_harness::{TerminalLifecycleHarness, TASK_RUN_ID};
use super::{request, scalar, RecordingRuntime};

async fn workflow_chat(database: &sea_orm::DatabaseConnection, run: &str) -> bool {
    scalar::<bool>(
        database,
        &format!("SELECT workflow_chat AS value FROM agent_runs WHERE id='{run}'"),
        "value",
    )
    .await
}

/// The run is open and its terminal session is neither ended nor queued for
/// cleanup.
async fn still_live(database: &sea_orm::DatabaseConnection, run: &str) -> bool {
    scalar::<i64>(
        database,
        &format!(
            "SELECT COUNT(*) AS value FROM agent_runs r JOIN agent_terminal_sessions s \
             ON s.agent_run_id = r.id WHERE r.id='{run}' AND r.ended_at IS NULL \
             AND s.terminated_at IS NULL AND s.runtime_cleanup_pending = 0"
        ),
        "value",
    )
    .await
        == 1
}

#[tokio::test]
async fn a_menu_launch_beside_a_live_workflow_chat_adds_a_run_and_ends_nothing() {
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    database
        .execute_unprepared(&format!(
            "UPDATE agent_runs SET workflow_chat = 1 WHERE id = '{TASK_RUN_ID}'"
        ))
        .await
        .unwrap();
    let runtime = Arc::new(RecordingRuntime::new(database.clone()));
    let service = launch_service(database.clone(), runtime.clone());

    let first = service
        .create(request("menu-beside-1", TerminalLaunchKind::Task))
        .await
        .expect("a live Workflow chat does not refuse a menu launch");
    let second = service
        .create(request("menu-beside-2", TerminalLaunchKind::Task))
        .await
        .expect("nor a second one beside both");

    assert_eq!(runtime.create_count(), 2);
    assert!(still_live(&database, TASK_RUN_ID).await);
    assert!(still_live(&database, &first.agent_run_id).await);
    assert!(still_live(&database, &second.agent_run_id).await);
    assert!(workflow_chat(&database, TASK_RUN_ID).await);
    assert!(!workflow_chat(&database, &first.agent_run_id).await);
    assert!(!workflow_chat(&database, &second.agent_run_id).await);
}

#[tokio::test]
async fn a_menu_launch_beside_only_added_runs_becomes_the_workflow_chat() {
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    database
        .execute_unprepared(&format!(
            "UPDATE agent_runs SET workflow_chat = 0 WHERE id = '{TASK_RUN_ID}'"
        ))
        .await
        .unwrap();
    let runtime = Arc::new(RecordingRuntime::new(database.clone()));
    let service = launch_service(database.clone(), runtime.clone());

    let launched = service
        .create(request("menu-beside-added", TerminalLaunchKind::Task))
        .await
        .unwrap();

    assert!(still_live(&database, TASK_RUN_ID).await);
    assert!(still_live(&database, &launched.agent_run_id).await);
    assert!(workflow_chat(&database, &launched.agent_run_id).await);
    assert!(!workflow_chat(&database, TASK_RUN_ID).await);
}
