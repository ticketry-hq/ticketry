//! Composition recovery observes Git before releasing a lost Merge turn.
use super::{
    records,
    service::{try_lock, StagePipelineService},
    turns,
};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use ticketry_entities::{
    merge_turn, stage_pipeline_run as run, stage_pipeline_step_attempt as attempt, worktree,
};

impl StagePipelineService {
    /// Called once after Workspace Operation recovery, before periodic advancement.
    /// Unapplied interrupted turns remain visibly queued until the next sweep.
    pub async fn reconcile_startup(&self) -> Vec<String> {
        if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
            return Vec::new();
        }
        let rows = match run::Entity::find()
            .filter(run::Column::Status.eq("running"))
            .all(&self.database)
            .await
        {
            Ok(rows) => rows,
            Err(error) => return vec![error.to_string()],
        };
        let mut tasks = tokio::task::JoinSet::new();
        for row in rows {
            let service = self.clone();
            tasks.spawn(async move { service.recover_pipeline(&row.id).await });
        }
        let mut errors = Vec::new();
        while let Some(result) = tasks.join_next().await {
            match result {
                Ok(Ok(())) => {}
                Ok(Err(error)) => errors.push(error),
                Err(error) => errors.push(error.to_string()),
            }
        }
        errors
    }

    async fn recover_pipeline(&self, run_id: &str) -> Result<(), String> {
        let Some(_run_guard) = try_lock(run_id) else {
            return Ok(());
        };
        let run = self.get(run_id).await?;
        let Some(mut row) = records::current(&self.database, &run).await? else {
            return Ok(());
        };
        self.recover_shell_locked(&run, &mut row).await?;
        if row.step_kind == "shell" {
            return Ok(());
        }
        let acquired_pending = row.status == "pending"
            && row.merge_phase.as_deref() == Some("waiting_for_turn")
            && merge_turn::Entity::find()
                .filter(merge_turn::Column::StepAttemptId.eq(&row.id))
                .filter(merge_turn::Column::Status.eq("holding"))
                .one(&self.database)
                .await
                .map_err(|e| e.to_string())?
                .is_some();
        let active_phase = matches!(row.status.as_str(), "running" | "interrupted")
            && matches!(
                row.merge_phase.as_deref(),
                Some("rebasing" | "verifying" | "checking" | "integrating")
            );
        let interrupted_waiting =
            row.status == "interrupted" && row.merge_phase.as_deref() == Some("waiting_for_turn");
        if row.step_kind != "merge" || !(active_phase || acquired_pending || interrupted_waiting) {
            return Ok(());
        }
        self.recover_merge_locked(&run, &mut row, "Ticketry restarted before this Merge integration was applied. Queue position and attempt budget are retained.").await
    }

    /// The caller owns the pipeline lock; Git effects remain fenced by the work item.
    pub(crate) async fn recover_merge_locked(
        &self,
        run: &run::Model,
        row: &mut attempt::Model,
        feedback: &str,
    ) -> Result<(), String> {
        let worktree_id = run
            .worktree_id
            .as_deref()
            .ok_or("Merge recovery requires its retained run worktree")?;
        let effect_guard = ticketry_work_management::lock_pipeline_work_item(&run.issue_id).await;
        if self.get(&run.id).await?.status != "running" {
            return Ok(());
        }
        let current = attempt::Entity::find_by_id(&row.id)
            .one(&self.database)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("attempt disappeared")?;
        if !matches!(
            current.status.as_str(),
            "pending" | "running" | "interrupted"
        ) {
            return Ok(());
        }
        if current.status == "pending"
            && merge_turn::Entity::find()
                .filter(merge_turn::Column::StepAttemptId.eq(&current.id))
                .filter(merge_turn::Column::Status.eq("holding"))
                .one(&self.database)
                .await
                .map_err(|e| e.to_string())?
                .is_none()
        {
            return Ok(());
        }
        let recovered = if let Some(base_tip) = row.base_tip.as_deref() {
            match self
                .integration
                .recover(&row.id, worktree_id, base_tip)
                .await
            {
                Ok(result) => result,
                Err(error) => {
                    let diagnostic = error.to_string();
                    self.suspend_merge_effect(run, row, &diagnostic).await?;
                    return Err(diagnostic);
                }
            }
        } else {
            None
        };
        if let Some(integrated) = recovered {
            self.finish_merge(run, row, integrated).await?;
            drop(effect_guard);
            self.advance_locked(&run.id).await?;
        } else {
            self.suspend_merge_effect(run, row, feedback).await?;
            if let Some(agent) = row.agent_run_id.as_deref() {
                if let Err(error) = self.agent.terminate(agent, &row.id).await {
                    self.suspend_merge_effect(
                        run,
                        row,
                        &format!("{feedback} Terminal cleanup failed: {error}"),
                    )
                    .await?;
                    return Err(error);
                }
            }
            self.requeue_interrupted(run, row, feedback, true).await?;
        }
        Ok(())
    }

    pub(crate) async fn requeue_interrupted(
        &self,
        run: &run::Model,
        row: &mut attempt::Model,
        feedback: &str,
        enqueue_now: bool,
    ) -> Result<(), String> {
        row.status = "interrupted".into();
        row.output = Some(feedback.into());
        records::save(&self.database, row.clone(), run).await?;
        turns::release(&self.database, &row.id)
            .await
            .map_err(|e| e.to_string())?;
        let replacement = records::replace_interrupted(&self.database, run, row).await?;
        if !enqueue_now {
            return Ok(());
        }
        let worktree_id = run
            .worktree_id
            .as_deref()
            .ok_or("Merge recovery requires retained worktree")?;
        let tree = worktree::Entity::find_by_id(worktree_id)
            .one(&self.database)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("retained run worktree not found")?;
        turns::enqueue(
            &self.database,
            turns::MergeTurnRequest {
                id: &replacement.id,
                module_id: tree
                    .module_id
                    .as_deref()
                    .ok_or("run worktree has no module")?,
                issue_id: &run.issue_id,
                worktree_id,
                agent_run_id: run.agent_run_id.as_deref().unwrap_or_default(),
                step_attempt_id: &replacement.id,
                requested_at: replacement
                    .requested_at
                    .as_deref()
                    .ok_or("lost turn has no requested-at")?,
            },
        )
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }
}
