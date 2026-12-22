//! A ticket run prepared for the chat host: refusals write nothing, a Ready
//! host receives one start with the ticket material, only a refused start
//! is an error, and the lease is the chat lease and is never revived.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use sea_orm::{ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, Statement};
use ticketry_launch::{
    ChatHostSlot, ChatStartRequest, CreateTerminalSession, Delivery, RunHost, RunHostError,
    RunStanding, TerminalLaunchError, TerminalLaunchKind,
};
use ticketry_runs::{LaunchIntent, LaunchPreparationParticipant, RunsPersistenceError};
use ticketry_terminal::{
    TerminalLaunchCheckpoint, TerminalLaunchRuntime, TerminalLaunchService,
    TerminalRuntimeObservation,
};
use ticketry_work_management::{CallerScope, LaunchPolicyDecision, ModuleLinkInput};

use super::execution_legacy_fixture::{self, CLAIMED_CHILD, MODULE, PROJECT};

struct UnusedRuntime;

#[async_trait]
impl TerminalLaunchRuntime for UnusedRuntime {
    async fn observe(&self, _agent_run_id: &str) -> TerminalRuntimeObservation {
        TerminalRuntimeObservation::Missing
    }

    async fn materialize_and_create(
        &self,
        _material: &ticketry_entities::launch_material::Model,
        _checkpoint: &dyn TerminalLaunchCheckpoint,
    ) -> Result<(), TerminalLaunchError> {
        unreachable!("a chat ticket never opens a terminal")
    }
}

#[derive(Default)]
struct FakeChatHost {
    accepting: AtomicBool,
    starts: Mutex<Vec<ChatStartRequest>>,
    /// What `start` answers instead of `Ok`.
    answer: Mutex<Option<RunHostError>>,
}

#[async_trait]
impl LaunchPreparationParticipant for FakeChatHost {
    async fn prepare_in(
        &self,
        _transaction: &DatabaseTransaction,
        _intent: &LaunchIntent,
        _reused: bool,
    ) -> Result<(), RunsPersistenceError> {
        Ok(())
    }
}

#[async_trait]
impl RunHost for FakeChatHost {
    fn is_ready(&self) -> bool {
        true
    }
    fn accepts_ticket_launches(&self) -> bool {
        self.accepting.load(Ordering::SeqCst)
    }
    fn preparation_participant(&self) -> Result<&dyn LaunchPreparationParticipant, RunHostError> {
        Ok(self)
    }
    async fn start(&self, request: ChatStartRequest) -> Result<(), RunHostError> {
        self.starts.lock().unwrap().push(request);
        self.answer.lock().unwrap().clone().map_or(Ok(()), Err)
    }
    async fn end_and_confirm(&self, _run: &str) -> Result<(), RunHostError> {
        Ok(())
    }
    async fn live_runs(&self, _work_item: &str) -> Result<Vec<String>, RunHostError> {
        Ok(Vec::new())
    }
    async fn standing(&self, _run: &str) -> Result<RunStanding, RunHostError> {
        Ok(RunStanding::Ended)
    }
    async fn deliver(&self, _: &str, _: &str, _key: &str) -> Result<Delivery, RunHostError> {
        Err(RunHostError::Unsupported)
    }
}

fn decision(provider: &str, profile: Option<&str>) -> LaunchPolicyDecision {
    LaunchPolicyDecision {
        version: 3,
        decision_id: "decision-chat-1".to_owned(),
        policy_identity: "binding:1".to_owned(),
        policy_version: 7,
        caller_scope: CallerScope::RunNow,
        idempotency_key: "chat-request".to_owned(),
        handoff: false,
        host: None,
        task_id: CLAIMED_CHILD.to_owned(),
        project_id: PROJECT.to_owned(),
        issue_type_id: "00000000000000000000000000089304".to_owned(),
        state_id: "00000000000000000000000000089302".to_owned(),
        state_name: Some("Todo".to_owned()),
        prompt: "Implement this Story.".to_owned(),
        required_skills: Vec::new(),
        stage_skills: Vec::new(),
        provider: provider.to_owned(),
        pipeline: None,
        profile: profile.map(str::to_owned),
        model: Some("slice6-model".to_owned()),
        reasoning: Some("low".to_owned()),
        module_link: ModuleLinkInput {
            module_id: MODULE.to_owned(),
            path: None,
        },
    }
}

fn request(decision: &LaunchPolicyDecision) -> CreateTerminalSession {
    CreateTerminalSession {
        client_request_id: decision.decision_id.clone(),
        project_id: decision.project_id.clone(),
        issue_id: decision.task_id.clone(),
        module_id: decision.module_link.module_id.clone(),
        target_id: decision.task_id.clone(),
        kind: TerminalLaunchKind::Task,
        provider: Some(decision.provider.clone()),
        profile: decision.profile.clone(),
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
    }
}

