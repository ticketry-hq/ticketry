//! A ticket stage run delivered to the chat host (D-9, D-10, D-11, D-29):
//! one start in the task's worktree when the host takes it; a host that
//! cannot take it, or material it cannot run, leaves the incumbent live; an
//! incumbent that will not end settles the destination unsent. The decision
//! is delivered exactly once on every path.

use std::sync::Arc;

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};
use ticketry_agent_execution::{execute_launch_delivery as execute, LaunchedRun};
use ticketry_launch::{ChatHostSlot, RunStanding};
use ticketry_runs::RunHostKind;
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
                 agent,host) VALUES ('{INCUMBENT}',9101,'running','2026-12-08T09:00:00Z',\
                 '/tmp','task','{CLAIMED_CHILD}','claude','t3_thread')"
            ))
            .await
            .unwrap();
        self.host.set_standing(INCUMBENT, RunStanding::Live);
    }

    pub(super) async fn recorded(&self, host: Option<&str>, profile: Option<&str>) -> LaunchPolicyDecision {
        let decision = LaunchPolicyDecision {
            host: host.map(str::to_owned),
            profile: profile.map(str::to_owned),
            ..decision()
        };
        record(&self.database, &decision).await.unwrap()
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

#[tokio::test]
async fn a_chat_run_starts_once_in_the_task_worktree() {
    let chat = ChatDelivery::with(ready_slot()).await;
    let decision = chat.recorded(Some("t3_thread"), None).await;

    let launched = chat.deliver(&decision).await.unwrap();

    assert_eq!(launched.host, RunHostKind::T3Thread);
    assert_eq!(launched.provider.as_deref(), Some("codex"));
    let starts = chat.host.started();
    assert_eq!(starts.len(), 1);
    let ticket = starts[0].ticket.clone().expect("a ticket start");
    // The host titles the thread '<KEY> · <name> · <state>' from these.
    assert_eq!(
        (ticket.key.as_str(), ticket.state_name.as_str()),
        ("T893-893", "Todo")
    );
    assert!(!ticket.name.trim().is_empty(), "the Work Item's name");
    assert_eq!(
        ticketry_launch::ticket_thread_title(&ticket.key, &ticket.name, &ticket.state_name),
        format!(
            "T893-893 · {} · Todo",
            ticket.name.split_whitespace().collect::<Vec<_>>().join(" ")
        ),
    );
    assert_eq!(
        starts[0].worktree_path,
        chat.worktree
            .path()
            .canonicalize()
            .unwrap()
            .display()
            .to_string()
    );
    assert!(chat.delivered(&decision).await);
}

#[tokio::test]
async fn the_stored_default_sends_a_run_to_a_ready_chat_host() {
    let chat = ChatDelivery::with(ready_slot()).await;
    chat.default_host("t3_thread").await;
    let decision = chat.recorded(None, None).await;

    let launched = chat.deliver(&decision).await.unwrap();

    assert_eq!(launched.host, RunHostKind::T3Thread);
    assert_eq!(chat.host.started().len(), 1);
}

#[tokio::test]
async fn a_host_that_cannot_take_it_or_a_profile_leaves_the_incumbent_live() {
    for (slot, profile, code) in [
        (down_slot(), None, "chat_host_unavailable"),
        (ready_slot(), Some("fast"), "chat_profile_unsupported"),
    ] {
        let chat = ChatDelivery::with(slot).await;
        chat.incumbent().await;
        let decision = chat.recorded(Some("t3_thread"), profile).await;

        assert_eq!(chat.deliver(&decision).await, Err(code.to_owned()));

        assert!(!chat.ended(INCUMBENT).await, "{code}: incumbent still live");
        assert!(chat.host.ended().is_empty() && chat.host.started().is_empty());
        assert!(chat.delivered(&decision).await, "{code}: delivered once");
        // A replay finds it delivered: the reconciler never retries it.
        assert_eq!(
            count(
                &chat.database,
                "SELECT COUNT(*) AS count FROM runs_launch_effects"
            )
            .await,
            0,
            "{code}: nothing prepared"
        );
    }
}

#[tokio::test]
async fn an_incumbent_that_does_not_end_settles_the_destination_unsent() {
    let chat = ChatDelivery::with(ready_slot()).await;
    chat.incumbent().await;
    chat.host.hold(INCUMBENT);
    let decision = chat.recorded(Some("t3_thread"), None).await;

    assert_eq!(
        chat.deliver(&decision).await,
        Err("previous_run_unconfirmed".to_owned())
    );

    assert!(chat.host.started().is_empty(), "nothing sent");
    assert!(chat.delivered(&decision).await);
    assert_eq!(
        count(
            &chat.database,
            "SELECT COUNT(*) AS count FROM runs_launch_effects \
             WHERE state IN ('prepared', 'leased')"
        )
        .await,
        0,
        "the destination is settled, so recovery never starts it"
    );
}

/// An incumbent whose end takes as long as an idle wait (110 s in the gate;
/// a held end here): the lease outlasts it and the destination starts once.
#[tokio::test]
async fn a_slow_incumbent_is_replaced_and_the_destination_starts_once() {
    let chat = Arc::new(ChatDelivery::with(ready_slot()).await);
    chat.incumbent().await;
    let (entered, release) = chat.host.gate_next_end();
    let decision = chat.recorded(Some("t3_thread"), None).await;

    let delivering = {
        let chat = chat.clone();
        let decision = decision.clone();
        tokio::spawn(async move { chat.deliver(&decision).await })
    };
    entered.notified().await;
    assert!(chat.host.started().is_empty(), "no start before the end");
    release.notify_one();
    let launched = delivering.await.unwrap().unwrap();

    assert_eq!(launched.host, RunHostKind::T3Thread);
    assert_eq!(chat.host.ended(), [INCUMBENT]);
    assert_eq!(chat.host.started().len(), 1);
    assert!(chat.ended(INCUMBENT).await);
    assert!(chat.delivered(&decision).await);
}
