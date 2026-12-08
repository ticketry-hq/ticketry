//! Phase 3 acceptance for a ticket run hosted on Chat, through the run's own
//! MCP identity on the data-directory socket, with a fake chat host (LLD
//! D-24). Writes through the global `ticketry` server are the accepted Q8
//! risk and are not asserted here. The same cases run live against the pinned
//! t3 in the root package's opt-in `ticket_chat_acceptance_live`.

use std::sync::Arc;

use async_trait::async_trait;
use sea_orm::{ConnectionTrait, DatabaseConnection};
use serde_json::{json, Value};
use ticketry_data_directory::DataDirectoryGuard;
use ticketry_launch::{ChatHostSlot, TerminalLaunchError};
use ticketry_mcp::{allowed_provider_operations, McpConfiguration, McpRuntime};
use ticketry_terminal::{
    TerminalLaunchCheckpoint, TerminalLaunchRuntime, TerminalLaunchService,
    TerminalRuntimeObservation,
};
use ticketry_work_management::{transition, TransitionOrigin, TransitionWorkItem};
use tokio::time::{timeout, Duration};

#[path = "../../../../tests/common/mcp_database.rs"]
mod mcp_database;
#[path = "chat_host_acceptance/registered_host.rs"]
mod registered_host;
#[path = "../src/test_support.rs"]
#[allow(dead_code)]
mod socket_client;

use registered_host::RegisteredHost;
use socket_client::{SocketClient, PROJECT};

const RUN: &str = "run-valid";
const STORY: &str = "30000000000000000000000000000000";
const IDEAS: &str = "40000000000000000000000000000001";
const REVIEW: &str = "40000000000000000000000000000002";
const BUILDING: &str = "40000000000000000000000000000003";
const VALIDATION: &str = "40000000000000000000000000000004";

/// No terminal agent starts in these cases.
struct NoTerminal;

#[async_trait]
impl TerminalLaunchRuntime for NoTerminal {
    async fn observe(&self, _: &str) -> TerminalRuntimeObservation {
        TerminalRuntimeObservation::Missing
    }
    async fn materialize_and_create(
        &self,
        _: &ticketry_entities::launch_material::Model,
        _: &dyn TerminalLaunchCheckpoint,
    ) -> Result<(), TerminalLaunchError> {
        panic!("no terminal agent starts beside a chat run")
    }
}

/// AUTH-900 as a Story in Ideas, worked by a chat run (`host = 't3_thread'`,
/// no terminal session), with its workflow: Ideas to Building and Validation
/// to Review are a person's, Building to Validation an agent's.
async fn story_on_chat(directory: &tempfile::TempDir) -> DatabaseConnection {
    mcp_database::prepare_command_database(directory).await;
    let database = ticketry_work_management::open_for_commands(&directory.path().join("state.db"))
        .await
        .unwrap();
    database
        .execute_unprepared(&format!(
            "UPDATE worktracker_state SET name = 'Ideas' WHERE id = '{IDEAS}';
             UPDATE worktracker_issue SET issue_type_id = '30000000000000000000000000000001',
               state_id = '{IDEAS}' WHERE id = '{STORY}';
             DELETE FROM agent_terminal_sessions WHERE agent_run_id = '{RUN}';
             UPDATE agent_runs SET host = 't3_thread', t3_thread_id = 'thread-story'
               WHERE id = '{RUN}';
             INSERT INTO worktracker_issuetypetransition
               (issue_type_id, from_state_id, to_state_id, agent_allowed) VALUES
               ('30000000000000000000000000000001', '{IDEAS}', '{BUILDING}', 0),
               ('30000000000000000000000000000001', '{BUILDING}', '{VALIDATION}', 1),
               ('30000000000000000000000000000001', '{VALIDATION}', '{REVIEW}', 0);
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
             );"
        ))
        .await
        .unwrap();
    ticketry_runs::install_chat_journal_schema(&database)
        .await
        .unwrap();
    database
}

/// The MCP listener the desktop composes: the chat host slot is shared with
/// the terminal launch service.
async fn listener(
    directory: &tempfile::TempDir,
    ownership: &DataDirectoryGuard,
    database: &DatabaseConnection,
    host: Arc<RegisteredHost>,
) -> McpRuntime {
    let slot = ChatHostSlot::new();
    slot.install(host);
    let launch = TerminalLaunchService::new(database.clone(), Arc::new(NoTerminal))
        .with_chat_host(slot);
    McpRuntime::start_with_terminal_launch(
        McpConfiguration {
            database_path: directory.path().join("state.db"),
            media_root: directory.path().join("media"),
        },
        ownership,
        launch,
        None,
    )
    .await
    .unwrap()
}

