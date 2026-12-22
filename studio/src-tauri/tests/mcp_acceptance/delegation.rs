//! `delegate_to_subtask` over the socket (CDN-4087): the tool takes every
//! identity from the authenticated ticket Chat run, refuses anything that is
//! not one of its ticket's open subtasks, and hands the chat host exactly
//! one request. The chat host's own reserve, send, verify and bind steps are
//! covered in `ticketry-chat-host`'s `delegation_service` tests against the
//! recorded T3 shapes.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use sea_orm::{ConnectionTrait, DatabaseConnection, DatabaseTransaction};
use serde_json::{json, Value};

use super::{prepare_command_database, MissingTerminalRuntime};
use ticketry_data_directory::DataDirectoryGuard;
use ticketry_launch::{
    ChatHostSlot, ChatStartRequest, DelegationRefusal, DelegationReport, DelegationRequest,
    DelegationState, Delivery, RunHost, RunHostError, RunStanding,
};
use ticketry_mcp::{allowed_provider_operations, McpConfiguration, McpRuntime, SocketClient};
use ticketry_runs::{LaunchIntent, LaunchPreparationParticipant, RunsPersistenceError};
use ticketry_terminal::TerminalLaunchService;

const PARENT: &str = "30000000000000000000000000000000";
const SUBTASK: &str = "30000000000000000000000000000011";
const ARCHIVED: &str = "30000000000000000000000000000012";
const UNRELATED: &str = "30000000000000000000000000000013";

/// Records each delegation and answers with `refusal` when one is set.
#[derive(Default)]
struct DelegatingHost {
    requests: Mutex<Vec<DelegationRequest>>,
    refusal: Mutex<Option<DelegationRefusal>>,
}

#[async_trait]
impl LaunchPreparationParticipant for DelegatingHost {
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
impl RunHost for DelegatingHost {
    fn preparation_participant(&self) -> Result<&dyn LaunchPreparationParticipant, RunHostError> {
        Ok(self)
    }
    async fn start(&self, _: ChatStartRequest) -> Result<(), RunHostError> {
        Err(RunHostError::Unsupported)
    }
    async fn end_and_confirm(&self, _: &str) -> Result<(), RunHostError> {
        Ok(())
    }
    async fn live_runs(&self, _: &str) -> Result<Vec<String>, RunHostError> {
        Ok(Vec::new())
    }
    async fn standing(&self, _: &str) -> Result<RunStanding, RunHostError> {
        Ok(RunStanding::Live)
    }
    async fn deliver(&self, _: &str, _: &str, _key: &str) -> Result<Delivery, RunHostError> {
        Err(RunHostError::Unsupported)
    }
    async fn delegate(
        &self,
        request: DelegationRequest,
    ) -> Result<DelegationReport, DelegationRefusal> {
        self.requests.lock().unwrap().push(request);
        if let Some(refusal) = self.refusal.lock().unwrap().clone() {
            return Err(refusal);
        }
        Ok(DelegationReport {
            state: DelegationState::Launched,
            agent_run_id: "child-run".into(),
            command_id: "ticketry-delegate:1".into(),
            environment_id: "env-1".into(),
            delegated_task_id: Some("node:delegated-task:ticketry-delegate%3A1".into()),
            child_thread_id: Some("thread:delegated-task:ticketry-delegate%3A1".into()),
        })
    }
}

/// The fixture's run made a ticket Chat run, with three tasks around its
/// ticket: an open subtask, an archived subtask and an unrelated task.
async fn delegation_fixture(directory: &tempfile::TempDir) -> DatabaseConnection {
    prepare_command_database(directory).await;
    let database = sea_orm::Database::connect(format!(
        "sqlite:{}?mode=rwc",
        directory.path().join("state.db").display()
    ))
    .await
    .unwrap();
    let task = |id: &str, parent: &str, sequence: i32, archived: i32| {
        format!(
            "('{id}', '10000000000000000000000000000000', 'task',
              '30000000000000000000000000000002', {parent},
              '20000000000000000000000000000001', '40000000000000000000000000000003', 0,
              'Task {sequence}', {sequence}, {archived}, 'Z{sequence}', '', '[]',
              CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)"
        )
    };
    database
        .execute_unprepared(&format!(
            "UPDATE agent_runs SET host = 't3_thread', t3_environment_id = 'env-1',
                    t3_thread_id = 'thread-parent'
               WHERE id = 'run-valid';
             INSERT INTO worktracker_issue (id, project_id, type, issue_type_id, parent_id,
                 module_id, state_id, state_revision, name, sequence_id, is_archived, rank,
                 description, workspace_tab_order, created_at, updated_at)
               VALUES {}, {}, {};",
            task(SUBTASK, &format!("'{PARENT}'"), 901, 0),
            task(ARCHIVED, &format!("'{PARENT}'"), 902, 1),
            task(UNRELATED, "NULL", 903, 0),
        ))
        .await
        .unwrap();
    database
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

async fn run_client(runtime: &McpRuntime) -> SocketClient {
    let authorization = runtime
        .authority()
        .issue("run-valid", allowed_provider_operations())
        .await
        .unwrap();
    SocketClient::connect_run(runtime.socket_path(), "run-valid", &authorization).await
}

fn delegation(subtask: &str, request: &str) -> Value {
    json!({"subtask": subtask, "brief": "Write the tests.", "client_request_id": request})
}

async fn states(database: &DatabaseConnection) -> Vec<(String, Option<String>, i64)> {
    database
        .query_all_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            format!(
                "SELECT id, state_id, state_revision FROM worktracker_issue
                 WHERE id IN ('{PARENT}', '{SUBTASK}') ORDER BY id"
            ),
        ))
        .await
        .unwrap()
        .into_iter()
        .map(|row| {
            (
                row.try_get("", "id").unwrap(),
                row.try_get("", "state_id").unwrap(),
                row.try_get("", "state_revision").unwrap(),
            )
        })
        .collect()
}

