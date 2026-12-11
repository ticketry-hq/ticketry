//! `terminate_current_run` ends only the caller's own run (ADR 0016). The
//! ticket's other live runs, Added beside a Workflow chat, stay live.

use std::sync::Arc;

use sea_orm::ConnectionTrait;
use serde_json::json;

use super::{prepare_command_database, wait_for_terminal_record, MissingTerminalRuntime};
use ticketry_data_directory::DataDirectoryGuard;
use ticketry_mcp::{allowed_provider_operations, McpConfiguration, McpRuntime, SocketClient};

const TICKET: &str = "30000000000000000000000000000000";

/// `run-valid` becomes the ticket's Workflow chat; an Added terminal run and
/// an Added chat run share the ticket.
pub(super) const SIBLINGS: &str = "
    UPDATE agent_runs SET workflow_chat = 1 WHERE id = 'run-valid';
    INSERT INTO agent_runs (id, issue_id, agent, status, started_at, scope, workflow_chat)
        VALUES ('run-added', '30000000000000000000000000000000', 'codex', 'running',
                '2026-08-15T00:01:00+00:00', 'task', 0);
    INSERT INTO agent_terminal_sessions
        (agent_run_id, tmux_session_name, task_id, module_id, project_id,
         created_at, scope, runtime_namespace, agent)
        VALUES ('run-added', 'pt-run-added', '30000000000000000000000000000000',
                '20000000000000000000000000000001', '10000000000000000000000000000000',
                '2026-08-15T00:01:00+00:00', 'task', 'fixture-runtime', 'codex');
    INSERT INTO agent_runs
        (id, issue_id, agent, status, started_at, scope, host, t3_thread_id, workflow_chat)
        VALUES ('chat-added', '30000000000000000000000000000000', 'codex', 'running',
                '2026-08-15T00:02:00+00:00', 'task', 't3_thread', 'thread-added', 0);";

/// Whether `run` is still live: its run and any terminal session are open
/// and no cleanup is pending for it.
pub(super) async fn still_live(database: &sea_orm::DatabaseConnection, run: &str) -> bool {
    let row = database
        .query_one_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            format!(
                "SELECT (SELECT COUNT(*) FROM agent_runs WHERE id = '{run}' \
                   AND issue_id = '{TICKET}' AND ended_at IS NULL) AS open_runs, \
                 (SELECT COUNT(*) FROM agent_terminal_sessions WHERE agent_run_id = '{run}' \
                   AND (terminated_at IS NOT NULL OR runtime_cleanup_pending = 1)) AS closing, \
                 (SELECT COUNT(*) FROM terminal_cleanup_effects \
                   WHERE agent_run_id = '{run}') AS cleanups"
            ),
        ))
        .await
        .unwrap()
        .unwrap();
    row.try_get::<i64>("", "open_runs").unwrap() == 1
        && row.try_get::<i64>("", "closing").unwrap() == 0
        && row.try_get::<i64>("", "cleanups").unwrap() == 0
}

#[tokio::test]
async fn terminating_the_workflow_chat_leaves_the_tickets_added_runs_live() {
    let directory = tempfile::tempdir().unwrap();
    prepare_command_database(&directory).await;
    let database = sea_orm::Database::connect(format!(
        "sqlite:{}?mode=rwc",
        directory.path().join("state.db").display()
    ))
    .await
    .unwrap();
    database.execute_unprepared(SIBLINGS).await.unwrap();
    let ownership = DataDirectoryGuard::acquire(directory.path()).unwrap();
    let runtime = McpRuntime::start_for_test(
        McpConfiguration {
            database_path: directory.path().join("state.db"),
            media_root: directory.path().join("media"),
        },
        &ownership,
        Arc::new(MissingTerminalRuntime),
    )
    .await
    .unwrap();
    let authorization = runtime
        .authority()
        .issue("run-valid", allowed_provider_operations())
        .await
        .unwrap();
    let mut client =
        SocketClient::connect_run(runtime.socket_path(), "run-valid", &authorization).await;

    let accepted = client
        .structured(1, "terminate_current_run", json!({}))
        .await;
    assert_eq!(accepted["ok"], true, "{accepted}");
    assert_eq!(accepted["agent_run_id"], "run-valid", "{accepted}");
    // Wait for the caller's own end before asserting on its siblings, so the
    // check cannot pass merely because cleanup has not run yet.
    let (ended_at, events) = wait_for_terminal_record(&directory).await;
    assert!(ended_at.is_some());
    assert_eq!(events, 1);

    assert!(
        still_live(&database, "run-added").await,
        "Added terminal run"
    );
    assert!(still_live(&database, "chat-added").await, "Added chat run");
    runtime.shutdown().await;
    database.close().await.unwrap();
}
