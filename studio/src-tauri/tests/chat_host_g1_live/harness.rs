//! The G1 composition: the product's own adopted runtime and MCP listener,
//! the supervised pinned `t3` on the scratch port, a [`ChatRunHost`] with the
//! MCP runtime's own ticket authority, and the chat watcher. Ticket launches
//! go through `TerminalLaunchService::prepare_chat_ticket` /
//! `start_chat_ticket`; no product route is involved.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};
use tauri_graphql::TransportApiImpl;
use ticketry_chat_host::{
    ChatHostConfig, ChatHostStatus, ChatHostSupervisor, ChatRunHost, ChatWatcherRuntime,
    TicketRunAuthority,
};
use ticketry_data_directory::DataDirectoryGuard;
use ticketry_graphql_schema::{adopt_worktracker_and_install, InstallationOwnership};
use ticketry_launch::{CreateTerminalSession, RunHost, TerminalLaunchKind};
use ticketry_mcp::{McpConfiguration, McpRuntime};
use ticketry_terminal::TerminalLaunchService;
use ticketry_work_management::{CallerScope, LaunchPolicyDecision, ModuleLinkInput};

use super::fixture::{self, Checkout, Ticket};
use super::t3_client::{t3_home, T3Client};
use crate::common::execution_legacy_fixture::{self as legacy, MODULE, PROJECT};

/// What the live gate runs against, from the environment.
pub struct LiveSettings {
    pub guard: PathBuf,
    pub t3_data_dir: PathBuf,
    pub port: u16,
    pub hook: PathBuf,
    pub provider: String,
}

impl LiveSettings {
    /// `None` unless every variable is set; the gate is opt-in.
    pub fn from_environment() -> Option<Self> {
        let path = |name: &str| std::env::var_os(name).map(PathBuf::from);
        let settings = Self {
            guard: path("TICKETRY_T3_LIVE_EXECUTABLE")?,
            t3_data_dir: path("TICKETRY_T3_LIVE_DATA_DIR")?,
            port: std::env::var("TICKETRY_T3_LIVE_PORT").ok()?.parse().ok()?,
            hook: path("TICKETRY_G1_HOOK")?,
            provider: std::env::var("TICKETRY_G1_PROVIDER").unwrap_or_else(|_| "claude".into()),
        };
        assert!(
            !settings.t3_data_dir.to_string_lossy().contains("/.t3"),
            "never point the live gate at a real T3 home"
        );
        assert!(
            (47337..=47338).contains(&settings.port),
            "the G1 gate runs on its own scratch ports"
        );
        Some(settings)
    }
}

pub struct Harness {
    pub settings: LiveSettings,
    pub checkout: Checkout,
    pub token: String,
    pub database: DatabaseConnection,
    pub launch: TerminalLaunchService,
    pub mcp: McpRuntime,
    pub supervisor: Arc<ChatHostSupervisor>,
    pub host: Arc<ChatRunHost>,
    pub watcher: Option<ChatWatcherRuntime>,
    pub t3: T3Client,
    launches: usize,
    directory: tempfile::TempDir,
    _api: TransportApiImpl,
    _composed: ticketry_graphql_schema::ComposedCommandRuntime,
    _ownership: DataDirectoryGuard,
}

/// One launched ticket run.
#[derive(Clone, Debug)]
pub struct Launched {
    pub agent_run_id: String,
    pub ticket: Ticket,
    pub worktree: PathBuf,
}

fn write_profile(data_directory: &Path) {
    let profiles = serde_json::json!({"recent_profile_index": 0,
        "profiles": [{"name": "Local", "workspace_slug": "execution-adoption"}]});
    std::fs::write(data_directory.join("profiles.json"), profiles.to_string()).unwrap();
}

