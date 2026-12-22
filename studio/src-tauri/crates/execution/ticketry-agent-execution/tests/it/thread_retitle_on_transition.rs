//! A ticket's live chat thread takes its new state as its title (CDN-3650).
//! Each committed move of a ticket with a live chat run asks the chat host
//! to rename that run's thread to `KEY · Name · State` once, from the
//! automation pass, ahead of the pass's deliveries. A handoff edge still
//! delivers its prompt; a move with no launch binding only renames. Ended
//! runs and Run presses ask for nothing, and a failed rename changes no
//! delivery or attempt. A move made while the run's thread is still being
//! created renames nothing until the create is accepted, then renames it to
//! the state the ticket has then (CDN-3652).

use std::sync::atomic::Ordering;
use std::sync::Arc;

use sea_orm::{ConnectionTrait, DatabaseConnection};
use ticketry_agent_execution::{launch_run_item, ExecutionReconciliationService};
use ticketry_launch::Delivery;
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::{
    create_transition, patch_launch_binding, transition, LaunchPolicyResolver, NewTransition,
    PatchLaunchBinding, PatchValue, TransitionOrigin, TransitionWorkItem,
};

use super::chat_host_fake::{ready_slot, FakeChatRunHost};
use super::launch_delivery::execution_legacy_fixture::{CLAIMED_CHILD as TASK, PROJECT};
use super::launch_delivery::{count, SettlingCleanupRuntime};
use super::launch_delivery_routing::{delivery_store, StartingRuntime};

pub(super) const CHAT_RUN: &str = "chat-live";
/// A second live chat run of the same ticket.
const SIBLING: &str = "chat-sibling";
pub(super) const IMPLEMENTATION: &str = "00000000000000000000000000089304";
pub(super) const TODO: &str = "00000000000000000000000000089302";
const MODEL: &str = "00000000000000000000000000089371";
/// A state whose edge from Todo is a handoff and whose binding auto-starts.
const BUILD: &str = "00000000000000000000000000089390";
/// A state with no launch binding.
pub(super) const DONE: &str = "00000000000000000000000000089391";

pub(super) struct Moves {
    directory: tempfile::TempDir,
    database: DatabaseConnection,
    pub(super) host: Arc<FakeChatRunHost>,
    pub(super) launch: TerminalLaunchService,
    pub(super) cleanup: TerminalCleanupService,
    pub(super) reconciliation: ExecutionReconciliationService,
}

