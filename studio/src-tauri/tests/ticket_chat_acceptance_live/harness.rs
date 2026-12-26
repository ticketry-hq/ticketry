//! The Phase 3 live composition: the product's adopted runtime and MCP
//! listener, the supervised pinned `t3` on a scratch port with the chat
//! watcher, and launches through `execute_launch_delivery`, the delivery
//! every launch route shares. The terminal side is scripted
//! ([`ScriptedTerminal`]) so the gate never touches a person's tmux server.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};
use tauri_graphql::TransportApiImpl;
use ticketry_agent_execution::{execute_launch_delivery, LaunchedRun};
use ticketry_chat_host::{
    ChatHostConfig, ChatHostSupervisor, ChatRunHost, ChatWatcherRuntime, TicketRunAuthority,
};
use ticketry_data_directory::DataDirectoryGuard;
use ticketry_graphql_schema::{adopt_worktracker_and_install, InstallationOwnership};
use ticketry_mcp::{McpConfiguration, McpRuntime};
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::{record, CallerScope, LaunchPolicyDecision, ModuleLinkInput};

use super::fixture::{self, Checkout, Ticket};
use super::scripted_terminal::ScriptedTerminal;
use super::t3_client::{t3_home, T3Client};
use crate::common::execution_legacy_fixture::{self as legacy, MODULE, PROJECT};

pub const PORTS: std::ops::RangeInclusive<u16> = 47331..=47336;

/// What the live gate runs against, from the environment.
pub struct LiveSettings {
    pub guard: PathBuf,
    pub binary: String,
    pub t3_data_dir: PathBuf,
    pub port: u16,
    pub hook: PathBuf,
    pub provider: String,
}

impl LiveSettings {
    /// Panics unless every variable is set and every folder is scratch.
    pub fn from_environment() -> Self {
        let var = |name: &str| {
            std::env::var(name).unwrap_or_else(|_| panic!("{name} must be set for the live gate"))
        };
        let settings = Self {
            guard: var("TICKETRY_T3_LIVE_EXECUTABLE").into(),
            binary: var("TICKETRY_T3_LIVE_BINARY"),
            t3_data_dir: var("TICKETRY_T3_LIVE_DATA_DIR").into(),
            port: var("TICKETRY_T3_LIVE_PORT").parse().expect("a port"),
            hook: var("TICKETRY_G1_HOOK").into(),
            provider: std::env::var("TICKETRY_G1_PROVIDER").unwrap_or_else(|_| "claude".into()),
        };
        let home = var("HOME");
        for scratch in [
            home.as_str(),
            &settings.binary,
            &settings.t3_data_dir.to_string_lossy(),
        ] {
            assert!(scratch.contains("/scratchpad/"), "{scratch} is not scratch");
        }
        assert!(
            PORTS.contains(&settings.port),
            "the live gate runs on its own ports"
        );
        settings
    }
}

pub struct Harness {
    pub settings: LiveSettings,
    pub checkout: Checkout,
    pub database: DatabaseConnection,
    pub launch: TerminalLaunchService,
    pub cleanup: TerminalCleanupService,
    pub terminal: Arc<ScriptedTerminal>,
    pub mcp: McpRuntime,
    pub supervisor: Arc<ChatHostSupervisor>,
    /// The installed chat run host, kept to restart its watcher.
    _host: Arc<ChatRunHost>,
    pub watcher: Option<ChatWatcherRuntime>,
    pub t3: T3Client,
    presses: usize,
    _directory: tempfile::TempDir,
    _api: TransportApiImpl,
    _composed: ticketry_graphql_schema::ComposedCommandRuntime,
    _ownership: DataDirectoryGuard,
}

