//! The scheduled automation seam owns cleanup after a real pipeline merge.
use super::stage_pipeline_fixture::{git, Fixture};
use async_trait::async_trait;
use sea_orm::{
    sea_query::{Expr, Table},
    ConnectionTrait, Schema,
};
use std::sync::Arc;
use ticketry_agent_execution::ExecutionReconciliationService;
use ticketry_entities::{
    agent_run, automation_attempt, launch_policy_decision, launch_policy_rejection, session, state,
    status_event, transition_occurrence,
};
use ticketry_launch::TerminalLaunchError;
use ticketry_terminal::{
    TerminalLaunchCheckpoint, TerminalLaunchRuntime, TerminalLaunchService,
    TerminalRuntimeObservation,
};
use ticketry_work_management::LaunchPolicyResolver;

struct NoLaunch;

#[async_trait]
impl TerminalLaunchRuntime for NoLaunch {
    async fn observe(&self, _: &str) -> TerminalRuntimeObservation {
        TerminalRuntimeObservation::Missing
    }

    async fn materialize_and_create(
        &self,
        _: &ticketry_entities::launch_material::Model,
        _: &dyn TerminalLaunchCheckpoint,
    ) -> Result<(), TerminalLaunchError> {
        panic!("cleanup must not launch a terminal")
    }
}

#[tokio::test]
async fn automation_sweep_removes_integrated_runs_only_in_core() {
    let f = Fixture::new().await;
    let backend = f.db.get_database_backend();
    let schema = Schema::new(backend);
    // Entity-only fixtures omit the outbox migration's timestamp default.
    let mut events = Table::create();
    events.table(status_event::Entity);
    for mut column in schema
        .create_table_from_entity(status_event::Entity)
        .get_columns()
        .clone()
    {
        if column.get_column_name() == "committed_at" {
            column.default(Expr::current_timestamp());
        }
        events.col(column);
    }
    f.db.execute_unprepared("DROP TABLE runs_status_events")
        .await
        .unwrap();
    f.db.execute_raw(backend.build(&events)).await.unwrap();
    for table in [
        schema.create_table_from_entity(agent_run::Entity),
        schema.create_table_from_entity(session::Entity),
        schema.create_table_from_entity(state::Entity),
        schema.create_table_from_entity(transition_occurrence::Entity),
        schema.create_table_from_entity(automation_attempt::Entity),
        schema.create_table_from_entity(launch_policy_decision::Entity),
        schema.create_table_from_entity(launch_policy_rejection::Entity),
    ] {
        f.db.execute_raw(backend.build(&table)).await.unwrap();
    }
    // The auto-start sweep excludes occurrences a Board workflow plan already
    // continued. Every installation carries that journal (migration 0085),
    // whether or not Board sharing is on, so install it the way production does.
    ticketry_work_management::install_board_workflow_journal(&f.db)
        .await
        .unwrap();
    let child = f.child("cleanup", "module").await;
    let core = ticketry_edition::has(ticketry_edition::EditionCapability::ParallelSubtreeRuns);
    let base = git(&f.repo, &["rev-parse", "HEAD"]);
    if core {
        f.service
            .start(
                &f.decision("cleanup", "module"),
                child.to_str().unwrap().into(),
                None,
            )
            .await
            .unwrap();
    }
    std::fs::write(child.join("integrated.txt"), "merged content\n").unwrap();
    git(&child, &["add", "."]);
    git(&child, &["commit", "-m", "child work"]);
    if core {
        f.service
            .complete("agent-cleanup", true, None)
            .await
            .unwrap();
        f.service
            .complete("agent-cleanup", true, None)
            .await
            .unwrap();
    } else {
        // Historical core data remains untouched when the installation uses Pocock.
        let tip = git(&child, &["rev-parse", "HEAD"]);
        git(&f.repo, &["merge", "--ff-only", "cleanup"]);
        f.db.execute_unprepared(&format!(r#"
            UPDATE worktrees SET status='integrated';
            INSERT INTO stage_pipeline_runs (id,decision_id,issue_id,issue_type_id,state_id,workflow_revision,worktree_id,checkout_path,launch_configuration,pipeline_snapshot,status,current_step_index,created_at,updated_at)
            VALUES ('historical','historical','cleanup','type','implement',1,'tree-cleanup','{}','{{}}','{{}}','succeeded',0,'now','now');
            INSERT INTO stage_pipeline_step_attempts (id,pipeline_run_id,step_id,step_index,attempt_number,step_kind,purpose,status,created_at,updated_at,merge_phase,integrated_range)
            VALUES ('merged','historical','merge',0,1,'merge','merge','passed','now','now','integrated','{base}..{tip}');
        "#, child.display())).await.unwrap();
    }
    assert_eq!(
        std::fs::read_to_string(f.repo.join("integrated.txt")).unwrap(),
        "merged content\n"
    );

    let reconciliation = ExecutionReconciliationService::new(
        f.db.clone(),
        LaunchPolicyResolver::new(f.db.clone()),
        TerminalLaunchService::new(f.db.clone(), Arc::new(NoLaunch)),
    );
    let report = reconciliation.reconcile_automation(128).await;
    assert!(report.automation_failures.is_empty(), "{report:?}");
    assert_eq!(child.exists(), !core);
    assert_eq!(
        std::fs::read_to_string(f.repo.join("integrated.txt")).unwrap(),
        "merged content\n"
    );
    assert!(reconciliation
        .reconcile_automation(128)
        .await
        .automation_failures
        .is_empty());
}
