//! `terminate_current_run` on a chat run: one end, a repeated call answers
//! `already_terminated`, the chat host is asked to confirm once, and without
//! a host the cleanup row waits for the watcher.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use sea_orm::{ConnectionTrait, DatabaseTransaction};
use serde_json::json;
use tokio::time::{timeout, Duration};

use super::{prepare_command_database, terminal_record, MissingTerminalRuntime};
use ticketry_data_directory::DataDirectoryGuard;
use ticketry_launch::{
    ChatHostSlot, ChatStartRequest, Delivery, RunHost, RunHostError, RunStanding,
};
use ticketry_mcp::{allowed_provider_operations, McpConfiguration, McpRuntime, SocketClient};
use ticketry_runs::{LaunchIntent, LaunchPreparationParticipant, RunsPersistenceError};
use ticketry_terminal::TerminalLaunchService;

/// Counts the cleanups the tool asks for.
#[derive(Default)]
struct ConfirmingHost {
    confirmed: Mutex<Vec<String>>,
}

#[async_trait]
impl LaunchPreparationParticipant for ConfirmingHost {
    async fn prepare_in(
        &self,
        _: &DatabaseTransaction,
        _: &LaunchIntent,
        _: bool,
    ) -> Result<(), RunsPersistenceError> {
        Ok(())
    }
}

#[async_trait]
impl RunHost for ConfirmingHost {
    fn preparation_participant(&self) -> Result<&dyn LaunchPreparationParticipant, RunHostError> {
        Ok(self)
    }
    async fn start(&self, _: ChatStartRequest) -> Result<(), RunHostError> {
        Err(RunHostError::Unsupported)
    }
    async fn end_and_confirm(&self, agent_run_id: &str) -> Result<(), RunHostError> {
        self.confirmed.lock().unwrap().push(agent_run_id.to_owned());
        Ok(())
    }
    async fn live_runs(&self, _: &str) -> Result<Vec<String>, RunHostError> {
        Ok(Vec::new())
    }
    async fn standing(&self, _: &str) -> Result<RunStanding, RunHostError> {
        Ok(RunStanding::Ended)
    }
    async fn deliver(&self, _: &str, _: &str, _key: &str) -> Result<Delivery, RunHostError> {
        Err(RunHostError::Unsupported)
    }
}

/// The fixture's run, made a chat run, with the chat journal and launch
/// effect tables `end_chat_run` writes.
async fn chat_fixture(directory: &tempfile::TempDir) -> sea_orm::DatabaseConnection {
    prepare_command_database(directory).await;
    let database = sea_orm::Database::connect(format!(
        "sqlite:{}?mode=rwc",
        directory.path().join("state.db").display()
    ))
    .await
    .unwrap();
    database
        .execute_unprepared(
            "UPDATE agent_runs SET host = 't3_thread', t3_thread_id = 'thread-chat'
               WHERE id = 'run-valid';
             CREATE TABLE runs_launch_effects (
               effect_id TEXT PRIMARY KEY, intent_version INTEGER NOT NULL DEFAULT 1,
               agent_run_id TEXT NOT NULL UNIQUE, automation_attempt_id TEXT UNIQUE,
               request_id TEXT NOT NULL UNIQUE, project_id TEXT NOT NULL,
               issue_id TEXT NOT NULL, scope TEXT NOT NULL, provider TEXT,
               target_kind TEXT NOT NULL, target_id TEXT NOT NULL, policy_reference TEXT,
               state TEXT NOT NULL DEFAULT 'prepared', lease_owner TEXT,
               lease_expires_at TEXT, attempt_count INTEGER NOT NULL DEFAULT 0,
               last_error_code TEXT, last_error_message TEXT, runtime_evidence TEXT,
               created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
               updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP, applied_at TEXT,
               host TEXT NOT NULL DEFAULT 'terminal'
             );",
        )
        .await
        .unwrap();
    ticketry_runs::install_chat_journal_schema(&database)
        .await
        .unwrap();
    database
}

async fn cleanup_state(database: &sea_orm::DatabaseConnection) -> Vec<String> {
    database
        .query_all_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            "SELECT state FROM t3_cleanup_journal WHERE agent_run_id = 'run-valid'",
        ))
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.try_get::<String>("", "state").unwrap())
        .collect()
}

