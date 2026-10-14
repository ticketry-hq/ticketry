//! Completed steps retain their evidence while the final workflow move is held.
use super::{records, service::StagePipelineService};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use ticketry_entities::{issue_type_transition, launch_binding, stage_pipeline_run as run};

impl StagePipelineService {
    /// Older holds pointed back at the passed Merge. Recognize them by durable
    /// completed attempts, never merely by the checkout's current status.
    pub(crate) async fn success_transition_pending(
        &self,
        run: &run::Model,
    ) -> Result<bool, String> {
        let pipeline = Self::definition(run)?;
        let end = pipeline.steps.len() as i32;
        let legacy = run.status == "held"
            && run
                .held_reason
                .as_deref()
                .is_some_and(|reason| reason.starts_with("success_transition_refused:"))
            && run.current_step_index == end - 1;
        if end == 0 || (run.current_step_index != end && !legacy) {
            return Ok(false);
        }
        // The durable cursor advances only after a passed step. Retry keeps
        // earlier attempts on its cancelled predecessor, so validate completion
        // from the terminal evidence rather than requiring copied attempts.
        let step = &pipeline.steps[(end - 1) as usize];
        let mut cursor = run.clone();
        cursor.current_step_index = end - 1;
        let Some(attempt) = records::current(&self.database, &cursor).await? else {
            return Ok(false);
        };
        if attempt.status != "passed"
            || attempt.step_id != step.id
            || attempt.step_kind != super::advance::kind(step.kind)
        {
            return Ok(false);
        }
        if step.kind == ticketry_work_management::StagePipelineStepKind::Merge
            && (attempt.merge_phase.as_deref() != Some("integrated")
                || attempt.integrated_range.is_none())
        {
            return Ok(false);
        }
        Ok(true)
    }

    pub(super) async fn finish_success(&self, mut run: run::Model) -> Result<run::Model, String> {
        let pipeline = Self::definition(&run)?;
        let decision = Self::decision(&run)?;
        let result = match self.success_target(&run, &pipeline.success_state_id).await {
            Ok(target) => self.agent.success(&decision, &target).await,
            Err(error) => Err(error),
        };
        match result {
            Ok(()) => {
                run.status = "succeeded".into();
                run.held_reason = None;
            }
            Err(error) => {
                run.status = "held".into();
                run.held_reason = Some(format!("success_transition_refused: {error}"));
            }
        }
        records::save_run(&self.database, run).await
    }

    async fn success_target(&self, run: &run::Model, captured: &str) -> Result<String, String> {
        // A concrete launch-time target stays immutable. Its current permissions
        // are checked by the restricted workflow transition, including on retry.
        if !captured.is_empty() {
            return Ok(captured.to_owned());
        }
        // A synthesized snapshot can lack a target. Repair only that missing
        // choice from live policy; newly authored steps are never replayed.
        if let Some(value) = launch_binding::Entity::find()
            .filter(launch_binding::Column::IssueTypeId.eq(&run.issue_type_id))
            .filter(launch_binding::Column::StateId.eq(&run.state_id))
            .one(&self.database)
            .await
            .map_err(|error| error.to_string())?
            .and_then(|binding| binding.pipeline)
        {
            let configured: ticketry_work_management::StagePipelineDefinition =
                serde_json::from_value(value).map_err(|error| error.to_string())?;
            if !configured.success_state_id.is_empty() {
                return Ok(configured.success_state_id);
            }
        }
        let edges = issue_type_transition::Entity::find()
            .filter(issue_type_transition::Column::IssueTypeId.eq(&run.issue_type_id))
            .filter(issue_type_transition::Column::FromStateId.eq(&run.state_id))
            .filter(issue_type_transition::Column::AgentAllowed.eq(true))
            .all(&self.database)
            .await
            .map_err(|error| error.to_string())?;
        if edges.len() == 1 {
            return Ok(edges[0].to_state_id.clone());
        }
        Err("configure_pipeline_success_state: Configure a pipeline success state or a unique agent-allowed successor, then retry the final state move.".into())
    }
}
