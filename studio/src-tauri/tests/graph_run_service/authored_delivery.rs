//! The first authored Agent step must retain its original automation launch.
use super::*;
use common::terminal_reconciliation_runtime::ScriptedRuntime;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use ticketry_agent_execution::{execute_launch_delivery, StagePipelineAgent, StagePipelineService};
use ticketry_entities::{
    automation_attempt, launch_policy_decision, stage_pipeline_run, stage_pipeline_step_attempt,
};
use ticketry_terminal::TerminalCleanupService;
use ticketry_work_management::{
    CallerScope, LaunchPolicyDecision, LaunchPolicyRequest, TransitionOrigin, TransitionWorkItem,
};

struct CompletionAgent(DatabaseConnection);
#[async_trait]
impl StagePipelineAgent for CompletionAgent {
    async fn deliver(
        &self,
        _: &LaunchPolicyDecision,
        _: Option<&str>,
        _: String,
        _: &str,
    ) -> Result<String, String> {
        Err("the original Agent is already running; no subsequent Agent step exists".into())
    }
    async fn success(&self, decision: &LaunchPolicyDecision, state: &str) -> Result<(), String> {
        ticketry_work_management::transition(
            &self.0,
            TransitionWorkItem {
                id: decision.task_id.clone(),
                target_state_id: state.into(),
                origin: TransitionOrigin::Pipeline,
            },
            None,
        )
        .await
        .map(|_| ())
        .map_err(|error| error.to_string())
    }
}

#[tokio::test]
async fn initial_authored_agent_delivery_preserves_automation_identity_and_runs_shell_check() {
    if !has(EditionCapability::StagePipelines) {
        return;
    }
    let harness = TerminalLifecycleHarness::start().await;
    let database = harness.database().await;
    seed(&database, harness.data_directory()).await;
    let attempt_id = "a2817000000000000000000000000001";
    let transition_id = "b2817000000000000000000000000001";
    let pipeline = serde_json::json!({"version":1,"success_state_id":REVIEW,"steps":[
        {"id":"c2817000-0000-0000-0000-000000000001","kind":"agent","name":"Implementation","prompt":"Implement the authored change."},
        {"id":"c2817000-0000-0000-0000-000000000002","kind":"shell","name":"Checkout check","command":"test -f fixture.txt && printf 'authored check ran\\n'","timeout_seconds":10}
    ]});
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE worktracker_launchbinding SET pipeline=?,auto_start=1",
            [pipeline.to_string().into()],
        ))
        .await
        .unwrap();
    database.execute_unprepared(&format!(
        "DELETE FROM worktracker_issuetypetransition WHERE issue_type_id=(SELECT issue_type_id FROM worktracker_issue WHERE id='{CHILD_A}'); \
         INSERT INTO worktracker_issuetypetransition(issue_type_id,from_state_id,to_state_id,agent_allowed,handoff) \
         SELECT issue_type_id,state_id,'{REVIEW}',1,0 FROM worktracker_issue WHERE id='{CHILD_A}'; \
         INSERT INTO automation_attempts(id,transition_id,issue_id,from_state_id,to_state_id,workflow_revision,status,retryable,retry_of_id,root_attempt_id,created_at,updated_at) \
         SELECT '{attempt_id}','{transition_id}',id,state_id,state_id,(SELECT workflow_revision FROM worktracker_issuetype WHERE id=issue_type_id),'pending',1,NULL,NULL,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP FROM worktracker_issue WHERE id='{CHILD_A}'"
    )).await.unwrap();
    let decision = LaunchPolicyResolver::new(database.clone())
        .resolve(LaunchPolicyRequest {
            chat_environment_id: None,
            task_id: CHILD_A.into(),
            destination_state_id: None,
            provider_override: None,
            caller_scope: CallerScope::AutoStart,
            idempotency_key: transition_id.into(),
            handoff: false,
            host: None,
            pick: Default::default(),
        })
        .await
        .unwrap();
    let recorded = ticketry_work_management::record(&database, &decision)
        .await
        .unwrap();
    assert_eq!(
        recorded.pipeline.as_ref().unwrap().steps.len(),
        2,
        "ordinary module checkout must not append Merge"
    );
    let runtime = Arc::new(ScriptedRuntime::default());
    let terminal = launch_service(database.clone(), runtime.clone());
    let cleanup = TerminalCleanupService::new(database.clone(), runtime.clone());
    let session = execute_launch_delivery(&database, &terminal, &cleanup, &recorded)
        .await
        .unwrap();
    let run = stage_pipeline_run::Entity::find()
        .filter(stage_pipeline_run::Column::DecisionId.eq(&recorded.decision_id))
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        run.agent_run_id.as_deref(),
        Some(session.agent_run_id.as_str())
    );
    let agent = stage_pipeline_step_attempt::Entity::find()
        .filter(stage_pipeline_step_attempt::Column::PipelineRunId.eq(&run.id))
        .filter(stage_pipeline_step_attempt::Column::StepKind.eq("agent"))
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        agent.agent_run_id.as_deref(),
        Some(session.agent_run_id.as_str())
    );
    assert_eq!(agent.status, "running");
    let delivered = launch_policy_decision::Entity::find_by_id(&recorded.decision_id)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert!(delivered.delivered_at.is_some());
    assert_eq!(
        serde_json::from_str::<LaunchPolicyDecision>(&delivered.decision_json).unwrap(),
        recorded
    );
    let automation = automation_attempt::Entity::find_by_id(attempt_id)
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        automation.status, "succeeded",
        "original Automation Attempt must settle, not remain pending"
    );
    assert_eq!(
        automation.agent_run_id.as_deref(),
        Some(session.agent_run_id.as_str())
    );
    let material = launch_material::Entity::find()
        .filter(launch_material::Column::AgentRunId.eq(&session.agent_run_id))
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(material.request_id, transition_id);
    assert!(material
        .prompt
        .as_deref()
        .unwrap()
        .contains("Implement the authored change."));
    let service = StagePipelineService::with_agent(
        database.clone(),
        Arc::new(CompletionAgent(database.clone())),
    );
    let completed = service
        .complete(
            &session.agent_run_id,
            true,
            Some("authored stage finished".into()),
        )
        .await
        .unwrap();
    assert_eq!(completed.status, "succeeded");
    let check = stage_pipeline_step_attempt::Entity::find()
        .filter(stage_pipeline_step_attempt::Column::PipelineRunId.eq(&run.id))
        .filter(stage_pipeline_step_attempt::Column::StepKind.eq("shell"))
        .one(&database)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(check.exit_code, Some(0));
    assert_eq!(check.output.as_deref(), Some("authored check ran\n"));
    assert_eq!(
        runtime
            .events()
            .iter()
            .filter(|event| event.starts_with("launch:"))
            .count(),
        1
    );
}
