//! `agent_run_create`: the chat-only restricted create, through GraphQL.
//!
//! A fake chat host stands in for T3. It joins the preparation transaction
//! with a participant that records what it saw, and its `start` records the
//! request it was handed. The T3 side (journal, send, settle, recovery) is
//! covered in ticketry-chat-host.

mod common;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use common::terminal_lifecycle_harness::{TerminalLifecycleHarness, MODULE_ID, PROJECT_ID};
use sea_orm::{ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, Statement};
use serde_json::{json, Value};
use ticketry_launch::{ChatStartRequest, RunHost, RunHostError};
use ticketry_runs::{LaunchIntent, LaunchPreparationParticipant, RunsPersistenceError};

#[derive(Default)]
struct FakeChatHost {
    ready: AtomicBool,
    refuse: AtomicBool,
    prepared: AtomicUsize,
    reused: AtomicUsize,
    started: Mutex<Vec<ChatStartRequest>>,
}

#[async_trait]
impl LaunchPreparationParticipant for FakeChatHost {
    async fn prepare_in(
        &self,
        _transaction: &DatabaseTransaction,
        _intent: &LaunchIntent,
        reused: bool,
    ) -> Result<(), RunsPersistenceError> {
        if reused {
            self.reused.fetch_add(1, Ordering::SeqCst);
        } else {
            self.prepared.fetch_add(1, Ordering::SeqCst);
        }
        Ok(())
    }
}

#[async_trait]
impl RunHost for FakeChatHost {
    fn is_ready(&self) -> bool {
        self.ready.load(Ordering::SeqCst)
    }

    fn preparation_participant(&self) -> Result<&dyn LaunchPreparationParticipant, RunHostError> {
        Ok(self)
    }

    async fn start(&self, request: ChatStartRequest) -> Result<(), RunHostError> {
        self.started.lock().unwrap().push(request);
        if self.refuse.load(Ordering::SeqCst) {
            return Err(RunHostError::Rejected {
                message: "T3 refused the thread".into(),
            });
        }
        Ok(())
    }

    async fn end_and_confirm(&self, _agent_run_id: &str) -> Result<(), RunHostError> {
        Err(RunHostError::Unsupported)
    }

    async fn live_runs(&self, _work_item_id: &str) -> Result<Vec<String>, RunHostError> {
        Ok(Vec::new())
    }

    async fn deliver(&self, _agent_run_id: &str, _text: &str) -> Result<(), RunHostError> {
        Err(RunHostError::Unsupported)
    }
}

struct Fixture {
    harness: TerminalLifecycleHarness,
    database: DatabaseConnection,
    host: Arc<FakeChatHost>,
    _folder: tempfile::TempDir,
}

impl Fixture {
    async fn start(install: bool) -> Self {
        let harness = TerminalLifecycleHarness::start().await;
        ticketry_settings::publish_readiness(
            harness.data_directory(),
            &ticketry_settings::Slice2Readiness::complete(),
        )
        .unwrap();
        let database = harness.database().await;
        // A chat with no model named uses the global default, as any
        // Conversation does.
        database
            .execute_unprepared(
                r#"UPDATE worktracker_provider SET activated = 1 WHERE slug = 'codex';
                   DELETE FROM app_settings WHERE scope = 'host' AND "key" = 'provider_catalog';
                   INSERT INTO app_settings VALUES ('host', 'provider_catalog',
                     '{"global_default":{"provider":"codex","model":"gpt-5.6"}}', CURRENT_TIMESTAMP);"#,
            )
            .await
            .unwrap();
        let folder = tempfile::tempdir().unwrap();
        ticketry_work_management::ModuleLinkStore::new(database.clone())
            .set(MODULE_ID, folder.path().to_str().unwrap())
            .await
            .unwrap();
        let host = Arc::new(FakeChatHost::default());
        host.ready.store(true, Ordering::SeqCst);
        if install {
            harness.chat_host_slot().install(host.clone());
        }
        Self {
            harness,
            database,
            host,
            _folder: folder,
        }
    }

