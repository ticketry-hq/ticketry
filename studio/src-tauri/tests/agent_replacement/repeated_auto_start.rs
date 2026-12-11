//! Two auto-starts in a row on one ticket (ADR 0016): the run the first one
//! launched is the Workflow chat the second one ends before it launches, so
//! the ticket's workflow never stacks a second live agent. A person's Added
//! chat beside them is left alone.

use std::sync::Arc;

use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter};
use ticketry_entities::{agent_run, session};
use ticketry_terminal::{CleanupRuntimeObservation, TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::{pending, CallerScope};

use super::common::terminal_lifecycle_harness::{
    TerminalLifecycleHarness, MODULE_ID, PROJECT_ID, TASK_ID, TASK_RUN_ID,
};
use super::common::terminal_reconciliation_runtime::ScriptedRuntime;
use super::{compact, recorded_decision, seed_attempt_with_identity};

const ADDED_RUN: &str = "added-beside-workflow";
/// (root attempt, transition, decision) for each auto-start.
const FIRST: (&str, &str, &str) = (
    "a2000000000000000000000000000021",
    "b2000000000000000000000000000021",
    "c2000000000000000000000000000021",
);
const SECOND: (&str, &str, &str) = (
    "a2000000000000000000000000000022",
    "b2000000000000000000000000000022",
    "c2000000000000000000000000000022",
);

#[tokio::test]
async fn a_second_auto_start_ends_the_workflow_agent_the_first_launched_before_launching() {
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed_added_run(&database, &harness.runtime_namespace).await;
    let runtime = Arc::new(ScriptedRuntime::default());
    runtime.set(TASK_RUN_ID, [CleanupRuntimeObservation::Running]);
    runtime.set(ADDED_RUN, [CleanupRuntimeObservation::Running]);
    let launch = TerminalLaunchService::new(database.clone(), runtime.clone());
    let cleanup = TerminalCleanupService::new(database.clone(), runtime.clone());

    let mut launched = Vec::new();
    for (attempt, transition, decision) in [FIRST, SECOND] {
        seed_attempt_with_identity(&database, attempt, transition).await;
        let decision = recorded_decision(
            &database,
            CallerScope::AutoStart,
            transition,
            decision,
            harness.data_directory(),
            false,
            "Continue the task.",
            None,
            "codex",
        )
        .await;
        let run = ticketry_agent_execution::execute_launch_delivery(
            &database, &launch, &cleanup, &decision,
        )
        .await
        .unwrap();
        launched.push(run.agent_run_id);
    }

    // The first launch is the Workflow chat, so the second auto-start ends
    // it, and the end comes before the second launch.
    assert_eq!(
        runtime.events(),
        [
            format!("kill:{TASK_RUN_ID}"),
            format!("launch:{}", launched[0]),
            format!("kill:{}", launched[0]),
            format!("launch:{}", launched[1]),
        ]
    );
    let first = agent_run::Entity::find_by_id(launched[0].as_str())
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert!(
        first.workflow_chat,
        "an auto-start launches the Workflow chat"
    );
    assert_eq!(
        live_workflow_sessions(&database).await,
        [launched[1].clone()]
    );
    // The Added chat is untouched by either replacement.
    assert!(session::Entity::find_by_id(ADDED_RUN)
        .one(&database)
        .await
        .unwrap()
        .unwrap()
        .terminated_at
        .is_none());
    // Both decisions are spent: a later reconciliation pass starts nothing.
    assert!(pending(&database, 10).await.unwrap().is_empty());
}

/// The ticket's unterminated task sessions whose run holds the Workflow role.
async fn live_workflow_sessions(database: &sea_orm::DatabaseConnection) -> Vec<String> {
    let mut live = Vec::new();
    for row in session::Entity::find()
        .filter(session::Column::TaskId.eq(compact(TASK_ID)))
        .filter(session::Column::Scope.eq("task"))
        .filter(session::Column::TerminatedAt.is_null())
        .all(database)
        .await
        .unwrap()
    {
        let run = agent_run::Entity::find_by_id(row.agent_run_id.as_str())
            .one(database)
            .await
            .unwrap()
            .unwrap();
        if run.workflow_chat {
            live.push(row.agent_run_id);
        }
    }
    live
}

/// A person's run started beside the Workflow chat: live, not the Workflow
/// chat.
async fn seed_added_run(database: &sea_orm::DatabaseConnection, runtime_namespace: &str) {
    database
        .execute_unprepared(&format!(
            "INSERT INTO agent_runs (id,ticket_seq,status,started_at,cwd,lifecycle_state,\
             lifecycle_updated_at,scope,issue_id,agent,workflow_chat) VALUES ('{ADDED_RUN}',864,\
             'running','2026-08-19T12:01:00Z','/tmp','working','2026-08-19T12:01:00Z','task',\
             '{task}','codex',0);
             INSERT INTO agent_terminal_sessions (agent_run_id,tmux_session_name,task_id,\
             module_id,project_id,created_at,terminated_at,scope,doc_rel_path,\
             runtime_cleanup_pending,runtime_namespace,output_identity,output_sequence,\
             last_output_at,agent) VALUES ('{ADDED_RUN}','pt-{ADDED_RUN}','{task}','{module}',\
             '{project}','2026-08-19T12:01:00Z',NULL,'task',NULL,0,'{runtime_namespace}',NULL,0,\
             '2026-08-19T12:01:00Z','codex');",
            task = compact(TASK_ID),
            module = compact(MODULE_ID),
            project = compact(PROJECT_ID),
        ))
        .await
        .unwrap();
}