impl Harness {
    pub async fn start(settings: LiveSettings) -> Self {
        // A short path: the MCP socket lives in it (104-byte limit).
        let directory = tempfile::tempdir().expect("create the G1 data directory");
        let data_directory = directory.path().to_owned();
        legacy::provision_current(&data_directory).await;
        write_profile(&data_directory);
        let api = TransportApiImpl::new();
        let adopted = adopt_worktracker_and_install(
            &data_directory.join("rust-core.sqlite3"),
            &data_directory,
            &api,
            InstallationOwnership::Owned,
        )
        .await
        .expect("adopt and compose the G1 instance");
        ticketry_settings::publish_readiness(
            &data_directory,
            &ticketry_settings::Slice2Readiness::complete(),
        )
        .unwrap();
        ticketry_runs::publish_readiness(
            &data_directory,
            &ticketry_runs::Slice3Readiness::complete(),
        )
        .unwrap();
        ticketry_workspace_runtime::publish_readiness(
            &data_directory,
            &ticketry_workspace_runtime::Slice4Readiness::complete(),
        )
        .unwrap();
        let composed = adopted.runtime;
        let database = composed.commands().clone();
        let checkout = fixture::checkout();
        let token = fixture::seed(&database, &checkout).await;

        let slot = composed.chat_host_slot();
        let launch = TerminalLaunchService::new(
            database.clone(),
            Arc::new(composed.terminal_runtime().clone()),
        )
        .with_authority(Arc::new(ticketry_launch::LaunchAuthorityService::new(
            database.clone(),
        )))
        .with_chat_host(slot.clone());
        let ownership = DataDirectoryGuard::acquire(&data_directory).unwrap();
        let mcp = McpRuntime::start_with_terminal_launch(
            McpConfiguration {
                database_path: data_directory.join("state.db"),
                media_root: data_directory.join("media"),
            },
            &ownership,
            launch.clone(),
            None,
        )
        .await
        .expect("start the MCP listener");

        let config =
            ChatHostConfig::new(settings.guard.clone(), settings.port, &settings.t3_data_dir)
                .expect("configure the chat host")
                .with_run_store(database.clone());
        let supervisor = ChatHostSupervisor::start(config);
        wait_ready(&supervisor).await;
        let authority = TicketRunAuthority {
            run_authority: mcp.authority(),
            operations: ticketry_mcp::allowed_provider_operations(),
            hook_runner: settings.hook.clone(),
            data_directory: data_directory.clone(),
        };
        let host = ChatRunHost::new(supervisor.clone(), database.clone(), Some(authority));
        slot.install(host.clone());
        let watcher = ChatWatcherRuntime::start(host.clone(), supervisor.subscribe_status());
        let t3 = T3Client::new(
            &settings.guard,
            &t3_home(&settings.t3_data_dir),
            settings.port,
        );
        Self {
            settings,
            checkout,
            token,
            database,
            launch,
            mcp,
            supervisor,
            host,
            watcher: Some(watcher),
            t3,
            launches: 0,
            directory,
            _api: api,
            _composed: composed,
            _ownership: ownership,
        }
    }

    pub fn data_directory(&self) -> &Path {
        self.directory.path()
    }

    /// Stops the watcher (F5 holds cleanup back while it is off).
    pub async fn stop_watcher(&mut self) {
        if let Some(watcher) = self.watcher.take() {
            watcher.shutdown().await;
        }
    }

    pub fn start_watcher(&mut self) {
        if self.watcher.is_none() {
            self.watcher = Some(ChatWatcherRuntime::start(
                self.host.clone(),
                self.supervisor.subscribe_status(),
            ));
        }
    }

    fn decision(&mut self, ticket: &Ticket, prompt: &str) -> LaunchPolicyDecision {
        self.launches += 1;
        let claude = self.settings.provider == "claude";
        LaunchPolicyDecision {
            chat_environment_id: None,
            version: 3,
            decision_id: format!("g1-decision-{}-{}", ticket.seq, self.launches),
            policy_identity: "binding:1".to_owned(),
            policy_version: 1,
            caller_scope: CallerScope::RunNow,
            idempotency_key: format!("g1-{}-{}", ticket.seq, self.launches),
            handoff: false,
            host: None,
            task_id: ticket.task_id.to_owned(),
            project_id: PROJECT.to_owned(),
            issue_type_id: fixture::ISSUE_TYPE.to_owned(),
            state_id: fixture::TODO.to_owned(),
            state_name: Some("Todo".to_owned()),
            prompt: prompt.to_owned(),
            required_skills: Vec::new(),
            stage_skills: Vec::new(),
            provider: self.settings.provider.clone(),
            pipeline: None,
            profile: None,
            model: claude.then(|| fixture::CLAUDE_MODEL.to_owned()),
            reasoning: Some("low".to_owned()),
            module_link: ModuleLinkInput {
                module_id: MODULE.to_owned(),
                path: None,
            },
            picked: false,
            account: None,
            note: None,
            run_on_mac: None,
        }
    }