impl Harness {
    pub async fn start(settings: LiveSettings) -> Self {
        // A short path: the MCP socket lives in it (104-byte limit).
        let directory = tempfile::tempdir().expect("create the live data directory");
        let data_directory = directory.path().to_owned();
        legacy::provision_current(&data_directory).await;
        let profiles = serde_json::json!({"recent_profile_index": 0,
            "profiles": [{"name": "Local", "workspace_slug": "execution-adoption"}]});
        std::fs::write(data_directory.join("profiles.json"), profiles.to_string()).unwrap();
        let api = TransportApiImpl::new();
        let adopted = adopt_worktracker_and_install(
            &data_directory.join("rust-core.sqlite3"),
            &data_directory,
            &api,
            InstallationOwnership::Owned,
        )
        .await
        .expect("adopt and compose the live instance");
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
        fixture::seed(&database, &checkout).await;

        let slot = composed.chat_host_slot();
        let terminal = ScriptedTerminal::new(database.clone());
        let launch = TerminalLaunchService::new(database.clone(), terminal.clone())
            .with_authority(Arc::new(ticketry_launch::LaunchAuthorityService::new(
                database.clone(),
            )))
            .with_chat_host(slot.clone());
        let cleanup = TerminalCleanupService::new(database.clone(), terminal.clone());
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
        super::sidecar::wait_ready(&supervisor).await;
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
            database,
            launch,
            cleanup,
            terminal,
            mcp,
            supervisor,
            _host: host,
            watcher: Some(watcher),
            t3,
            presses: 0,
            _directory: directory,
            _api: api,
            _composed: composed,
            _ownership: ownership,
        }
    }

    /// A person's press of Run now on `ticket`, on `host` (`None`: the
    /// default host), recorded as the product records it.
    pub async fn press(&mut self, ticket: &Ticket, host: Option<&str>) -> LaunchPolicyDecision {
        self.record_launch(ticket, host, CallerScope::RunNow).await
    }

    pub async fn replace(&mut self, ticket: &Ticket, host: &str) -> LaunchPolicyDecision {
        self.record_launch(ticket, Some(host), CallerScope::Subtree)
            .await
    }

    async fn record_launch(
        &mut self,
        ticket: &Ticket,
        host: Option<&str>,
        caller_scope: CallerScope,
    ) -> LaunchPolicyDecision {
        self.presses += 1;
        let claude = self.settings.provider == "claude";
        let decision = LaunchPolicyDecision {
            chat_environment_id: None,
            version: 3,
            decision_id: format!("p3-decision-{}-{}", ticket.seq, self.presses),
            policy_identity: "binding:1".to_owned(),
            policy_version: 1,
            caller_scope,
            idempotency_key: format!("p3-{}-{}", ticket.seq, self.presses),
            handoff: false,
            host: host.map(str::to_owned),
            task_id: ticket.task_id.to_owned(),
            project_id: PROJECT.to_owned(),
            issue_type_id: fixture::ISSUE_TYPE.to_owned(),
            state_id: fixture::TODO.to_owned(),
            state_name: Some("Todo".to_owned()),
            prompt: "Reply with the single word OK. Do not call any tool.".to_owned(),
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
        };
        record(&self.database, &decision)
            .await
            .expect("record the press")
    }

    pub async fn deliver(&self, decision: &LaunchPolicyDecision) -> Result<LaunchedRun, String> {
        execute_launch_delivery(&self.database, &self.launch, &self.cleanup, decision).await
    }

    /// Delivers, waiting out `chat_host_unavailable` while recovery's first
    /// reconcile runs (D-30); answers every refusal seen on the way.
    pub async fn deliver_when_ready(
        &self,
        decision: &LaunchPolicyDecision,
    ) -> (Vec<String>, Result<LaunchedRun, String>) {
        let mut refusals = Vec::new();
        for _ in 0..90 {
            match self.deliver(decision).await {
                Err(code) if code == "chat_host_unavailable" => {
                    if refusals.last() != Some(&code) {
                        refusals.push(code);
                    }
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
                outcome => return (refusals, outcome),
            }
        }
        (refusals, Err("chat_host_unavailable".to_owned()))
    }

    pub async fn text(&self, sql: &str, value: &str) -> Option<String> {
        self.database
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                sql,
                [value.into()],
            ))
            .await
            .ok()
            .flatten()
            .and_then(|row| row.try_get_by_index::<Option<String>>(0).ok())
            .flatten()
    }

    pub async fn count(&self, sql: &str) -> i64 {
        self.database
            .query_one_raw(Statement::from_string(DbBackend::Sqlite, sql))
            .await
            .ok()
            .flatten()
            .and_then(|row| row.try_get_by_index::<i64>(0).ok())
            .unwrap_or(-1)
    }

    /// Waits until the run has a thread, or answers what the run says.
    pub async fn wait_thread(&self, run: &str) -> Result<String, Option<String>> {
        for _ in 0..240 {
            let thread = self
                .text("SELECT t3_thread_id FROM agent_runs WHERE id = ?", run)
                .await;
            if let Some(thread) = thread {
                return Ok(thread);
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        Err(self
            .text("SELECT error FROM agent_runs WHERE id = ?", run)
            .await)
    }

    pub async fn server_of(&self, run: &str) -> Option<String> {
        self.text(
            "SELECT server_name FROM t3_run_servers WHERE agent_run_id = ?",
            run,
        )
        .await
    }

    pub async fn cleanup_state(&self, run: &str) -> Option<String> {
        self.text(
            "SELECT state FROM t3_cleanup_journal WHERE agent_run_id = ?",
            run,
        )
        .await
    }

    pub async fn stop_watcher(&mut self) {
        if let Some(watcher) = self.watcher.take() {
            watcher.shutdown().await;
        }
    }

    /// Starts the chat watcher again after [`Harness::stop_watcher`].
    pub fn start_watcher(&mut self) {
        if self.watcher.is_none() {
            self.watcher = Some(ChatWatcherRuntime::start(
                self._host.clone(),
                self.supervisor.subscribe_status(),
            ));
        }
    }

    /// Waits until the run's cleanup is confirmed, or answers the last state.
    pub async fn wait_cleanup_confirmed(&self, run: &str) -> Option<String> {
        let mut state = None;
        for _ in 0..240 {
            state = self.cleanup_state(run).await;
            if state.as_deref() == Some("confirmed") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        state
    }

    /// Asks the chat host to confirm the run's end now, as a delivery does,
    /// and answers what it said.
    pub async fn end_and_confirm(&self, run: &str) -> String {
        use ticketry_launch::RunHost;
        format!("{:?}", self._host.end_and_confirm(run).await)
    }

    /// Whether the run's stored T3 environment is the running sidecar's.
    pub async fn environment_matches(&self, run: &str) -> Option<bool> {
        let stored = self
            .text("SELECT t3_environment_id FROM agent_runs WHERE id = ?", run)
            .await?;
        use ticketry_chat_host::ChatEndpoint;
        let endpoint = self.supervisor.endpoint()?;
        Some(endpoint.environment_id() == stored)
    }

    /// The run's cleanup attempts so far.
    pub async fn cleanup_attempts(&self, run: &str) -> Option<String> {
        self.text(
            "SELECT CAST(attempts AS TEXT) FROM t3_cleanup_journal WHERE agent_run_id = ?",
            run,
        )
        .await
    }

    /// The run's server row: registered and removed, as `yes` or `no`.
    pub async fn server_row(&self, run: &str) -> Option<String> {
        self.text(
            "SELECT CASE WHEN registered_at IS NULL THEN 'unregistered' ELSE 'registered' END \
             || '/' || CASE WHEN removed_at IS NULL THEN 'not_removed' ELSE 'removed' END \
             FROM t3_run_servers WHERE agent_run_id = ?",
            run,
        )
        .await
    }

    /// The run's launch command once T3 has answered it, or the last state.
    pub async fn wait_launched(&self, run: &str) -> Option<String> {
        let mut state = None;
        for _ in 0..240 {
            state = self
                .text(
                    "SELECT state FROM t3_thread_commands WHERE agent_run_id = ? \
                     AND kind = 'launch_thread' ORDER BY rowid LIMIT 1",
                    run,
                )
                .await;
            if state.as_deref().is_some_and(|state| state != "pending") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        state
    }

    /// Stops everything, the sidecar included: the supervisor leaves it
    /// running, so the gate stops its own verified listener.
    pub async fn shutdown(mut self) {
        self.stop_watcher().await;
        self.supervisor.shutdown().await;
        self.mcp.shutdown().await;
        if let Err(error) = super::sidecar::kill_scratch_sidecar(&self.settings) {
            eprintln!("P3-LIVE sidecar-stop {error}");
        }
    }
}
