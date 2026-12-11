//! A stage pipeline's kickoff on a checkout where the work item's chat run is
//! live (D-34). Pipelines run on the terminal host, so the chat run is ended
//! and replaced by the first step's terminal agent; the kickoff's handoff
//! never sends the chat run a follow-up.
//!
//! A user's own start in that checkout runs in every edition: it lands beside
//! the workflow chat, leaves it alone and starts no pipeline. Pocock has no run
//! worktrees, so there the chat lives in the work item's ordinary checkout.

use std::sync::Arc;

use sea_orm::{ConnectionTrait, EntityTrait};
use ticketry_agent_execution::{execute_launch_delivery, StagePipelineService};
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::{record, CallerScope};

use super::chat_host_fake::ready_slot;
use super::launch_delivery::execution_legacy_fixture::CLAIMED_CHILD;
use super::post_integration_handoff::{child, database, decision, ProviderBoundary};
use super::stage_pipeline_fixture::git;

const CHAT_RUN: &str = "chat-in-checkout";

#[tokio::test]
async fn a_pipeline_kickoff_replaces_a_live_chat_run_in_its_checkout() {
    // Stage pipelines are a core-edition capability.
    if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
        return;
    }
    pipeline_checkout_with_live_chat(false).await;
}

#[tokio::test]
async fn user_starts_beside_a_workflow_chat_without_taking_its_pipeline() {
    // Every edition: the user start never acts on the workflow chat.
    pipeline_checkout_with_live_chat(true).await;
}

async fn pipeline_checkout_with_live_chat(user_start: bool) {
    let root = tempfile::tempdir().unwrap();
    let repo = root.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-b", "main"]);
    git(&repo, &["config", "user.email", "fixture@example.test"]);
    git(&repo, &["config", "user.name", "Fixture"]);
    std::fs::write(repo.join("base"), "base").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-m", "base"]);
    let db = database(root.path(), &repo).await;
    ticketry_runs::install_chat_journal_schema(&db)
        .await
        .unwrap();
    let checkout = child(&db, &repo, root.path(), CLAIMED_CHILD).await;
    if !ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns) {
        // Pocock launches never use a run worktree; the work item's ordinary
        // checkout is where both its chat and the user's start run.
        db.execute_unprepared(&format!(
            "UPDATE worktrees SET ephemeral = 0 WHERE task_id = '{CLAIMED_CHILD}'"
        ))
        .await
        .unwrap();
    }
    db.execute_unprepared(&format!(
        "INSERT INTO agent_runs (id,ticket_seq,status,started_at,cwd,scope,issue_id,agent,host,workflow_chat) \
         VALUES ('{CHAT_RUN}',9201,'running','2026-12-08T09:00:00Z','{}','task',\
         '{CLAIMED_CHILD}','claude','t3_thread',1)",
        checkout.display()
    ))
    .await
    .unwrap();
    let mut kickoff = decision(CLAIMED_CHILD, &repo);
    kickoff.handoff = true;
    kickoff.caller_scope = if user_start {
        CallerScope::Interactive
    } else {
        CallerScope::Subtree
    };
    kickoff.host = Some("terminal".into());
    record(&db, &kickoff).await.unwrap();
    let (slot, host) = ready_slot();
    let runtime = Arc::new(ProviderBoundary::default());
    let launch = TerminalLaunchService::new(db.clone(), runtime.clone()).with_chat_host(slot);
    let cleanup = TerminalCleanupService::new(db.clone(), runtime.clone());

    if user_start {
        let run = execute_launch_delivery(&db, &launch, &cleanup, &kickoff)
            .await
            .unwrap();
        let record = ticketry_entities::agent_run::Entity::find_by_id(&run.agent_run_id)
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            record.cwd.as_deref(),
            Some(checkout.to_str().unwrap()),
            "the user start runs beside the chat, in its checkout"
        );
        assert!(!record.workflow_chat);
        assert!(host.ended().is_empty());
        assert!(host.deliveries.lock().unwrap().is_empty());
        assert!(ticketry_entities::stage_pipeline_run::Entity::find()
            .one(&db)
            .await
            .unwrap()
            .is_none());
        assert_eq!(runtime.0.lock().unwrap().len(), 1);
        return;
    }
    let run = StagePipelineService::production(db.clone(), launch, cleanup)
        .start(&kickoff, checkout.display().to_string(), None)
        .await
        .unwrap();

    assert_eq!(run.status, "running", "{:?}", run.held_reason);
    assert!(
        host.deliveries.lock().unwrap().is_empty(),
        "no follow-up to the chat run"
    );
    assert_eq!(host.ended(), [CHAT_RUN], "the chat run is ended first");
    assert!(
        host.started().is_empty(),
        "the pipeline stays on the terminal"
    );
    assert_eq!(runtime.0.lock().unwrap().len(), 1, "one terminal agent");
}