struct Fixture {
    _directory: tempfile::TempDir,
    _worktree: tempfile::TempDir,
    database: DatabaseConnection,
    host: Arc<FakeChatHost>,
    service: TerminalLaunchService,
}

async fn fixture() -> Fixture {
    let directory = tempfile::tempdir().unwrap();
    let worktree = tempfile::tempdir().unwrap();
    execution_legacy_fixture::provision_current(directory.path()).await;
    ticketry_runs::adopt(directory.path()).await.unwrap();
    ticketry_terminal::adopt_terminal_persistence(directory.path())
        .await
        .unwrap();
    let database = ticketry_work_management::open_for_commands(&directory.path().join("state.db"))
        .await
        .unwrap();
    ticketry_work_management::install_workspace_tab_order_schema(&database)
        .await
        .unwrap();
    ticketry_work_management::install_module_presentation_schema(&database)
        .await
        .unwrap();
    ticketry_work_management::install_sprint_schema(&database)
        .await
        .unwrap();
    ticketry_work_management::install_sprint_rank_schema(&database)
        .await
        .unwrap();
    ticketry_workspace_runtime::install_pull_request_url_migration(&database)
        .await
        .unwrap();
    ticketry_work_management::install_module_links_schema(&database)
        .await
        .unwrap();
    // The adopted project row predates the onboarding column the entity
    // contract reads.
    database
        .execute_unprepared(
            "ALTER TABLE worktracker_project ADD COLUMN onboarding_required boolean NOT NULL DEFAULT 0",
        )
        .await
        .unwrap();
    ticketry_work_management::ModuleLinkStore::new(database.clone())
        .set(MODULE, &directory.path().display().to_string())
        .await
        .unwrap();
    let folder = worktree.path().canonicalize().unwrap();
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE worktrees SET path = ?, repo_root = ? WHERE id = 'worktree-893'",
            [
                folder.display().to_string().into(),
                directory.path().display().to_string().into(),
            ],
        ))
        .await
        .unwrap();
    let host = Arc::new(FakeChatHost::default());
    let slot = ChatHostSlot::new();
    slot.install(host.clone());
    let service =
        TerminalLaunchService::new(database.clone(), Arc::new(UnusedRuntime)).with_chat_host(slot);
    Fixture {
        _directory: directory,
        _worktree: worktree,
        database,
        host,
        service,
    }
}

async fn count(database: &DatabaseConnection, table: &str) -> i64 {
    database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            format!("SELECT COUNT(*) AS count FROM {table}"),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<i64>("", "count")
        .unwrap()
}

/// The claimed child's Work Item name, as the fixture seeded it.
async fn child_name(database: &DatabaseConnection) -> String {
    database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT name FROM worktracker_issue WHERE id = ?",
            [CLAIMED_CHILD.replace('-', "").into()],
        ))
        .await
        .unwrap()
        .expect("the claimed child's Work Item")
        .try_get::<String>("", "name")
        .unwrap()
}

async fn rename_child(database: &DatabaseConnection, name: &str) {
    let renamed = database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE worktracker_issue SET name = ? WHERE id = ?",
            [name.into(), CLAIMED_CHILD.replace('-', "").into()],
        ))
        .await
        .unwrap();
    assert_eq!(renamed.rows_affected(), 1);
}

async fn written(database: &DatabaseConnection) -> (i64, i64) {
    (
        count(database, "runs_launch_effects").await,
        count(database, "terminal_launch_material").await,
    )
}

mod chat_ticket_launch {
    use super::*;

    #[tokio::test]
    async fn a_service_without_a_slot_has_no_host() {
        let fixture = fixture().await;
        let bare = TerminalLaunchService::new(fixture.database.clone(), Arc::new(UnusedRuntime));
        assert!(bare.chat_host().host().is_none());
        assert!(fixture.service.chat_host().host().is_some());
    }

    #[tokio::test]
    async fn a_host_that_does_not_accept_tickets_refuses_before_anything_is_written() {
        let fixture = fixture().await;
        let decision = decision("codex", None);
        let before = written(&fixture.database).await;
        let refused = fixture
            .service
            .prepare_chat_ticket(request(&decision), &decision, None)
            .await
            .unwrap_err();
        assert_eq!(refused.code_str(), "chat_host_unavailable");
        assert_eq!(written(&fixture.database).await, before);
    }

    #[tokio::test]
    async fn chat_material_refusals_keep_their_codes_and_write_nothing() {
        let fixture = fixture().await;
        fixture.host.accepting.store(true, Ordering::SeqCst);
        let before = written(&fixture.database).await;
        for (decision, code) in [
            (decision("codex", Some("fast")), "chat_profile_unsupported"),
            (decision("gemini", None), "chat_provider_unsupported"),
        ] {
            let refused = fixture
                .service
                .prepare_chat_ticket(request(&decision), &decision, None)
                .await
                .unwrap_err();
            assert_eq!(refused.code_str(), code);
        }
        assert_eq!(written(&fixture.database).await, before);
    }