impl Moves {
    /// The ticket `T893-893 · Child` in Todo, with a handoff edge to Build
    /// (bound, auto-start) and a plain edge to Done (unbound), its module
    /// linked to the store's folder, and a Ready chat host. No chat run yet.
    async fn start() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let database = delivery_store(directory.path()).await;
        ticketry_runs::install_chat_journal_schema(&database)
            .await
            .unwrap();
        ticketry_work_management::install_project_onboarding_schema(&database)
            .await
            .unwrap();
        ticketry_work_management::install_workflow_handoff_schema(&database)
            .await
            .unwrap();
        ticketry_work_management::install_launch_binding_profile_schema(&database)
            .await
            .unwrap();
        ticketry_work_management::install_launch_binding_stage_skills_schema(&database)
            .await
            .unwrap();
        ticketry_work_management::install_launch_binding_pipeline_schema(&database)
            .await
            .unwrap();
        database
            .execute_unprepared(&format!(
                "INSERT INTO worktracker_state
                    (id,name,\"group\",color,created_at,updated_at,project_id,sort_order,
                     is_protected)
                 VALUES
                    ('{BUILD}','Build','started','',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,
                     '{PROJECT}',2,0),
                    ('{DONE}','Done','completed','',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,
                     '{PROJECT}',3,0)"
            ))
            .await
            .unwrap();
        for (to, handoff) in [(BUILD, true), (DONE, false)] {
            create_transition(
                &database,
                NewTransition {
                    issue_type_id: IMPLEMENTATION.into(),
                    from_state_id: TODO.into(),
                    to_state_id: to.into(),
                    agent_allowed: true,
                    handoff,
                    workflow_revision: workflow_revision(&database).await,
                },
            )
            .await
            .unwrap();
        }
        patch_launch_binding(
            &database,
            PatchLaunchBinding {
                issue_type_id: IMPLEMENTATION.into(),
                state_id: BUILD.into(),
                workflow_revision: workflow_revision(&database).await,
                prompt: PatchValue::Value("Build this ticket.".into()),
                required_skills: PatchValue::Value(vec![]),
                stage_skills: PatchValue::Value(vec![]),
                pipeline: PatchValue::Null,
                profile: PatchValue::Null,
                model_id: PatchValue::Value(MODEL.into()),
                reasoning_id: PatchValue::Null,
                auto_start: PatchValue::Value(true),
                subtree_run_enabled: PatchValue::Value(false),
            },
        )
        .await
        .unwrap();
        let (slot, host) = ready_slot();
        let launch =
            TerminalLaunchService::new(database.clone(), Arc::new(StartingRuntime::default()))
                .with_chat_host(slot);
        let cleanup =
            TerminalCleanupService::new(database.clone(), Arc::new(SettlingCleanupRuntime));
        let reconciliation = ExecutionReconciliationService::with_cleanup(
            database.clone(),
            LaunchPolicyResolver::new(database.clone()),
            launch.clone(),
            cleanup.clone(),
        );
        Self {
            directory,
            database,
            host,
            launch,
            cleanup,
            reconciliation,
        }
    }

    /// As [`Self::start`], with a chat run in the module folder; `ended`
    /// records its end.
    pub(super) async fn with_chat(ended: bool) -> Self {
        let moves = Self::start().await;
        let folder = moves.directory.path().display();
        let ended_at = if ended { "CURRENT_TIMESTAMP" } else { "NULL" };
        moves
            .database
            .execute_unprepared(&format!(
                "INSERT INTO agent_runs (id, issue_id, agent, status, started_at, ended_at, \
                 scope, cwd, host, t3_thread_id) VALUES ('{CHAT_RUN}', '{TASK}', 'codex', \
                 'running', CURRENT_TIMESTAMP, {ended_at}, 'task', '{folder}', 't3_thread', \
                 'thread-1')"
            ))
            .await
            .unwrap();
        moves
    }

    pub(super) fn database(&self) -> &DatabaseConnection {
        &self.database
    }

    /// A person moves the ticket to `to`.
    pub(super) async fn move_to(&self, to: &str) {
        transition(
            self.database(),
            TransitionWorkItem {
                id: TASK.to_owned(),
                target_state_id: to.to_owned(),
                origin: TransitionOrigin::Human,
            },
            None,
        )
        .await
        .unwrap();
    }

    /// One automation pass; returns the runs it asked to rename.
    pub(super) async fn pass(&self) -> Vec<String> {
        self.pass_with_awaiting().await.0
    }

    /// One automation pass; returns the runs it asked to rename and the
    /// runs it left for their threads to be created.
    async fn pass_with_awaiting(&self) -> (Vec<String>, Vec<String>) {
        let report = self.reconciliation.reconcile_automation(128).await;
        assert!(report.diagnostics.is_empty(), "{report:?}");
        (report.thread_renames, report.thread_renames_awaiting)
    }

    /// The texts the chat was sent as follow-ups, in order.
    fn sent(&self) -> Vec<String> {
        self.host
            .deliveries
            .lock()
            .unwrap()
            .iter()
            .map(|(run, text, _)| {
                assert_eq!(run, CHAT_RUN);
                text.clone()
            })
            .collect()
    }

    /// Whether the ticket's Automation Attempt settled as a continued handoff
    /// into the chat, as a Sent follow-up settles it.
    async fn attempt_continued(&self) -> bool {
        count(
            self.database(),
            &format!(
                "SELECT COUNT(*) AS count FROM automation_attempts WHERE issue_id = '{TASK}' \
                 AND status = 'succeeded' AND delivery_mode = 'continued' \
                 AND agent_run_id = '{CHAT_RUN}'"
            ),
        )
        .await
            == 1
    }
}

