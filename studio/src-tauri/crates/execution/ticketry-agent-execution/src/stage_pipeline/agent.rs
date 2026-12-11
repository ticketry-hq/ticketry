use async_trait::async_trait;
use sea_orm::DatabaseConnection;
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::{LaunchPolicyDecision, TransitionOrigin, TransitionWorkItem};

/// The external agent/session boundary; checks and Git integration remain real services.
#[async_trait]
pub trait StagePipelineAgent: Send + Sync {
    async fn deliver(
        &self,
        decision: &LaunchPolicyDecision,
        existing_run_id: Option<&str>,
        prompt: String,
        attempt_id: &str,
    ) -> Result<String, String>;
    /// Stop a timed-out holder before its turn can be admitted elsewhere.
    async fn terminate(&self, _agent_run_id: &str, _attempt_id: &str) -> Result<(), String> {
        Ok(())
    }
    async fn success(
        &self,
        decision: &LaunchPolicyDecision,
        target_state_id: &str,
    ) -> Result<(), String>;
}

pub(crate) struct TerminalPipelineAgent {
    pub database: DatabaseConnection,
    pub launch: TerminalLaunchService,
    pub cleanup: TerminalCleanupService,
}

impl TerminalPipelineAgent {
    /// The work item's live run in the checkout the pipeline runs in.
    async fn live_in_checkout(
        &self,
        decision: &LaunchPolicyDecision,
        attempt_id: &str,
    ) -> Result<Option<crate::execution::handoff::LiveAgentSession>, String> {
        let paths = ticketry_launch::LaunchPathsService::new(self.database.clone())
            .resolve(ticketry_launch::LaunchPathsRequest {
                version: 1,
                scope: ticketry_launch::LaunchScope::Task,
                agent_run_id: attempt_id.to_owned(),
                project_id: decision.project_id.clone(),
                module_id: Some(decision.module_link.module_id.clone()),
                task_id: Some(decision.task_id.clone()),
                document_id: None,
            })
            .await
            .map_err(|e| e.to_string())?;
        crate::execution::handoff::live_agent_session_in_directory(
            &self.database,
            &decision.task_id,
            paths.working_directory.as_deref(),
        )
        .await
        .map_err(|e| e.to_string())
    }
}

#[async_trait]
impl StagePipelineAgent for TerminalPipelineAgent {
    async fn deliver(
        &self,
        decision: &LaunchPolicyDecision,
        existing_run_id: Option<&str>,
        prompt: String,
        attempt_id: &str,
    ) -> Result<String, String> {
        use sea_orm::EntityTrait;
        let first_agent = existing_run_id.is_none()
            && ticketry_entities::stage_pipeline_step_attempt::Entity::find_by_id(attempt_id)
                .one(&self.database)
                .await
                .map_err(|e| e.to_string())?
                .is_some_and(|a| a.attempt_number == 1);
        if first_agent {
            // The kickoff retains the original caller/automation identity and
            // its handoff/replacement settlement. Later launches are independent
            // step attempts. Do not re-record the kickoff with altered JSON.
            let mut first = decision.clone();
            first.pipeline = None;
            first.prompt = prompt;
            // Stage pipelines stay on the terminal host (no chat pipeline in
            // Phase 3), whatever the default host says.
            first.host = Some(ticketry_runs::RunHostKind::Terminal.as_str().to_owned());
            // A live chat run in the checkout is replaced, never continued:
            // the kickoff's handoff would otherwise send it a follow-up.
            if first.handoff
                && self
                    .live_in_checkout(decision, attempt_id)
                    .await?
                    .is_some_and(|live| live.host == ticketry_runs::RunHostKind::T3Thread)
            {
                first.handoff = false;
            }
            return Box::pin(crate::execution::launch_delivery::execute(
                &self.database,
                &self.launch,
                &self.cleanup,
                &first,
            ))
            .await
            .map(|launched| launched.agent_run_id);
        }
        if let Some(live) = if existing_run_id.is_some() || decision.handoff {
            // Stage pipelines stay on the terminal host: a chat incumbent is
            // replaced by the fresh launch below, never typed into.
            self.live_in_checkout(decision, attempt_id)
                .await?
                .filter(|live| live.host == ticketry_runs::RunHostKind::Terminal)
        } else {
            None
        } {
            crate::execution::handoff::type_into(&live, prompt).await?;
            return Ok(live.agent_run_id);
        }
        let mut launch = decision.clone();
        launch.decision_id = attempt_id.to_owned();
        launch.idempotency_key = attempt_id.to_owned();
        launch.pipeline = None;
        // Internal subsequent launches have their own attempt identity rather
        // than impersonating the original transition's Automation Attempt.
        launch.caller_scope = ticketry_work_management::CallerScope::Subtree;
        launch.handoff = false;
        launch.prompt = prompt;
        launch.host = Some(ticketry_runs::RunHostKind::Terminal.as_str().to_owned());
        let launch = ticketry_work_management::record(&self.database, &launch)
            .await
            .map_err(|e| e.to_string())?;
        let launched = Box::pin(crate::execution::launch_delivery::execute(
            &self.database,
            &self.launch,
            &self.cleanup,
            &launch,
        ))
        .await?;
        Ok(launched.agent_run_id)
    }

    async fn terminate(&self, agent_run_id: &str, attempt_id: &str) -> Result<(), String> {
        self.cleanup
            .cleanup(
                agent_run_id,
                ticketry_terminal::CleanupCause::Explicit,
                attempt_id,
            )
            .await
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    async fn success(
        &self,
        decision: &LaunchPolicyDecision,
        target_state_id: &str,
    ) -> Result<(), String> {
        if target_state_id.is_empty() {
            return Err("configure_pipeline_success_state: Configure a pipeline success state; this single-agent binding has no unique agent-allowed successor.".to_owned());
        }
        let facts = ticketry_runs::outbox_adopted(&self.database)
            .await
            .then(|| {
                ticketry_work_management::WorkFactRecorder::new(
                    ticketry_runs::RunsServices::new(self.database.clone())
                        .outbox()
                        .events()
                        .clone(),
                )
            });
        // The same Board Workflow sender as an authored move: a Workflow chat
        // on another Mac is asked to end or continue instead of refusing.
        Box::pin(self.launch.board_workflow().transition(
            &self.database,
            TransitionWorkItem {
                id: decision.task_id.clone(),
                target_state_id: target_state_id.to_owned(),
                origin: TransitionOrigin::Pipeline,
            },
            facts.as_ref(),
        ))
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
    }
}