    #[tokio::test]
    async fn a_ready_host_receives_one_start_with_the_ticket_material() {
        let fixture = fixture().await;
        fixture.host.accepting.store(true, Ordering::SeqCst);
        let decision = decision("codex", None);
        let prepared = fixture
            .service
            .prepare_chat_ticket(request(&decision), &decision, None)
            .await
            .unwrap();
        assert_eq!(prepared.lease_seconds, 240);
        let launched = fixture
            .service
            .start_chat_ticket(prepared.clone())
            .await
            .unwrap();
        assert_eq!(launched.agent_run_id, prepared.agent_run_id);
        assert_eq!(launched.provider, "codex");
        let starts = fixture.host.starts.lock().unwrap().clone();
        assert_eq!(starts.len(), 1);
        let start = &starts[0];
        assert_eq!(start.model.as_deref(), Some("slice6-model"));
        let ticket = start.ticket.clone().expect("ticket material");
        assert_eq!(ticket.key, "T893-893");
        assert_eq!(ticket.name, child_name(&fixture.database).await);
        assert_eq!(ticket.state_name, "Todo");
        assert_eq!(ticket.branch, "ticketry-893");
        assert_eq!(ticket.reasoning.as_deref(), Some("low"));
        assert!(!start.worktree_path.is_empty());
        assert_eq!(start.prompt, "Implement this Story.");
    }

    /// The name is captured at preparation: a rename before the start, or
    /// between a start and its resend, never reaches the ticket material, so
    /// the journalled `thread.create` title cannot change mid-launch.
    #[tokio::test]
    async fn a_rename_after_preparation_does_not_change_the_ticket_material() {
        let fixture = fixture().await;
        fixture.host.accepting.store(true, Ordering::SeqCst);
        let decision = decision("codex", None);
        let original = child_name(&fixture.database).await;
        let prepared = fixture
            .service
            .prepare_chat_ticket(request(&decision), &decision, None)
            .await
            .unwrap();
        rename_child(&fixture.database, "Renamed mid-launch").await;
        fixture
            .service
            .start_chat_ticket(prepared.clone())
            .await
            .unwrap();
        rename_child(&fixture.database, "Renamed again").await;
        fixture.service.start_chat_ticket(prepared).await.unwrap();
        let starts = fixture.host.starts.lock().unwrap().clone();
        assert_eq!(starts.len(), 2);
        for start in &starts {
            let ticket = start.ticket.as_ref().expect("ticket material");
            assert_eq!(ticket.name, original);
        }
        assert_eq!(starts[0], starts[1], "a resend carries the same material");
    }

    /// Once the lease is held, recovery sends or settles the launch, so a
    /// start that is not refused is a launching run, even with no host.
    #[tokio::test]
    async fn only_a_refused_start_is_an_error() {
        let fixture = fixture().await;
        fixture.host.accepting.store(true, Ordering::SeqCst);
        let decision = decision("codex", None);
        let prepared = fixture
            .service
            .prepare_chat_ticket(request(&decision), &decision, None)
            .await
            .unwrap();
        let storage = RunHostError::Storage {
            message: "busy".into(),
        };
        for answer in [RunHostError::Unavailable, storage] {
            *fixture.host.answer.lock().unwrap() = Some(answer);
            let started = fixture.service.start_chat_ticket(prepared.clone()).await;
            assert_eq!(started.unwrap().agent_run_id, prepared.agent_run_id);
        }
        let bare = TerminalLaunchService::new(fixture.database.clone(), Arc::new(UnusedRuntime));
        assert!(bare.start_chat_ticket(prepared.clone()).await.is_ok());
        let refused = RunHostError::Rejected {
            message: "no".into(),
        };
        *fixture.host.answer.lock().unwrap() = Some(refused);
        assert!(fixture.service.start_chat_ticket(prepared).await.is_err());
    }

    #[tokio::test]
    async fn the_lease_is_renewed_while_held_and_never_revived() {
        let fixture = fixture().await;
        fixture.host.accepting.store(true, Ordering::SeqCst);
        let decision = decision("claude", None);
        let decision = LaunchPolicyDecision {
            model: None,
            ..decision
        };
        let prepared = fixture
            .service
            .prepare_chat_ticket(request(&decision), &decision, None)
            .await
            .unwrap();
        fixture.service.renew_chat_ticket(&prepared).await.unwrap();
        fixture
            .database
            .execute_unprepared(
                "UPDATE runs_launch_effects SET lease_expires_at = '2000-01-01 00:00:00'",
            )
            .await
            .unwrap();
        let lost = fixture
            .service
            .renew_chat_ticket(&prepared)
            .await
            .unwrap_err();
        assert_eq!(lost.code_str(), "terminal_launch_busy");
    }
}
