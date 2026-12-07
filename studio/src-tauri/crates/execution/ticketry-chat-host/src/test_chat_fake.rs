//! A chat-capable fake T3 for the launch and recovery tests: it keeps threads
//! and projects in memory and answers `launchThread`, `message.dispatch` and
//! `run.interrupt` the way t3@0.1.14 did in Phase 0, with switches for a
//! refusal, a lost reply and an unreadable thread.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use sea_orm::{ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, Statement};
use serde_json::{json, Value};
use ticketry_runs::{
    LaunchIntent, LaunchPreparationParticipant, PrepareLaunchRequest, PreparedLaunch, RunHostKind,
    RunSnapshot, RunsPersistenceError, RunsServices,
};

use crate::chat_endpoint::SupervisedEndpoint;
use crate::host_access::HostAccess;
use crate::launch_service::ChatRunHost;
use crate::orchestration_commands::{DISPATCH_COMMAND, LAUNCH_THREAD};
use crate::secret::BearerToken;
use crate::test_store::{self, MODULE, PROJECT};
use crate::test_support::{FakeServer, FakeT3};

pub(crate) enum ChatAnswer {
    Reply(Value),
    Refuse(String),
    /// Applies the command and drops the socket before answering.
    Drop,
}

#[derive(Default)]
pub(crate) struct ChatFake {
    pub(crate) threads: Mutex<HashMap<String, Value>>,
    pub(crate) projects: Mutex<Vec<Value>>,
    pub(crate) refuse_launch: AtomicBool,
    pub(crate) drop_launch_reply: AtomicBool,
    pub(crate) drop_dispatch_reply: AtomicBool,
    pub(crate) unreadable: AtomicBool,
    /// The folder T3 reports instead of the one asked for.
    pub(crate) elsewhere: Mutex<Option<String>>,
    /// The first turn's status once launched; `running` unless set.
    pub(crate) turn_status: Mutex<Option<String>>,
    /// The status and raw body `project.create` answers instead of creating.
    pub(crate) project_answer: Mutex<Option<(u16, String)>>,
    pub(crate) launches: AtomicUsize,
    pub(crate) dispatches: AtomicUsize,
    pub(crate) interrupts: AtomicUsize,
    sequence: AtomicUsize,
}