pub(super) async fn workflow_revision(database: &DatabaseConnection) -> i32 {
    let revision = count(
        database,
        &format!(
            "SELECT workflow_revision AS count FROM worktracker_issuetype \
             WHERE id = '{IMPLEMENTATION}'"
        ),
    )
    .await;
    i32::try_from(revision).unwrap()
}

pub(super) fn rename(state: &str) -> (String, String) {
    (
        CHAT_RUN.to_owned(),
        format!("T893-893 \u{b7} Child \u{b7} {state}"),
    )
}

#[tokio::test]
async fn a_handoff_move_renames_the_live_thread_and_still_delivers_the_prompt() {
    let moves = Moves::with_chat(false).await;
    moves.host.answer([Ok(Delivery::Sent)]);

    moves.move_to(BUILD).await;
    assert_eq!(moves.pass().await, [CHAT_RUN]);

    assert_eq!(moves.host.renamed(1).await, [rename("Build")]);
    assert_eq!(moves.sent().len(), 1, "the handoff prompt is delivered");
    assert!(moves.sent()[0].contains("Build this ticket."));
    assert!(moves.attempt_continued().await);
    assert!(moves.host.started().is_empty() && moves.host.ended().is_empty());

    assert!(moves.pass().await.is_empty(), "one rename per move");
    assert_eq!(moves.host.renamed(2).await.len(), 1);
}

#[tokio::test]
async fn a_move_with_no_launch_binding_only_renames_with_the_current_name() {
    let moves = Moves::with_chat(false).await;
    moves
        .database()
        .execute_unprepared(&format!(
            "UPDATE worktracker_issue SET name = 'Renamed  child' WHERE id = '{TASK}'"
        ))
        .await
        .unwrap();

    moves.move_to(DONE).await;
    assert_eq!(moves.pass().await, [CHAT_RUN]);

    assert_eq!(
        moves.host.renamed(1).await,
        [(
            CHAT_RUN.to_owned(),
            "T893-893 \u{b7} Renamed child \u{b7} Done".to_owned()
        )],
        "the name is read again at the move"
    );
    assert!(moves.sent().is_empty(), "nothing to deliver");
    assert!(moves.host.started().is_empty());
}

