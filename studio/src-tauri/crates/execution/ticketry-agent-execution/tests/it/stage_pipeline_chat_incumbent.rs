//! A stage pipeline's kickoff on a checkout where the work item's chat run is
//! live (D-34). Pipelines run on the terminal host, so the chat run is ended
//! and replaced by the first step's terminal agent; the kickoff's handoff
//! never sends the chat run a follow-up.

use std::sync::Arc;

use sea_orm::ConnectionTrait;
use ticketry_agent_execution::StagePipelineService;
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
    db.execute_unprepared(&format!(
        "INSERT INTO agent_runs (id,ticket_seq,status,started_at,cwd,scope,issue_id,agent,host) \
         VALUES ('{CHAT_RUN}',9201,'running','2026-12-08T09:00:00Z','{}','task',\
         '{CLAIMED_CHILD}','claude','t3_thread')",
        checkout.display()
    ))
    .await
    .unwrap();
    let mut kickoff = decision(CLAIMED_CHILD, &repo);
    kickoff.handoff = true;
    kickoff.caller_scope = CallerScope::Interactive;
    record(&db, &kickoff).await.unwrap();
    let (slot, host) = ready_slot();
    let runtime = Arc::new(ProviderBoundary::default());
    let launch = TerminalLaunchService::new(db.clone(), runtime.clone()).with_chat_host(slot);
    let cleanup = TerminalCleanupService::new(db.clone(), runtime.clone());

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