impl ChatFake {
    fn next_sequence(&self) -> usize {
        self.sequence.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub(crate) fn answer(&self, tag: &str, payload: &Value) -> Option<ChatAnswer> {
        match (tag, payload["type"].as_str()) {
            (LAUNCH_THREAD, _) => Some(self.launch(payload)),
            (DISPATCH_COMMAND, Some("message.dispatch")) => Some(self.dispatch(payload)),
            (DISPATCH_COMMAND, Some("run.interrupt")) => Some(self.interrupt(payload)),
            _ => None,
        }
    }

    fn launch(&self, payload: &Value) -> ChatAnswer {
        self.launches.fetch_add(1, Ordering::SeqCst);
        if self.refuse_launch.load(Ordering::SeqCst) {
            return ChatAnswer::Refuse("The model is not available.".into());
        }
        let thread_id = payload["threadId"].as_str().unwrap_or_default().to_owned();
        let mut threads = self.threads.lock().unwrap();
        if threads.contains_key(&thread_id) {
            return ChatAnswer::Refuse("Thread already exists.".into());
        }
        let folder = self
            .elsewhere
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| payload["workspaceStrategy"]["worktreePath"].to_string());
        let folder = folder.trim_matches('"').to_owned();
        let status = self
            .turn_status
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| "running".into());
        let projection = json!({
            "thread": {"id": thread_id, "worktreePath": folder,
                       "createdAt": "2026-12-07T10:00:00.000Z"},
            "runs": [{"id": format!("run:thread:{thread_id}:ordinal:1"), "status": status,
                      "requestedAt": "2026-12-07T10:00:00.000Z"}],
            "messages": [{"id": payload["initialMessage"]["messageId"], "role": "user"}],
        });
        threads.insert(thread_id.clone(), projection.clone());
        if self.drop_launch_reply.load(Ordering::SeqCst) {
            return ChatAnswer::Drop;
        }
        ChatAnswer::Reply(json!({"threadId": thread_id, "projection": projection,
                                 "resumed": false, "sequence": self.next_sequence()}))
    }

    fn dispatch(&self, payload: &Value) -> ChatAnswer {
        self.dispatches.fetch_add(1, Ordering::SeqCst);
        let mut threads = self.threads.lock().unwrap();
        let Some(thread) = threads.get_mut(payload["threadId"].as_str().unwrap_or_default()) else {
            return ChatAnswer::Refuse("Thread not found.".into());
        };
        thread["messages"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": payload["messageId"], "role": "user"}));
        if self.drop_dispatch_reply.load(Ordering::SeqCst) {
            return ChatAnswer::Drop;
        }
        ChatAnswer::Reply(json!({"sequence": self.next_sequence()}))
    }

    fn interrupt(&self, payload: &Value) -> ChatAnswer {
        self.interrupts.fetch_add(1, Ordering::SeqCst);
        let mut threads = self.threads.lock().unwrap();
        let Some(thread) = threads.get_mut(payload["threadId"].as_str().unwrap_or_default()) else {
            return ChatAnswer::Refuse("Thread not found.".into());
        };
        for run in thread["runs"].as_array_mut().unwrap() {
            if run["id"] == payload["runId"] {
                run["status"] = json!("interrupted");
            }
        }
        ChatAnswer::Reply(json!({"sequence": self.next_sequence()}))
    }

    pub(crate) fn thread(&self, id: &str) -> Response {
        if self.unreadable.load(Ordering::SeqCst) {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
        match self.threads.lock().unwrap().get(id) {
            Some(projection) => {
                let sequence = self.sequence.load(Ordering::SeqCst) + 1;
                Json(json!({"snapshotSequence": sequence, "projection": projection}))
                    .into_response()
            }
            None => (
                StatusCode::NOT_FOUND,
                Json(json!({"code": "not_found", "reason": "thread_not_found"})),
            )
                .into_response(),
        }
    }

    pub(crate) fn projects(&self) -> Response {
        Json(json!({"projects": *self.projects.lock().unwrap()})).into_response()
    }

    pub(crate) fn mutate_project(&self, body: &Value) -> Response {
        if let Some((status, answer)) = self.project_answer.lock().unwrap().clone() {
            return (StatusCode::from_u16(status).unwrap(), answer).into_response();
        }
        self.projects.lock().unwrap().push(json!({
            "id": body["projectId"], "workspaceRoot": body["workspaceRoot"], "deletedAt": null,
        }));
        Json(json!({"sequence": self.next_sequence()})).into_response()
    }

    /// Changes a thread as T3 would, moving the snapshot sequence on.
    pub(crate) fn edit_thread(&self, thread_id: &str, edit: impl FnOnce(&mut Value)) {
        let mut threads = self.threads.lock().unwrap();
        edit(threads.get_mut(thread_id).unwrap());
        self.next_sequence();
    }

    /// Ends the thread's first turn, as T3 does when the agent finishes.
    pub(crate) fn complete_turn(&self, thread_id: &str) {
        let mut threads = self.threads.lock().unwrap();
        let thread = threads.get_mut(thread_id).unwrap();
        thread["runs"][0]["status"] = json!("completed");
    }
}

/// The launch material row and the chat participant, as the terminal
/// preparation combines them.
struct WithMaterial<'a> {
    host: &'a ChatRunHost,
    prompt: &'a str,
}

#[async_trait]
impl LaunchPreparationParticipant for WithMaterial<'_> {
    async fn prepare_in(
        &self,
        transaction: &DatabaseTransaction,
        intent: &LaunchIntent,
        reused: bool,
    ) -> Result<(), RunsPersistenceError> {
        if !reused {
            transaction
                .execute_raw(Statement::from_sql_and_values(
                    DbBackend::Sqlite,
                    "INSERT INTO terminal_launch_material
                     (effect_id, agent_run_id, schema_version, request_id, issue_id, project_id,
                      module_id, task_id, provider, prompt, scope, working_directory_identity,
                      initial_columns, initial_rows, host)
                     VALUES (?, ?, 1, ?, ?, ?, ?, ?, 'claude', ?, 'instant', 'module:x', 80, 24,
                             't3_thread')",
                    vec![
                        intent.effect_id.clone().into(),
                        intent.agent_run_id.clone().into(),
                        intent.request_id.clone().into(),
                        MODULE.into(),
                        PROJECT.into(),
                        MODULE.into(),
                        MODULE.into(),
                        self.prompt.into(),
                    ],
                ))
                .await
                .map_err(|error| {
                    RunsPersistenceError::new(
                        ticketry_runs::RunsPersistenceErrorCode::Storage,
                        error.to_string(),
                    )
                })?;
        }
        ticketry_launch::RunHost::preparation_participant(self.host)
            .unwrap()
            .prepare_in(transaction, intent, reused)
            .await
    }
}