/// [overhaul-950] A ticket Chat delegates its own subtask over the real MCP
/// socket: identities come from its run, the host gets one request, and
/// neither ticket's workflow state moves.
#[tokio::test]
async fn a_ticket_chat_delegates_its_own_subtask_with_identities_from_its_run() {
    let directory = tempfile::tempdir().unwrap();
    let database = delegation_fixture(&directory).await;
    let ownership = DataDirectoryGuard::acquire(directory.path()).unwrap();
    let slot = ChatHostSlot::new();
    let runtime = start(&directory, &ownership, slot.clone()).await;
    let host = Arc::new(DelegatingHost::default());
    slot.install(host.clone());
    let before = states(&database).await;
    let mut client = run_client(&runtime).await;

    let answer = client
        .structured(1, "delegate_to_subtask", delegation("AUTH-901", "req-1"))
        .await;
    assert_eq!(
        answer,
        json!({
            "ok": true,
            "state": "launched",
            "target_id": "30000000-0000-0000-0000-000000000011",
            "target_key": "AUTH-901",
            "agent_run_id": "child-run",
            "command_id": "ticketry-delegate:1",
            "delegated_task_id": "node:delegated-task:ticketry-delegate%3A1",
            "child_thread_id": "thread:delegated-task:ticketry-delegate%3A1",
        })
    );
    let requests = host.requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.parent_agent_run_id, "run-valid");
    assert_eq!(request.parent_issue_id.replace('-', ""), PARENT);
    assert_eq!(request.parent_key, "AUTH-900");
    assert_eq!(
        request.project_id.replace('-', ""),
        "10000000000000000000000000000000"
    );
    assert_eq!(request.target_issue_id.replace('-', ""), SUBTASK);
    assert_eq!(request.target_key, "AUTH-901");
    assert_eq!(request.brief, "Write the tests.");
    assert_eq!(request.client_request_id, "req-1");
    assert_eq!(request.model, None);
    assert_eq!(request.policy_provider, "codex");
    assert_eq!(states(&database).await, before, "no workflow state moves");

    host.refusal
        .lock()
        .unwrap()
        .replace(DelegationRefusal::new("subtask_busy", "The subtask is busy."));
    let busy = client
        .structured(2, "delegate_to_subtask", delegation(SUBTASK, "req-2"))
        .await;
    assert_eq!(busy["ok"], false, "{busy}");
    assert_eq!(busy["error"], "subtask_busy", "{busy}");
    assert_eq!(busy["target_id"], "30000000-0000-0000-0000-000000000011");
    runtime.shutdown().await;
}

