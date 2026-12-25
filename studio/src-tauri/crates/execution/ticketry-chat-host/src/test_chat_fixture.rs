//! The launch and recovery tests' fixture: a fake T3 serving [`ChatFake`],
//! a Ticketry store, and a chat run host over both, with the preparation,
//! claim, start, end and lease steps the tests drive.

use std::sync::Arc;

use async_trait::async_trait;
use sea_orm::{
    ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, Statement,
    TransactionTrait,
};
use ticketry_runs::{
    LaunchIntent, LaunchPreparationParticipant, PrepareLaunchRequest, PreparedLaunch, RunHostKind,
    RunSnapshot, RunsPersistenceError, RunsServices,
};

use super::ChatFake;
use crate::chat_endpoint::SupervisedEndpoint;
use crate::host_access::{FixedHost, HostAccess};
use crate::launch_service::ChatRunHost;
use crate::run_grant::TicketRunAuthority;
use crate::run_server_names::RunServerNames;
use crate::secret::BearerToken;
use crate::test_store::{self, MODULE, PROJECT};
use crate::test_support::{FakeServer, FakeT3};

/// The launch material row and the chat participant, as the terminal
/// preparation combines them.
struct WithMaterial<'a> {
    host: &'a dyn ticketry_launch::RunHost,
    prompt: &'a str,
    scope: &'a str,
    provider: &'a str,
}

pub(crate) fn with_material<'a>(
    host: &'a dyn ticketry_launch::RunHost,
    prompt: &'a str,
    scope: &'a str,
) -> impl LaunchPreparationParticipant + 'a {
    WithMaterial {
        host,
        prompt,
        scope,
        provider: "claude",
    }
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
                     VALUES (?, ?, 1, ?, ?, ?, ?, ?, ?, ?, ?, 'module:x', 80, 24,
                             't3_thread')",
                    vec![
                        intent.effect_id.clone().into(),
                        intent.agent_run_id.clone().into(),
                        intent.request_id.clone().into(),
                        MODULE.into(),
                        PROJECT.into(),
                        MODULE.into(),
                        MODULE.into(),
                        self.provider.into(),
                        self.prompt.into(),
                        self.scope.into(),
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
    pub(crate) fixed: Arc<std::sync::Mutex<FixedHost>>,
    _store: tempfile::TempDir,
    _t3: FakeT3,
}

impl ChatFixture {
    /// The host left Ready and came back, unseen by a status subscriber.
    pub(crate) fn host_became_ready_again(&self) {
        self.fixed.lock().unwrap().ready_epoch += 1;
    }

    /// The host is no longer Ready.
    pub(crate) fn host_went_down(&self) {
        self.fixed.lock().unwrap().down = true;
    }

    /// A new run host over the same store and T3, as after a restart: it
    /// holds nothing in memory from the old one.
    pub(crate) fn restarted_host(&self) -> Arc<ChatRunHost> {
        Arc::new(ChatRunHost::with_access(
            HostAccess::Fixed(self.fixed.clone()),
            self.database.clone(),
            None,
        ))
    }

    pub(crate) async fn start() -> Self {
        Self::start_with(|_| None).await
    }

    pub(crate) async fn start_with(
        authority: impl FnOnce(DatabaseConnection) -> Option<TicketRunAuthority>,
    ) -> Self {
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
        let fixed = Arc::new(std::sync::Mutex::new(FixedHost {
            endpoint: Arc::new(endpoint),
            ready_epoch: 1,
            down: false,
            resting: false,
            names: RunServerNames::BuiltIn,
        }));
        let host = Arc::new(ChatRunHost::with_access(
            HostAccess::Fixed(fixed.clone()),
            database.clone(),
            authority(database.clone()),
        ));
        Self {
            server,
            chat,
            database,
            host,
            folder: tempfile::tempdir().unwrap(),
            fixed,
            _store: store,
            _t3: t3,
        }
    }

