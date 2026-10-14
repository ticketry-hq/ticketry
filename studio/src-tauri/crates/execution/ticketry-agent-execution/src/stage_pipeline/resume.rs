//! Retry failed steps in their checkout, or only the held final workflow move.
use super::{
    records,
    service::{lock, StagePipelineService},
};
use sea_orm::{ActiveModelTrait, ActiveValue::Set, ColumnTrait, EntityTrait, QueryFilter};
use ticketry_entities::stage_pipeline_run as run;
use ticketry_work_management::StagePipelineStepKind;

impl StagePipelineService {
    /// Failed steps receive a fresh budget with retained checkout and snapshot.
    /// A completed pipeline retries only its state move, keeping passed evidence.
    pub async fn retry(&self, run_id: &str) -> Result<run::Model, String> {
        if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
            return Err("edition_feature_unavailable".into());
        }
        let previous = self.get(run_id).await?;
        let _issue_guard = lock(&format!("issue:{}", previous.issue_id)).await;
        let _run_guard = lock(run_id).await;
        let _admission_guard =
            ticketry_work_management::lock_pipeline_work_item(&previous.issue_id).await;
        let previous = self.get(run_id).await?;
        if previous.status != "held" {
            return Err(
                "pipeline_not_held: Only a held pipeline can retry its current step.".into(),
            );
        }
        if self.success_transition_pending(&previous).await? {
            let mut resumed = previous;
            resumed.current_step_index = Self::definition(&resumed)?.steps.len() as i32;
            resumed.status = "running".into();
            resumed.held_reason = None;
            let resumed = records::save_run(&self.database, resumed).await?;
            drop(_run_guard);
            drop(_issue_guard);
            drop(_admission_guard);
            return self.advance(&resumed.id).await;
        }
        if !std::path::Path::new(&previous.checkout_path).is_dir() {
            return Err("checkout_unavailable: The retained run worktree is unavailable.".into());
        }
        let definition = Self::definition(&previous)?;
        let step = definition
            .steps
            .get(previous.current_step_index as usize)
            .ok_or("held pipeline has no current step")?;
        let old_attempt = records::current(&self.database, &previous).await?;
        if let Some(attempt) = old_attempt.as_ref().filter(|attempt| {
            attempt.step_kind == "merge" && attempt.failure_reason.as_deref() == Some("timed_out")
        }) {
            if let Some(agent) = attempt.agent_run_id.as_deref() {
                self.agent.terminate(agent, &attempt.id).await.map_err(|error| {
                    format!("pipeline_retry_cleanup_failed: Stop the timed-out Merge agent before retrying: {error}")
                })?;
            }
        }
        let mut resumed = previous.clone();
        resumed.id = records::id();
        resumed.decision_id = records::id();
        resumed.status = "running".into();
        resumed.held_reason = None;
        resumed.created_at = records::now();
        resumed.updated_at = resumed.created_at.clone();
        let active: run::ActiveModel = resumed.clone().into();

        let mut attempt = records::pending(&resumed, &step.id, super::advance::kind(step.kind), 1);
        if step.kind == StagePipelineStepKind::Merge {
            attempt.merge_phase = Set(Some("waiting_for_turn".into()));
            attempt.requested_at = Set(old_attempt.and_then(|a| a.requested_at));
        }
        resumed = super::resume_storage::replace(
            &self.database,
            previous,
            active.reset_all(),
            Some(attempt),
        )
        .await?;
        drop(_run_guard);
        drop(_issue_guard);
        drop(_admission_guard);
        self.advance(&resumed.id).await
    }

    /// A new Run item supersedes a held pipeline while keeping its evidence and
    /// worktree. A running pipeline still owns the stage and refuses replacement.
    pub(crate) async fn held_for_restart(
        &self,
        task_id: &str,
    ) -> Result<Option<run::Model>, String> {
        let previous = run::Entity::find()
            .filter(run::Column::IssueId.eq(task_id))
            .filter(run::Column::Status.is_in(["running", "held"]))
            .one(&self.database)
            .await
            .map_err(|e| e.to_string())?;
        if previous.as_ref().is_some_and(|r| r.status != "held") {
            return Err("pipeline_already_active".into());
        }
        Ok(previous)
    }
}