#[tokio::test]
async fn a_move_of_a_ticket_whose_chat_run_ended_asks_for_nothing() {
    let moves = Moves::with_chat(true).await;

    moves.move_to(DONE).await;

    assert!(moves.pass().await.is_empty());
    assert!(moves.host.renames.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_run_press_without_a_move_asks_for_nothing() {
    let moves = Moves::with_chat(false).await;
    moves.host.answer([Ok(Delivery::Sent)]);
    moves.move_to(BUILD).await;
    assert_eq!(moves.pass().await, [CHAT_RUN]);
    assert_eq!(moves.host.renamed(1).await, [rename("Build")]);

    moves.host.answer([Ok(Delivery::Sent)]);
    launch_run_item(
        moves.database(),
        &moves.launch,
        &moves.cleanup,
        TASK.to_owned(),
        None,
    )
    .await
    .unwrap();
    assert_eq!(moves.sent().len(), 2, "the press reached the chat");

    assert!(moves.pass().await.is_empty());
    assert_eq!(moves.host.renamed(2).await, [rename("Build")]);
}

#[tokio::test]
async fn a_failed_rename_still_delivers_the_handoff_and_settles_the_attempt() {
    let moves = Moves::with_chat(false).await;
    moves.host.refuse_renames.store(true, Ordering::SeqCst);
    moves.host.answer([Ok(Delivery::Sent)]);

    moves.move_to(BUILD).await;
    assert_eq!(moves.pass().await, [CHAT_RUN]);

    assert_eq!(moves.host.renamed(1).await, [rename("Build")]);
    assert_eq!(moves.sent().len(), 1);
    assert!(
        moves.attempt_continued().await,
        "settled as without a rename"
    );
    assert!(
        moves.pass().await.is_empty(),
        "a failed rename is not retried"
    );
}

#[tokio::test]
async fn without_a_ready_chat_host_nothing_is_asked_until_it_is_ready() {
    let moves = Moves::with_chat(false).await;
    moves.host.ready.store(false, Ordering::SeqCst);

    moves.move_to(DONE).await;
    assert!(moves.pass().await.is_empty());

    moves.host.ready.store(true, Ordering::SeqCst);
    assert_eq!(moves.pass().await, [CHAT_RUN]);
    assert_eq!(moves.host.renamed(1).await, [rename("Done")]);
}

#[tokio::test]
async fn a_sibling_run_waits_with_the_run_whose_thread_is_being_created() {
    let moves = Moves::with_chat(false).await;
    let folder = moves.directory.path().display();
    moves
        .database()
        .execute_unprepared(&format!(
            "INSERT INTO agent_runs (id, issue_id, agent, status, started_at, ended_at, \
             scope, cwd, host, t3_thread_id) VALUES ('{SIBLING}', '{TASK}', 'codex', \
             'running', CURRENT_TIMESTAMP, NULL, 'task', '{folder}', 't3_thread', \
             'thread-2')"
        ))
        .await
        .unwrap();
    moves.host.await_thread(CHAT_RUN);

    moves.move_to(DONE).await;
    for _ in 0..3 {
        assert_eq!(
            moves.pass_with_awaiting().await,
            (vec![], vec![CHAT_RUN.to_owned()])
        );
    }
    assert!(
        moves.host.renames.lock().unwrap().is_empty(),
        "the sibling is not renamed on every pass while the create is pending"
    );

    moves.host.create_thread(CHAT_RUN);
    let (mut renamed, awaiting) = moves.pass_with_awaiting().await;
    renamed.sort();
    assert_eq!(renamed, [CHAT_RUN, SIBLING]);
    assert!(awaiting.is_empty());
    let mut titles = moves.host.renamed(2).await;
    titles.sort();
    let title = rename("Done").1;
    assert_eq!(
        titles,
        [
            (CHAT_RUN.to_owned(), title.clone()),
            (SIBLING.to_owned(), title)
        ],
        "each run is renamed once"
    );
    assert!(moves.pass().await.is_empty());
}

#[tokio::test]
async fn a_move_while_the_thread_is_being_created_renames_once_the_create_is_accepted() {
    // Launch preparation has named the run's thread; T3 has not created it.
    let moves = Moves::with_chat(false).await;
    moves.host.await_thread(CHAT_RUN);

    moves.move_to(DONE).await;
    assert_eq!(
        moves.pass_with_awaiting().await,
        (vec![], vec![CHAT_RUN.to_owned()]),
        "no rename is sent to a thread T3 does not have"
    );
    assert_eq!(
        moves.pass_with_awaiting().await,
        (vec![], vec![CHAT_RUN.to_owned()]),
        "the move stays unhandled while the create is pending"
    );
    assert!(moves.host.renames.lock().unwrap().is_empty());

    // The create lands with the launch's title; the next pass renames it.
    moves.host.create_thread(CHAT_RUN);
    assert_eq!(moves.pass_with_awaiting().await, (vec![CHAT_RUN.to_owned()], vec![]));
    assert_eq!(moves.host.renamed(1).await, [rename("Done")]);

    assert!(moves.pass().await.is_empty(), "one rename per move");
    assert_eq!(moves.host.renamed(2).await.len(), 1);
}

#[cfg(test)]
#[path = "live_chat_settlement_reconciliation.rs"]
mod live_chat_settlement_reconciliation;