    /// T3's runtime record says its sidecar started at `at`, as after a
    /// restart.
    pub(crate) fn sidecar_started(&self, at: &str) {
        let path = self._t3.config(self.server.port()).runtime_record_path();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let record = serde_json::json!({"version": 1, "pid": 1, "port": 1, "startedAt": at});
        std::fs::write(path, record.to_string()).unwrap();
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
        self.prepare_scoped(client_request, prompt, "instant").await
    }

    pub(crate) async fn prepare_scoped(
        &self,
        client_request: &str,
        prompt: &str,
        scope: &str,
    ) -> Result<PreparedLaunch, RunsPersistenceError> {
        self.prepare_with_policy(client_request, prompt, scope, None)
            .await
    }

    /// Prepares a launch whose policy recorded `policy_reference`.
    pub(crate) async fn prepare_with_policy(
        &self,
        client_request: &str,
        prompt: &str,
        scope: &str,
        policy_reference: Option<&str>,
    ) -> Result<PreparedLaunch, RunsPersistenceError> {
        self.prepare_for("claude", client_request, prompt, scope, policy_reference)
            .await
    }

    pub(crate) async fn prepare_for(
        &self,
        provider: &str,
        client_request: &str,
        prompt: &str,
        scope: &str,
        policy_reference: Option<&str>,
    ) -> Result<PreparedLaunch, RunsPersistenceError> {
        let hex = |seed: &str| {
            let digest = crate::command_journal::digest(&[seed]);
            digest[..32].to_owned()
        };
        let request = PrepareLaunchRequest {
            intent: LaunchIntent {
                chat_environment_id: None,
                effect_id: hex(&format!("effect:{client_request}")),
                agent_run_id: hex(&format!("run:{client_request}")),
                automation_attempt_id: None,
                request_id: client_request.to_owned(),
                project_id: PROJECT.to_owned(),
                issue_id: MODULE.to_owned(),
                scope: scope.to_owned(),
                provider: Some(provider.to_owned()),
                target_kind: "module".to_owned(),
                target_id: MODULE.to_owned(),
                policy_reference: policy_reference.map(str::to_owned),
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
                    host: &*self.host,
                    prompt,
                    scope,
                    provider,
                },
            )
            .await
    }

    /// Claims `prepared` as the launch path does and starts it.
    pub(crate) async fn launch(
        &self,
        prepared: &PreparedLaunch,
    ) -> Result<(), ticketry_launch::RunHostError> {
        self.claim(prepared).await;
        self.start_claimed(prepared).await
    }

    /// Claims `prepared` for the launch path, as `launch` does first.
    pub(crate) async fn claim(&self, prepared: &PreparedLaunch) {
        RunsServices::new(self.database.clone())
            .effects()
            .claim(&prepared.effect.effect_id, "launch-owner", 120)
            .await
            .unwrap();
    }

    /// Starts a launch `claim` took, as `launch` does second.
    pub(crate) async fn start_claimed(
        &self,
        prepared: &PreparedLaunch,
    ) -> Result<(), ticketry_launch::RunHostError> {
        let effect = &prepared.effect;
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
                ticket: None,
            },
        )
        .await
    }

    /// Ends `run` as `update_agent_run` does: the person's terminal fact and
    /// the cleanup row in one transaction, with no T3 call.
    pub(crate) async fn end(&self, run: &str) {
        let transaction = self.database.begin().await.unwrap();
        self.host
            .runs
            .lifecycle()
            .apply_terminal_fact_in_attributed(
                &transaction,
                ticketry_runs::TerminalFact {
                    agent_run_id: run.to_owned(),
                    outcome: ticketry_runs::TerminalOutcome::Terminated,
                    occurred_at: chrono::Utc::now().to_rfc3339(),
                    exit_code: None,
                },
                ticketry_runs::EndOfLifeOrigin::PersonStopAction,
            )
            .await
            .unwrap();
        ticketry_runs::record_chat_cleanup_in(&transaction, run)
            .await
            .unwrap();
        transaction.commit().await.unwrap();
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
