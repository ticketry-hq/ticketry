//! Owner-caused base conditions preserve the queue position and failure budget.
use super::{records, service::StagePipelineService, turns};
use sea_orm::EntityTrait;
use ticketry_entities::{
    merge_turn, stage_pipeline_run as run, stage_pipeline_step_attempt as attempt,
};
use ticketry_workspace_runtime::{RunWorktreeIntegrationResult, WorktreeChangesError};

impl StagePipelineService {
    pub(crate) async fn finish_merge(
        &self,
        run: &run::Model,
        row: &mut attempt::Model,
        result: RunWorktreeIntegrationResult,
    ) -> Result<(), String> {
        row.merge_phase = Some("integrated".into());
        row.integrated_range = Some(result.integrated_range);
        row.status = "passed".into();
        turns::release(&self.database, &row.id)
            .await
            .map_err(|e| e.to_string())?;
        match records::save(&self.database, row.clone(), run).await {
            Ok(saved) => *row = saved,
            Err(error) => {
                row.merge_phase = Some("integrating".into());
                return self.suspend_merge_effect(run, row, &format!("Git integration was applied, but its step metadata could not be saved: {error}")).await;
            }
        }
        Ok(())
    }

    /// Retain the original effect identity until its durable outcome can converge.
    pub(crate) async fn suspend_merge_effect(
        &self,
        run: &run::Model,
        row: &mut attempt::Model,
        feedback: &str,
    ) -> Result<(), String> {
        turns::release(&self.database, &row.id)
            .await
            .map_err(|e| e.to_string())?;
        row.status = "interrupted".into();
        row.output = Some(feedback.into());
        *row = records::save(&self.database, row.clone(), run).await?;
        Ok(())
    }

    pub(crate) async fn merge_error(
        &self,
        run: &mut run::Model,
        row: &mut attempt::Model,
        error: WorktreeChangesError,
    ) -> Result<(), String> {
        if row.merge_phase.as_deref() == Some("integrating")
            && matches!(
                error.code_str(),
                "worktree_changes_storage_failed"
                    | "worktree_merge_operation_invalid"
                    | "run_worktree_recovery_uncertain"
            )
        {
            return self
                .suspend_merge_effect(run, row, &error.to_string())
                .await;
        }
        if error.code_str() == "run_worktree_base_advanced" {
            return self
                .requeue_interrupted(run, row, &error.to_string(), false)
                .await;
        }
        if matches!(
            error.code_str(),
            "run_worktree_base_dirty" | "run_worktree_base_operation_in_progress"
        ) {
            turns::release(&self.database, &row.id)
                .await
                .map_err(|e| e.to_string())?;
            row.status = "interrupted".into();
            row.merge_phase = Some("blocked_on_base".into());
            row.failure_reason = Some(error.code_str().into());
            row.output = Some(error.to_string());
            *row = records::save(&self.database, row.clone(), run).await?;
            Ok(())
        } else {
            self.fail(run, row, error.code_str(), error.to_string())
                .await
        }
    }

    /// A lifecycle event or timeout can retire the holder while checks await.
    /// Revalidate durable ownership before publishing another phase or Git effect.
    pub(crate) async fn merge_attempt_live(
        &self,
        run: &run::Model,
        row: &attempt::Model,
    ) -> Result<bool, String> {
        let persisted = self.get(&run.id).await?;
        if persisted.status != "running" {
            return Ok(false);
        }
        let current = records::current(&self.database, &persisted).await?;
        if !current.is_some_and(|current| current.id == row.id && current.status == "running") {
            return Ok(false);
        }
        Ok(merge_turn::Entity::find_by_id(&row.id)
            .one(&self.database)
            .await
            .map_err(|e| e.to_string())?
            .is_some_and(|turn| turn.status == "holding"))
    }
}
