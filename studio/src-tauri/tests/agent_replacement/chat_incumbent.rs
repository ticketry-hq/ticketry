//! Replacement across hosts: a live chat agent is ended and its host must
//! confirm its T3 work stopped before the next agent starts. One that does
//! not confirm settles `previous_run_unconfirmed`, and the retry starts the
//! next agent once the host confirms.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use sea_orm::{ConnectionTrait, DatabaseTransaction, EntityTrait};
use ticketry_entities::{agent_run, automation_attempt};
use ticketry_launch::{
    ChatHostSlot, ChatStartRequest, Delivery, RunHost, RunHostError, RunStanding,
};
use ticketry_runs::{LaunchIntent, LaunchPreparationParticipant, RunsPersistenceError};
use ticketry_terminal::{CleanupRuntimeObservation, TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::CallerScope;

use super::common::terminal_lifecycle_harness::{TerminalLifecycleHarness, TASK_ID, TASK_RUN_ID};
use super::common::terminal_reconciliation_runtime::ScriptedRuntime;
use super::{recorded_decision, seed_attempt, ROOT_ATTEMPT, TRANSITION};

const CHAT_RUN: &str = "chat-incumbent";

/// A Ready chat host whose ends confirm unless held; each end records the
/// terminal runtime's events at that moment, so a test sees what had
/// started before the confirmation.
struct ConfirmingChatHost {
    runtime: Arc<ScriptedRuntime>,
    held: Mutex<HashSet<String>>,
    ended: AtomicBool,
    ends: Mutex<Vec<(String, Vec<String>)>>,
}

#[async_trait]
impl LaunchPreparationParticipant for ConfirmingChatHost {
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
impl RunHost for ConfirmingChatHost {
    fn is_ready(&self) -> bool {
        true
    }
    fn preparation_participant(&self) -> Result<&dyn LaunchPreparationParticipant, RunHostError> {
        Ok(self)
    }
    async fn start(&self, _request: ChatStartRequest) -> Result<(), RunHostError> {
        Err(RunHostError::Unsupported)
    }
    async fn end_and_confirm(&self, run: &str) -> Result<(), RunHostError> {
        self.ends
            .lock()
            .unwrap()
            .push((run.to_owned(), self.runtime.events()));
        if self.held.lock().unwrap().contains(run) {
            return Err(RunHostError::Pending {
                message: "the thread did not go idle".to_owned(),
            });
        }
        self.ended.store(true, Ordering::SeqCst);
        Ok(())
    }
    async fn live_runs(&self, _work_item: &str) -> Result<Vec<String>, RunHostError> {
        Ok(Vec::new())
    }
    async fn standing(&self, _run: &str) -> Result<RunStanding, RunHostError> {
        Ok(if self.ended.load(Ordering::SeqCst) {
            RunStanding::Ended
        } else {
            RunStanding::Ending
        })
    }
    async fn deliver(&self, _: &str, _: &str, _key: &str) -> Result<Delivery, RunHostError> {
        Err(RunHostError::Unsupported)
    }
}

#[tokio::test]
async fn an_unconfirmed_chat_incumbent_blocks_the_start_until_its_host_confirms() {
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed_attempt(&database).await;
    ticketry_runs::install_chat_journal_schema(&database)
        .await
        .unwrap();
    // The decision names the task hyphenated; the run row holds the compact
    // id its foreign key requires (D-15: the seam matches both).
    database
        .execute_unprepared(&format!(
            "INSERT INTO agent_runs (id,ticket_seq,status,started_at,cwd,lifecycle_state,\
             lifecycle_updated_at,scope,issue_id,agent,host,workflow_chat) VALUES ('{CHAT_RUN}',865,'running',\
             '2026-08-19T12:00:00Z','/tmp','working','2026-08-19T12:00:00Z','task','{}',\
             'claude','t3_thread',1)",
            super::compact(TASK_ID)
        ))
        .await
        .unwrap();
    let runtime = Arc::new(ScriptedRuntime::default());
    runtime.set(TASK_RUN_ID, [CleanupRuntimeObservation::Running]);
    let host = Arc::new(ConfirmingChatHost {
        runtime: runtime.clone(),
        held: Mutex::new(HashSet::from([CHAT_RUN.to_owned()])),
        ended: AtomicBool::new(false),
        ends: Mutex::new(Vec::new()),
    });
    let slot = ChatHostSlot::new();
    slot.install(host.clone());
    let launch = TerminalLaunchService::new(database.clone(), runtime.clone()).with_chat_host(slot);
    let cleanup = TerminalCleanupService::new(database.clone(), runtime.clone());
    let first = recorded_decision(
        &database,
        CallerScope::AutoStart,
        TRANSITION,
        super::DECISION,
        harness.data_directory(),
        false,
        "Continue the task.",
        None,
        "codex",
    )
    .await;

    assert_eq!(
        ticketry_agent_execution::execute_launch_delivery(&database, &launch, &cleanup, &first)
            .await
            .unwrap_err(),
        "previous_run_unconfirmed"
    );
    // The terminal incumbent was ended too, and nothing started.
    assert_eq!(runtime.events(), [format!("kill:{TASK_RUN_ID}")]);
    let chat_run = agent_run::Entity::find_by_id(CHAT_RUN)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert!(chat_run.ended_at.is_some(), "the end is recorded first");
    let failed = automation_attempt::Entity::find_by_id(ROOT_ATTEMPT)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(failed.status, "failed");
    assert!(failed.retryable);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(failed.error_details.as_deref().unwrap())
            .unwrap()["code"],
        "previous_run_unconfirmed"
    );

    host.held.lock().unwrap().clear();
    let retry = ticketry_runs::RunsServices::new(database.clone())
        .attempts()
        .retry(ROOT_ATTEMPT)
        .await
        .unwrap();
    let retry_decision = recorded_decision(
        &database,
        CallerScope::Retry,
        &retry.attempt_id,
        "d2000000000000000000000000000002",
        harness.data_directory(),
        false,
        "Continue the task.",
        None,
        "codex",
    )
    .await;
    let fresh = ticketry_agent_execution::execute_launch_delivery(
        &database,
        &launch,
        &cleanup,
        &retry_decision,
    )
    .await
    .unwrap();

    let ends = host.ends.lock().unwrap().clone();
    assert_eq!(ends.len(), 2, "the ended run is taken up again: {ends:?}");
    assert!(ends.iter().all(|(run, _)| run == CHAT_RUN));
    assert!(
        ends[1].1.iter().all(|event| !event.starts_with("launch:")),
        "the next agent starts only after the confirmation"
    );
    assert_eq!(
        runtime.events().last(),
        Some(&format!("launch:{}", fresh.agent_run_id))
    );
}