    async fn create(&self, client_request: &str, prompt: &str) -> Value {
        self.harness
            .graphql(
                "mutation Create($input: AgentRunCreateInput!) {
                   run: agent_run_create(input: $input) { id host scope status initialPrompt }
                 }",
                json!({"input": {
                    "clientRequestId": client_request,
                    "projectId": PROJECT_ID,
                    "moduleId": MODULE_ID,
                    "prompt": prompt,
                }}),
            )
            .await
    }

    async fn count(&self, sql: &str) -> i64 {
        self.database
            .query_one_raw(Statement::from_string(DbBackend::Sqlite, sql))
            .await
            .unwrap()
            .unwrap()
            .try_get_by_index(0)
            .unwrap()
    }

    async fn chat_rows(&self) -> (i64, i64, i64) {
        (
            self.count("SELECT COUNT(*) FROM agent_runs WHERE host = 't3_thread'")
                .await,
            self.count("SELECT COUNT(*) FROM runs_launch_effects WHERE host = 't3_thread'")
                .await,
            self.count("SELECT COUNT(*) FROM terminal_launch_material WHERE host = 't3_thread'")
                .await,
        )
    }
}

fn code(response: &Value) -> &Value {
    &response["errors"][0]["extensions"]["code"]
}

#[tokio::test]
async fn a_chat_launch_records_host_t3_thread_in_all_three_tables() {
    let fixture = Fixture::start(true).await;
    let response = fixture.create("chat-create-1", "reply with ok").await;
    assert_eq!(response["errors"], Value::Null, "{response}");
    let run = &response["data"]["run"];
    assert_eq!(run["host"], "t3_thread");
    assert_eq!(run["scope"], "instant");
    assert_eq!(run["initialPrompt"], "reply with ok");
    assert_eq!(fixture.chat_rows().await, (1, 1, 1));
    let id = run["id"].as_str().unwrap();
    assert_eq!(
        fixture
            .count(&format!(
                "SELECT COUNT(*) FROM terminal_launch_material WHERE agent_run_id = '{id}'"
            ))
            .await,
        1
    );
    let started = fixture.host.started.lock().unwrap().clone();
    assert_eq!(started.len(), 1);
    assert_eq!(started[0].agent_run_id, id);
    assert_eq!(started[0].prompt, "reply with ok");
    assert!(!started[0].worktree_path.is_empty());
    // The launch was leased before the host was asked to send it.
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM runs_launch_effects WHERE state = 'leased'")
            .await,
        1
    );
}

#[tokio::test]
async fn the_same_client_request_returns_the_same_run_without_a_second_start() {
    let fixture = Fixture::start(true).await;
    let first = fixture.create("chat-create-reuse", "reply with ok").await;
    let second = fixture.create("chat-create-reuse", "reply with ok").await;
    assert_eq!(second["errors"], Value::Null, "{second}");
    assert_eq!(first["data"]["run"]["id"], second["data"]["run"]["id"]);
    assert_eq!(fixture.chat_rows().await, (1, 1, 1));
    assert_eq!(fixture.host.prepared.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.host.reused.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.host.started.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn an_empty_slot_refuses_with_chat_host_unavailable_and_writes_nothing() {
    let fixture = Fixture::start(false).await;
    let response = fixture
        .create("chat-create-empty-slot", "reply with ok")
        .await;
    assert_eq!(code(&response), "chat_host_unavailable", "{response}");
    assert_eq!(
        response["errors"][0]["message"], "Chat host is not running",
        "{response}"
    );
    assert_eq!(fixture.chat_rows().await, (0, 0, 0));
}

#[tokio::test]
async fn a_host_that_is_not_ready_refuses_and_writes_nothing() {
    let fixture = Fixture::start(true).await;
    fixture.host.ready.store(false, Ordering::SeqCst);
    let response = fixture
        .create("chat-create-not-ready", "reply with ok")
        .await;
    assert_eq!(code(&response), "chat_host_unavailable", "{response}");
    assert_eq!(fixture.chat_rows().await, (0, 0, 0));
    assert_eq!(fixture.host.prepared.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn an_empty_prompt_is_invalid_input_and_writes_nothing() {
    let fixture = Fixture::start(true).await;
    let response = fixture.create("chat-create-empty-prompt", "   ").await;
    assert_eq!(code(&response), "invalid_input", "{response}");
    assert_eq!(fixture.chat_rows().await, (0, 0, 0));
}

#[tokio::test]
async fn a_refused_thread_is_a_typed_error_carrying_the_hosts_message() {
    let fixture = Fixture::start(true).await;
    fixture.host.refuse.store(true, Ordering::SeqCst);
    let response = fixture.create("chat-create-refused", "reply with ok").await;
    assert_eq!(code(&response), "chat_launch_rejected", "{response}");
    assert_eq!(response["errors"][0]["message"], "T3 refused the thread");
}