    /// Prepares and starts one ticket run on the chat host.
    pub async fn launch(&mut self, ticket: &Ticket, prompt: &str) -> Launched {
        let decision = self.decision(ticket, prompt);
        let request = CreateTerminalSession {
            chat_environment_id: None,
            client_request_id: decision.decision_id.clone(),
            project_id: decision.project_id.clone(),
            issue_id: decision.task_id.clone(),
            module_id: MODULE.to_owned(),
            target_id: decision.task_id.clone(),
            kind: TerminalLaunchKind::Task,
            provider: Some(decision.provider.clone()),
            profile: None,
            model: decision.model.clone(),
            reasoning: decision.reasoning.clone(),
            policy_reference: Some(decision.policy_identity.clone()),
            prompt: Some(decision.prompt.clone()),
            resume_from_agent_run_id: None,
            automation_attempt_id: None,
            required_skills: Vec::new(),
            stage_skills: Vec::new(),
            working_directory_identity: format!("task:{}", decision.task_id),
            design_directory_identity: None,
            document_relative_path: None,
            host: None,
            columns: 120,
            rows: 32,
        };
        // Admission waits for recovery's first run-server reconcile (D-30).
        let mut attempts = 0;
        let prepared = loop {
            match self
                .launch
                .prepare_chat_ticket(request.clone(), &decision, None)
                .await
            {
                Ok(prepared) => break prepared,
                Err(error)
                    if attempts < 60 && format!("{error:?}").contains("ChatHostUnavailable") =>
                {
                    attempts += 1;
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
                Err(error) => panic!("prepare the chat ticket: {error:?}"),
            }
        };
        let launched = self
            .launch
            .start_chat_ticket(prepared)
            .await
            .unwrap_or_else(|error| panic!("start the chat ticket: {error:?}"));
        Launched {
            agent_run_id: launched.agent_run_id,
            ticket: ticket.clone(),
            worktree: self.checkout.worktree(ticket),
        }
    }

    pub async fn text(&self, sql: &str, run: &str) -> Option<String> {
        self.database
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                sql,
                [run.into()],
            ))
            .await
            .ok()
            .flatten()
            .and_then(|row| row.try_get_by_index::<Option<String>>(0).ok())
            .flatten()
    }

    /// One integer with no parameter; -1 when there is none.
    pub async fn scalar(&self, sql: &str) -> i64 {
        self.database
            .query_one_raw(Statement::from_string(DbBackend::Sqlite, sql))
            .await
            .ok()
            .flatten()
            .and_then(|row| row.try_get_by_index::<Option<i64>>(0).ok())
            .flatten()
            .unwrap_or(-1)
    }

    pub async fn scalar_for(&self, sql: &str, run: &str) -> i64 {
        self.database
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                sql,
                [run.into()],
            ))
            .await
            .ok()
            .flatten()
            .and_then(|row| row.try_get_by_index::<i64>(0).ok())
            .unwrap_or(-1)
    }

    pub async fn thread_of(&self, run: &str) -> Option<String> {
        self.text("SELECT t3_thread_id FROM agent_runs WHERE id = ?", run)
            .await
    }

    pub async fn server_of(&self, run: &str) -> Option<String> {
        self.text(
            "SELECT server_name FROM t3_run_servers WHERE agent_run_id = ?",
            run,
        )
        .await
    }

    /// Waits until the run has a thread, or panics with what the run says.
    pub async fn wait_thread(&self, run: &str) -> String {
        for _ in 0..240 {
            if let Some(thread) = self.thread_of(run).await {
                return thread;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        let error = self
            .text("SELECT error FROM agent_runs WHERE id = ?", run)
            .await;
        panic!("run {run} got no thread in two minutes (error {error:?})");
    }

    /// Ends the run as a person's Stop, without asking the host to clean up.
    pub async fn stop_without_cleanup(&self, run: &str) {
        ticketry_runs::end_chat_run(
            &self.database,
            run,
            ticketry_runs::EndOfLifeOrigin::PersonStopAction,
            None,
        )
        .await
        .expect("end the chat run");
    }

    /// The host's own cleanup for an ended run.
    pub async fn confirm_cleanup(&self, run: &str) -> Result<(), String> {
        self.host
            .end_and_confirm(run)
            .await
            .map_err(|error| format!("{error:?}"))
    }

    pub async fn shutdown(mut self) {
        self.stop_watcher().await;
        self.supervisor.shutdown().await;
        self.mcp.shutdown().await;
    }
}

pub async fn wait_ready(supervisor: &ChatHostSupervisor) {
    let mut status = supervisor.subscribe_status();
    tokio::time::timeout(
        Duration::from_secs(120),
        status.wait_for(|status| *status == ChatHostStatus::Ready),
    )
    .await
    .expect("the chat host is Ready within two minutes")
    .expect("the chat host status stream is open");
}
