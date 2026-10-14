//! A late campaign child must survive cancellation of its reconciliation pass.
use super::*;
use std::time::Duration;
use ticketry_agent_execution::StagePipelineService;
use ticketry_entities::{
    stage_pipeline_run as pipeline_run, stage_pipeline_step_attempt as attempt,
};
use ticketry_terminal::TerminalCleanupService;
#[path = "shell_runtime.rs"]
mod receiver_runtime;

const LATE: &str = "00000000000000000000000000002976";

#[tokio::test]
async fn late_child_shell_first_survives_pass_deadline_and_production_recomposition() {
    if !has(EditionCapability::StagePipelines) {
        return;
    }
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed(&database, harness.data_directory()).await;
    let transcript = harness.data_directory().join("provider-input");
    std::fs::write(harness.data_directory().join("approved-bin/codex"), format!(
        "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then printf 'codex 864.0.0\\n'; exit 0; fi\nprintf '› Ask Codex to do anything\\n'\ncat >> '{}'\n", transcript.display()
    )).unwrap();
    ticketry_tool_discovery::approve_executable_path(
        ticketry_tool_discovery::SupportedTool::Codex,
        harness.data_directory().join("approved-bin/codex"),
    )
    .unwrap();
    let started = harness.data_directory().join("late-shell-started");
    let release = harness.data_directory().join("late-shell-release");
    let invocations = harness.data_directory().join("late-shell-invocations");
    let pipeline = serde_json::json!({"version":1,"success_state_id":REVIEW,"steps":[
        {"id":"c2976000-0000-0000-0000-000000000001","kind":"shell","name":"Long real check",
         "command":format!("printf 'start\\n' >> '{}'; touch '{}'; while ! test -f '{}'; do sleep 0.02; done; printf 'late check passed\\n'", invocations.display(), started.display(), release.display()),"timeout_seconds":10},
        {"id":"c2976000-0000-0000-0000-000000000002","kind":"agent","name":"Implementation","prompt":"Implement the late child."}
    ]});
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE worktracker_launchbinding SET pipeline=?",
            [pipeline.to_string().into()],
        ))
        .await
        .unwrap();
    database.execute_unprepared(&format!(
        "UPDATE worktracker_issue SET is_archived=1 WHERE id IN ('{CHILD_A}','{CHILD_B}','{READY}'); \
         INSERT INTO worktracker_issue_blocked_by(from_issue_id,to_issue_id) VALUES ('{BLOCKED}','{EXTERNAL}')"
    )).await.unwrap();
    let runtime = Arc::new(receiver_runtime::ReceiverRuntime(database.clone()));
    let terminal = launch_service(database.clone(), runtime.clone());
    let policy = LaunchPolicyResolver::new(database.clone());
    let armed = GraphRunService::new(database.clone(), policy.clone(), terminal.clone())
        .create_or_press(GraphRunRequest {
            root_id: TASK_ID.into(),
            access: GraphAccess::project(PROJECT_ID),
            mode: None,
            provider_override: None,
        })
        .await
        .unwrap();
    assert!(armed.launched.is_empty());
    database.execute_unprepared(&format!(
        "UPDATE worktracker_issue SET is_archived=1 WHERE id='{BLOCKED}'; \
         INSERT INTO worktracker_issue \
         (id,project_id,type,issue_type_id,parent_id,module_id,state_id,state_revision,name,sequence_id,is_archived,rank,description,created_at,updated_at) \
         SELECT '{LATE}',project_id,type,issue_type_id,parent_id,module_id,state_id,0,'Late child',92976,0,'z','',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP \
         FROM worktracker_issue WHERE id='{CHILD_A}'"
    )).await.unwrap();
    let reconciliation =
        ExecutionReconciliationService::new(database.clone(), policy.clone(), terminal.clone());
    {
        let pass = reconciliation.reconcile_armed_batch(None, 128);
        tokio::pin!(pass);
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                tokio::select! {
                    report = &mut pass => panic!("pass completed before long Shell started: {report:?}"),
                    _ = tokio::time::sleep(Duration::from_millis(10)) => {
                        if started.exists() { break; }
                    }
                }
            }
        }).await.expect("automatic reconciliation must discover the late child and start Shell");
        assert!(tokio::time::timeout(Duration::from_millis(50), &mut pass)
            .await
            .is_err());
    }
    drop(reconciliation);
    let recomposed_terminal = launch_service(database.clone(), runtime.clone());
    let recomposed =
        ExecutionReconciliationService::new(database.clone(), policy, recomposed_terminal.clone());
    let pipelines = StagePipelineService::production(
        database.clone(),
        recomposed_terminal,
        TerminalCleanupService::with_tmux(database.clone()),
    );
    let startup_errors =
        tokio::time::timeout(Duration::from_millis(200), pipelines.reconcile_startup())
            .await
            .expect("startup must not wait behind the active Shell");
    assert!(startup_errors.is_empty(), "{startup_errors:?}");
    for _ in 0..3 {
        let report = tokio::time::timeout(
            Duration::from_millis(100),
            recomposed.reconcile_automation(128),
        )
        .await
        .expect("a sweep must not wait behind the active Shell");
        assert!(report.automation_failures.is_empty(), "{report:?}");
        assert!(report.diagnostics.is_empty(), "{report:?}");
    }
    std::fs::write(&release, "release").unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if std::fs::read_to_string(&transcript)
                .unwrap_or_default()
                .contains("Implement the late child.")
            {
                break;
            }
            let report = recomposed.reconcile_automation(128).await;
            assert!(report.automation_failures.is_empty(), "{report:?}");
            assert!(report.diagnostics.is_empty(), "{report:?}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the surviving Shell must automatically deliver its Agent step");
    let run = pipeline_run::Entity::find()
        .filter(pipeline_run::Column::IssueId.eq(LATE))
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(pipelines.get(&run.id).await.unwrap().current_step_index, 1);
    let shell = attempt::Entity::find()
        .filter(attempt::Column::PipelineRunId.eq(&run.id))
        .filter(attempt::Column::StepKind.eq("shell"))
        .all(&database)
        .await
        .unwrap();
    assert_eq!(
        shell.len(),
        1,
        "re-composition must not execute the live Shell twice"
    );
    assert_eq!(shell[0].status, "passed");
    assert_eq!(shell[0].attempt_number, 1);
    assert_eq!(shell[0].exit_code, Some(0));
    assert_eq!(shell[0].output.as_deref(), Some("late check passed\n"));
    assert_eq!(std::fs::read_to_string(invocations).unwrap(), "start\n");
    assert_eq!(
        scalar_where(&database, "agent_runs", "issue_id", LATE).await,
        1
    );
    let input = std::fs::read_to_string(transcript).unwrap();
    assert_eq!(input.matches("Implement the late child.").count(), 1);
}