/// A fake T3, a Ticketry store and a chat run host over both.
pub(crate) struct ChatFixture {
    pub(crate) server: FakeServer,
    pub(crate) chat: Arc<ChatFake>,
    pub(crate) database: DatabaseConnection,
    pub(crate) host: Arc<ChatRunHost>,
    pub(crate) folder: tempfile::TempDir,
    _store: tempfile::TempDir,
    _t3: FakeT3,
}

impl ChatFixture {
    pub(crate) async fn start() -> Self {
        let server = FakeServer::start().await;
        let chat = Arc::new(ChatFake::default());
        *server.state.chat.lock().unwrap() = Some(chat.clone());
        let (store, database) = test_store::open().await;
        let t3 = FakeT3::new();
        let endpoint = SupervisedEndpoint::new(
            t3.config(server.port()),
            "env-fake".into(),
            "sess-1".into(),
            BearerToken::new("tok-launch".into()),
        );
        let host = Arc::new(ChatRunHost::with_access(
            HostAccess::Fixed(Arc::new(endpoint)),
            database.clone(),
        ));
        Self {
            server,
            chat,
            database,
            host,
            folder: tempfile::tempdir().unwrap(),
            _store: store,
            _t3: t3,
        }
    }

    pub(crate) fn folder(&self) -> String {
        self.folder.path().to_string_lossy().into_owned()
    }

    /// Prepares a chat launch for `client_request` with `prompt`, as the
    /// terminal preparation would.
    pub(crate) async fn prepare(
        &self,
        client_request: &str,
        prompt: &str,
    ) -> Result<PreparedLaunch, RunsPersistenceError> {
        let hex = |seed: &str| {
            let digest = crate::command_journal::digest(&[seed]);
            digest[..32].to_owned()
        };
        let request = PrepareLaunchRequest {
            intent: LaunchIntent {
                effect_id: hex(&format!("effect:{client_request}")),
                agent_run_id: hex(&format!("run:{client_request}")),
                automation_attempt_id: None,
                request_id: client_request.to_owned(),
                project_id: PROJECT.to_owned(),
                issue_id: MODULE.to_owned(),
                scope: "instant".to_owned(),
                provider: Some("claude".to_owned()),
                target_kind: "module".to_owned(),
                target_id: MODULE.to_owned(),
                policy_reference: None,
                host: RunHostKind::T3Thread,
            },
            snapshot: RunSnapshot {
                cwd: Some(self.folder()),
                initial_prompt: Some(prompt.to_owned()),
                ..RunSnapshot::default()
            },
        };
        RunsServices::new(self.database.clone())
            .effects()
            .prepare_launch_with(
                request,
                &WithMaterial {
                    host: &self.host,
                    prompt,
                },
            )
            .await
    }

    /// Claims `prepared` as the launch path does and starts it.
    pub(crate) async fn launch(
        &self,
        prepared: &PreparedLaunch,
    ) -> Result<(), ticketry_launch::RunHostError> {
        let effect = &prepared.effect;
        RunsServices::new(self.database.clone())
            .effects()
            .claim(&effect.effect_id, "launch-owner", 120)
            .await
            .unwrap();
        ticketry_launch::RunHost::start(
            &*self.host,
            ticketry_launch::ChatStartRequest {
                agent_run_id: effect.agent_run_id.clone(),
                effect_id: effect.effect_id.clone(),
                lease_owner: "launch-owner".into(),
                project_id: PROJECT.into(),
                worktree_path: self.folder(),
                provider: "claude".into(),
                model: None,
                prompt: String::new(),
            },
        )
        .await
    }

    /// Expires every lease, as time passing would.
    pub(crate) async fn expire_leases(&self) {
        self.database
            .execute_unprepared(
                "UPDATE runs_launch_effects SET lease_expires_at = '2000-01-01 00:00:00'
                 WHERE state = 'leased'",
            )
            .await
            .unwrap();
    }

    pub(crate) async fn effect_state(&self, prepared: &PreparedLaunch) -> String {
        self.text(&format!(
            "SELECT state FROM runs_launch_effects WHERE effect_id = '{}'",
            prepared.effect.effect_id
        ))
        .await
        .unwrap()
    }

    pub(crate) async fn count(&self, sql: &str) -> i64 {
        test_store::scalar::<i64>(&self.database, sql)
            .await
            .unwrap_or(0)
    }

    pub(crate) async fn text(&self, sql: &str) -> Option<String> {
        test_store::scalar::<Option<String>>(&self.database, sql)
            .await
            .flatten()
    }
}