#[tokio::test]
async fn delegation_refuses_targets_and_callers_outside_the_parents_ticket() {
    let directory = tempfile::tempdir().unwrap();
    let database = delegation_fixture(&directory).await;
    let ownership = DataDirectoryGuard::acquire(directory.path()).unwrap();
    let slot = ChatHostSlot::new();
    let runtime = start(&directory, &ownership, slot.clone()).await;
    let mut client = run_client(&runtime).await;

    let no_host = client
        .structured(1, "delegate_to_subtask", delegation(SUBTASK, "req-1"))
        .await;
    assert_eq!(no_host["error"], "chat_host_unavailable", "{no_host}");

    let host = Arc::new(DelegatingHost::default());
    slot.install(host.clone());
    for (id, arguments, error) in [
        (2, delegation(ARCHIVED, "req-2"), "subtask_archived"),
        (3, delegation(UNRELATED, "req-3"), "not_a_subtask"),
        (4, delegation(PARENT, "req-4"), "not_a_subtask"),
        (
            5,
            json!({"subtask": SUBTASK, "brief": "b", "client_request_id": "r",
                   "workspace": "worktree"}),
            "workspace_not_supported",
        ),
    ] {
        let refused = client.structured(id, "delegate_to_subtask", arguments).await;
        assert_eq!(refused["ok"], false, "{refused}");
        assert_eq!(refused["error"], error, "{refused}");
    }
    let unknown = client
        .structured(6, "delegate_to_subtask", delegation("AUTH-999", "req-6"))
        .await;
    assert_ne!(unknown["ok"], true, "{unknown}");
    for (id, arguments) in [
        (7, json!({"subtask": SUBTASK, "brief": " ", "client_request_id": "r"})),
        (8, json!({"subtask": SUBTASK, "brief": "b"})),
        (9, json!({"subtask": SUBTASK, "brief": "b", "client_request_id": "r", "extra": 1})),
        (
            10,
            json!({"subtask": SUBTASK, "brief": "b", "client_request_id": "r",
                   "workspace": "elsewhere"}),
        ),
    ] {
        let refused = client.structured(id, "delegate_to_subtask", arguments.clone()).await;
        assert_ne!(refused["ok"], true, "{arguments}: {refused}");
    }
    assert!(host.requests.lock().unwrap().is_empty(), "nothing reached the host");

    database
        .execute_unprepared("UPDATE agent_runs SET host = 'terminal' WHERE id = 'run-valid'")
        .await
        .unwrap();
    let terminal = client
        .structured(11, "delegate_to_subtask", delegation(SUBTASK, "req-11"))
        .await;
    assert_eq!(terminal["error"], "parent_not_chat", "{terminal}");

    let mut global = SocketClient::connect_global(runtime.socket_path()).await;
    let refused = global
        .structured(12, "delegate_to_subtask", delegation(SUBTASK, "req-12"))
        .await;
    assert_eq!(refused["error"], "caller_run_unbound", "{refused}");
    assert!(host.requests.lock().unwrap().is_empty());
    runtime.shutdown().await;
}

#[tokio::test]
async fn the_published_schema_is_closed_and_names_its_workspace_choices() {
    let directory = tempfile::tempdir().unwrap();
    delegation_fixture(&directory).await;
    let ownership = DataDirectoryGuard::acquire(directory.path()).unwrap();
    let runtime = start(&directory, &ownership, ChatHostSlot::new()).await;
    let mut client = run_client(&runtime).await;
    let listed = client
        .request(json!({"jsonrpc": "2.0", "id": "list", "method": "tools/list", "params": {}}))
        .await;
    let tool = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "delegate_to_subtask")
        .cloned()
        .expect("delegate_to_subtask is published");
    let schema = &tool["inputSchema"];
    assert_eq!(schema["additionalProperties"], false, "{schema:#}");
    let mut required: Vec<&str> = schema["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap())
        .collect();
    required.sort();
    assert_eq!(required, ["brief", "client_request_id", "subtask"]);
    let text = schema.to_string();
    assert!(text.contains("\"shared\"") && text.contains("\"worktree\""), "{schema:#}");
    runtime.shutdown().await;
}