async fn start(
    directory: &tempfile::TempDir,
    ownership: &DataDirectoryGuard,
    slot: ChatHostSlot,
) -> McpRuntime {
    let database = ticketry_work_management::open_for_commands(&directory.path().join("state.db"))
        .await
        .unwrap();
    let launch =
        TerminalLaunchService::new(database, Arc::new(MissingTerminalRuntime)).with_chat_host(slot);
    McpRuntime::start_for_test_with_terminal_launch(
        McpConfiguration {
            database_path: directory.path().join("state.db"),
            media_root: directory.path().join("media"),
        },
        ownership,
        Arc::new(MissingTerminalRuntime),
        launch,
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn run_termination_on_a_chat_run_ends_it_once_and_asks_the_host_to_confirm() {
    let directory = tempfile::tempdir().unwrap();
    let database = chat_fixture(&directory).await;
    let ownership = DataDirectoryGuard::acquire(directory.path()).unwrap();
    let host = Arc::new(ConfirmingHost::default());
    let slot = ChatHostSlot::new();
    let runtime = start(&directory, &ownership, slot.clone()).await;
    // Installed after MCP started: the call context shares the slot.
    slot.install(host.clone());
    let authorization = runtime
        .authority()
        .issue("run-valid", allowed_provider_operations())
        .await
        .unwrap();
    let mut client =
        SocketClient::connect_run(runtime.socket_path(), "run-valid", &authorization).await;

    let first = client
        .structured(1, "terminate_current_run", json!({}))
        .await;
    assert_eq!(first["ok"], true, "{first}");
    assert_eq!(first["already_terminated"], false, "{first}");
    assert_eq!(first["terminated"], true, "{first}");
    assert_eq!(first["agent_run_id"], "run-valid", "{first}");

    let second = client
        .structured(2, "terminate_current_run", json!({}))
        .await;
    assert_eq!(second["ok"], true, "{second}");
    assert_eq!(second["already_terminated"], true, "{second}");

    let (ended_at, end_facts) = terminal_record(&directory).await;
    assert!(ended_at.is_some());
    assert_eq!(end_facts, 1, "one end fact");
    assert_eq!(cleanup_state(&database).await.len(), 1);
    timeout(Duration::from_secs(3), async {
        while host.confirmed.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the chat host is asked to confirm");
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(
        *host.confirmed.lock().unwrap(),
        vec!["run-valid".to_owned()]
    );
    runtime.shutdown().await;
}

#[tokio::test]
async fn run_termination_without_a_chat_host_records_the_end_and_leaves_cleanup_pending() {
    let directory = tempfile::tempdir().unwrap();
    let database = chat_fixture(&directory).await;
    let ownership = DataDirectoryGuard::acquire(directory.path()).unwrap();
    let runtime = start(&directory, &ownership, ChatHostSlot::new()).await;
    let authorization = runtime
        .authority()
        .issue("run-valid", allowed_provider_operations())
        .await
        .unwrap();
    let mut client =
        SocketClient::connect_run(runtime.socket_path(), "run-valid", &authorization).await;
    let reply = client
        .structured(1, "terminate_current_run", json!({}))
        .await;
    assert_eq!(reply["ok"], true, "{reply}");
    assert_eq!(reply["already_terminated"], false, "{reply}");
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(terminal_record(&directory).await.0.is_some());
    assert_eq!(cleanup_state(&database).await, vec!["pending".to_owned()]);
    runtime.shutdown().await;
}

/// A Workflow chat ending itself leaves the ticket's Added terminal and chat
/// runs live, and the host is asked to confirm only the caller's thread.
#[tokio::test]
async fn run_termination_on_a_chat_run_leaves_the_tickets_other_runs_live() {
    use super::termination_siblings::{still_live, SIBLINGS};
    let directory = tempfile::tempdir().unwrap();
    let database = chat_fixture(&directory).await;
    database.execute_unprepared(SIBLINGS).await.unwrap();
    let ownership = DataDirectoryGuard::acquire(directory.path()).unwrap();
    let host = Arc::new(ConfirmingHost::default());
    let slot = ChatHostSlot::new();
    let runtime = start(&directory, &ownership, slot.clone()).await;
    slot.install(host.clone());
    let authorization = runtime
        .authority()
        .issue("run-valid", allowed_provider_operations())
        .await
        .unwrap();
    let mut client =
        SocketClient::connect_run(runtime.socket_path(), "run-valid", &authorization).await;

    let reply = client
        .structured(1, "terminate_current_run", json!({}))
        .await;
    assert_eq!(reply["ok"], true, "{reply}");
    assert_eq!(reply["agent_run_id"], "run-valid", "{reply}");
    timeout(Duration::from_secs(3), async {
        while host.confirmed.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the chat host is asked to confirm");
    tokio::time::sleep(Duration::from_millis(400)).await;

    assert!(terminal_record(&directory).await.0.is_some());
    assert_eq!(
        *host.confirmed.lock().unwrap(),
        vec!["run-valid".to_owned()]
    );
    assert!(still_live(&database, "run-added").await, "Added terminal run");
    assert!(still_live(&database, "chat-added").await, "Added chat run");
    runtime.shutdown().await;
}