/// A person moves the Story, as the board does.
async fn person_moves(database: &DatabaseConnection, state: &str) {
    transition(
        database,
        TransitionWorkItem {
            id: STORY.to_owned(),
            target_state_id: state.to_owned(),
            origin: TransitionOrigin::Human,
        },
        None,
    )
    .await
    .unwrap();
}

async fn run_moves(client: &mut SocketClient, id: u64, status: &str) -> Value {
    client
        .structured(
            id,
            "update_task_status",
            json!({"project_id": PROJECT, "task_id": "AUTH-900", "status_name": status}),
        )
        .await
}

async fn state_of(database: &DatabaseConnection) -> String {
    database
        .query_one_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            format!("SELECT state_id FROM worktracker_issue WHERE id = '{STORY}'"),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<String>("", "state_id")
        .unwrap()
}

/// [overhaul-929] One Story goes from Ideas through its stages to Review on
/// Chat: a person starts it, the chat run moves it on through its own MCP
/// identity where the workflow lets an agent, is refused
/// `human_only_transition` at the person's gate, and the person takes that
/// gate.
#[tokio::test]
async fn story_ideas_to_review_on_chat() {
    let directory = tempfile::tempdir_in("/tmp").unwrap();
    let database = story_on_chat(&directory).await;
    let ownership = DataDirectoryGuard::acquire(directory.path()).unwrap();
    let host = Arc::new(RegisteredHost::with_server(RUN));
    let runtime = listener(&directory, &ownership, &database, host).await;
    let authorization = runtime
        .authority()
        .issue(RUN, allowed_provider_operations())
        .await
        .unwrap();
    let mut client = SocketClient::connect_run(runtime.socket_path(), RUN, &authorization).await;

    person_moves(&database, BUILDING).await;
    let moved = run_moves(&mut client, 1, "Validation").await;
    assert_eq!(moved["ok"], true, "{moved}");
    assert_eq!(moved["status"], "Validation", "{moved}");

    let gated = run_moves(&mut client, 2, "Review").await;
    assert_eq!(gated["ok"], false, "{gated}");
    assert_eq!(gated["code"], "human_only_transition", "{gated}");
    assert_eq!(state_of(&database).await, VALIDATION, "the gate holds");

    person_moves(&database, REVIEW).await;
    assert_eq!(state_of(&database).await, REVIEW);
    runtime.shutdown().await;
}

/// [overhaul-930] An ended run's thread cannot act as its run: after the run
/// ends, every write its credential attempts is refused `caller_run_inactive`,
/// on the connection it had and on a new one, as a thread resumed from the
/// phone would open;
/// once the host confirms the end, the thread has no Ticketry server left.
#[tokio::test]
async fn ended_thread_cannot_act_as_run() {
    let directory = tempfile::tempdir_in("/tmp").unwrap();
    let database = story_on_chat(&directory).await;
    person_moves(&database, BUILDING).await;
    let ownership = DataDirectoryGuard::acquire(directory.path()).unwrap();
    let host = Arc::new(RegisteredHost::with_server(RUN));
    let runtime = listener(&directory, &ownership, &database, host.clone()).await;
    let authorization = runtime
        .authority()
        .issue(RUN, allowed_provider_operations())
        .await
        .unwrap();
    let mut client = SocketClient::connect_run(runtime.socket_path(), RUN, &authorization).await;

    let ended = client.structured(1, "terminate_current_run", json!({})).await;
    assert_eq!(ended["terminated"], true, "{ended}");
    let after = run_moves(&mut client, 2, "Validation").await;
    assert_eq!(after["ok"], false, "{after}");
    assert_eq!(after["reason"], "caller_run_inactive", "{after}");
    // A thread resumed later reconnects with the same credential: the
    // connection is accepted so the run could still end itself, and every
    // call that would act as the run is refused.
    let mut resumed = SocketClient::connect_run(runtime.socket_path(), RUN, &authorization).await;
    for (id, status) in [(3, "Validation"), (4, "Ideas")] {
        let refused = run_moves(&mut resumed, id, status).await;
        assert_eq!(refused["ok"], false, "{refused}");
        assert_eq!(refused["reason"], "caller_run_inactive", "{refused}");
    }
    assert_eq!(state_of(&database).await, BUILDING, "nothing written");

    timeout(Duration::from_secs(5), async {
        while host.confirmed().is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the host is asked to confirm the end");
    assert_eq!(host.confirmed(), [RUN]);
    assert!(!host.has_server(RUN), "no Ticketry server in the thread");
    runtime.shutdown().await;
}
