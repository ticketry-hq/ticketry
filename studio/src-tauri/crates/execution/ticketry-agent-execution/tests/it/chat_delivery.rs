//! A ticket stage run delivered to the chat host (D-9, D-10, D-11, D-29).
//! This module holds the delivery fixture; its tests are split by concern:
//! which host takes a run (`chat_delivery_hosts.rs`) and which role each
//! run takes beside the others (`chat_delivery_roles.rs`).

use std::sync::Arc;

#[path = "chat_closed_reopen.rs"]
mod closed_reopen;
#[path = "chat_delivery_hosts.rs"]
mod hosts;
#[path = "chat_delivery_roles.rs"]
mod roles;

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};
use ticketry_agent_execution::{execute_launch_delivery as execute, LaunchedRun};
use ticketry_launch::{ChatHostSlot, RunStanding};
use ticketry_terminal::{TerminalCleanupRuntime, TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::{record, LaunchPolicyDecision};

use super::chat_host_fake::{down_slot, ready_slot, FakeChatRunHost};
use super::launch_delivery::execution_legacy_fixture::CLAIMED_CHILD;
use super::launch_delivery::{count, decision, SettlingCleanupRuntime};
use super::launch_delivery_routing::{delivery_store, StartingRuntime};

pub(super) const INCUMBENT: &str = "chat-incumbent";

pub(super) struct ChatDelivery {
    _directory: tempfile::TempDir,
    worktree: tempfile::TempDir,
    pub(super) database: DatabaseConnection,
    pub(super) host: Arc<FakeChatRunHost>,
    /// The terminal runtime a Terminal destination starts in.
    pub(super) runtime: Arc<StartingRuntime>,
    pub(super) launch: TerminalLaunchService,
    cleanup: TerminalCleanupService,
}

impl ChatDelivery {
    /// A delivery store whose task has a real worktree, with `slot` as the
    /// launch service's chat host.
    pub(super) async fn with(chat: (ChatHostSlot, Arc<FakeChatRunHost>)) -> Self {
        Self::with_cleanup(chat, Arc::new(SettlingCleanupRuntime)).await
    }

    /// As [`Self::with`], with `cleanup` ending the item's terminal agents.
    pub(super) async fn with_cleanup(
        (slot, host): (ChatHostSlot, Arc<FakeChatRunHost>),
        cleanup: Arc<dyn TerminalCleanupRuntime>,
    ) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let worktree = tempfile::tempdir().unwrap();
        let database = delivery_store(directory.path()).await;
        // The adopted project row predates the onboarding column the entity
        // contract reads; the chat ticket's key reads the project.
        let _ = database
            .execute_unprepared(
                "ALTER TABLE worktracker_project ADD COLUMN onboarding_required boolean \
                 NOT NULL DEFAULT 0",
            )
            .await;
        ticketry_runs::install_chat_journal_schema(&database)
            .await
            .unwrap();
        database
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "UPDATE worktrees SET path = ?, repo_root = ? WHERE id = 'worktree-893'",
                [
                    worktree
                        .path()
                        .canonicalize()
                        .unwrap()
                        .display()
                        .to_string()
                        .into(),
                    directory.path().display().to_string().into(),
                ],
            ))
            .await
            .unwrap();
        let runtime = Arc::new(StartingRuntime::default());
        let launch =
            TerminalLaunchService::new(database.clone(), runtime.clone()).with_chat_host(slot);
        let cleanup = TerminalCleanupService::new(database.clone(), cleanup);
        Self {
            _directory: directory,
            worktree,
            database,
            host,
            runtime,
            launch,
            cleanup,
        }
    }

    /// The folder the task's module is linked to: its checkout when the
    /// task has no worktree row.
    pub(super) fn module_folder(&self) -> &std::path::Path {
        self._directory.path()
    }

    /// Drops the task's worktree row, so its runs resolve the module folder.
    pub(super) async fn without_worktree(&self) {
        self.database
            .execute_unprepared("DELETE FROM worktrees WHERE id = 'worktree-893'")
            .await
            .unwrap();
    }

    pub(super) async fn default_host(&self, host: &str) {
        self.database
            .execute_unprepared(&format!(
                "INSERT INTO app_settings (scope, \"key\", value, updated_at) VALUES \
                 ('host', 'instant_launch', '{{\"initial_prompt\":\"\",\"auto_close\":false,\
                 \"default_host\":\"{host}\"}}', CURRENT_TIMESTAMP)"
            ))
            .await
            .unwrap();
    }

    /// A live chat run on the task, Live in the fake host.
    pub(super) async fn incumbent(&self) {
        self.database
            .execute_unprepared(&format!(
                "INSERT INTO agent_runs (id,ticket_seq,status,started_at,cwd,scope,issue_id,\
                 agent,host,workflow_chat) VALUES ('{INCUMBENT}',9101,'running','2026-12-08T09:00:00Z',\
                 '/tmp','task','{CLAIMED_CHILD}','claude','t3_thread',1)"
            ))
            .await
            .unwrap();
        self.host.set_standing(INCUMBENT, RunStanding::Live);
    }

    pub(super) async fn recorded(
        &self,
        host: Option<&str>,
        profile: Option<&str>,
    ) -> LaunchPolicyDecision {
        let decision = LaunchPolicyDecision {
            chat_environment_id: None,
            host: host.map(str::to_owned),
            profile: profile.map(str::to_owned),
            ..decision()
        };
        record(&self.database, &decision).await.unwrap()
    }

    async fn record_user_start(
        &self,
        id: &str,
        scope: ticketry_work_management::CallerScope,
    ) -> LaunchPolicyDecision {
        record(
            &self.database,
            &LaunchPolicyDecision {
                chat_environment_id: None,
                decision_id: id.to_owned(),
                idempotency_key: format!("request-{id}"),
                caller_scope: scope,
                host: Some("t3_thread".to_owned()),
                ..decision()
            },
        )
        .await
        .unwrap()
    }

    async fn workflow_role(&self, run_id: &str) -> bool {
        use sea_orm::EntityTrait;
        ticketry_entities::agent_run::Entity::find_by_id(run_id)
            .one(&self.database)
            .await
            .unwrap()
            .unwrap()
            .workflow_chat
    }

    pub(super) async fn deliver(
        &self,
        decision: &LaunchPolicyDecision,
    ) -> Result<LaunchedRun, String> {
        execute(&self.database, &self.launch, &self.cleanup, decision).await
    }

    pub(super) async fn delivered(&self, decision: &LaunchPolicyDecision) -> bool {
        count(
            &self.database,
            &format!(
                "SELECT COUNT(*) AS count FROM ticketry_launchpolicydecision \
                 WHERE decision_id = '{}' AND delivered_at IS NOT NULL",
                decision.decision_id
            ),
        )
        .await
            == 1
    }

    pub(super) async fn ended(&self, run: &str) -> bool {
        count(
            &self.database,
            &format!(
                "SELECT COUNT(*) AS count FROM agent_runs WHERE id = '{run}' \
                 AND ended_at IS NOT NULL"
            ),
        )
        .await
            == 1
    }
}
