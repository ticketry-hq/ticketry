use super::{records, service::StagePipelineService, turns};
use sea_orm::EntityTrait;
use ticketry_entities::{
    stage_pipeline_run as run, stage_pipeline_step_attempt as attempt, worktree,
};
use ticketry_work_management::StagePipelineStepKind;

impl StagePipelineService {
    pub(crate) async fn merge_advance(
        &self,
        run: &mut run::Model,
        row: &mut attempt::Model,
    ) -> Result<(), String> {
        let _admission_guard =
            ticketry_work_management::lock_pipeline_work_item(&run.issue_id).await;
        if self.get(&run.id).await?.status != "running" {
            return Ok(());
        }
        if row.status == "interrupted"
            && matches!(
                row.merge_phase.as_deref(),
                Some("rebasing" | "waiting_for_turn")
            )
        {
            turns::release(&self.database, &row.id)
                .await
                .map_err(|e| e.to_string())?;
            if let Some(agent) = row.agent_run_id.as_deref() {
                self.agent.terminate(agent, &row.id).await?;
            }
            *row = records::replace_interrupted(&self.database, run, row).await?;
        }
        if row.merge_phase.as_deref() == Some("rebasing") {
            return Ok(());
        }
        // Startup recovery probes uncertain effects before restoring waiters.
        if matches!(
            row.merge_phase.as_deref(),
            Some("verifying" | "checking" | "integrating")
        ) {
            return Ok(());
        }
        let worktree_id = run
            .worktree_id
            .as_deref()
            .ok_or("Merge requires an owned run worktree")?;
        let worktree = worktree::Entity::find_by_id(worktree_id)
            .one(&self.database)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("run worktree not found")?;
        if row.merge_phase.as_deref() == Some("blocked_on_base") {
            match self.integration.base_tip(worktree_id).await {
                Ok(_) => *row = records::replace_interrupted(&self.database, run, row).await?,
                Err(error)
                    if matches!(
                        error.code_str(),
                        "run_worktree_base_dirty" | "run_worktree_base_operation_in_progress"
                    ) =>
                {
                    return Ok(())
                }
                Err(error) => {
                    self.merge_error(run, row, error).await?;
                    return Ok(());
                }
            }
        }
        let requested_at = row.requested_at.clone().unwrap_or_else(records::now);
        if row.requested_at.is_none() || row.merge_phase.as_deref() != Some("waiting_for_turn") {
            row.requested_at = Some(requested_at.clone());
            row.merge_phase = Some("waiting_for_turn".into());
            *row = records::save(&self.database, row.clone(), run).await?;
        }
        turns::enqueue(
            &self.database,
            turns::MergeTurnRequest {
                id: &row.id,
                module_id: worktree
                    .module_id
                    .as_deref()
                    .ok_or("run worktree has no module")?,
                issue_id: &run.issue_id,
                worktree_id,
                agent_run_id: run.agent_run_id.as_deref().unwrap_or_default(),
                step_attempt_id: &row.id,
                requested_at: &requested_at,
            },
        )
        .await
        .map_err(|e| e.to_string())?;
        let instant = self.clock.now();
        let now = instant.to_rfc3339_opts(chrono::SecondsFormat::Nanos, true);
        let expires = (instant + chrono::Duration::seconds(super::clock::MERGE_LEASE_SECONDS))
            .to_rfc3339_opts(chrono::SecondsFormat::Nanos, true);
        if !turns::acquire(&self.database, &row.id, &now, &expires)
            .await
            .map_err(|e| e.to_string())?
        {
            return Ok(());
        }
        let base_tip = match self.integration.base_tip(worktree_id).await {
            Ok(tip) => tip,
            Err(error) => {
                self.merge_error(run, row, error).await?;
                return Ok(());
            }
        };
        row.base_tip = Some(base_tip.clone());
        row.merge_phase = Some("rebasing".into());
        row.status = "running".into();
        row.delivery_marker = Some(row.id.clone());
        *row = records::save(&self.database, row.clone(), run).await?;
        let pipeline = Self::definition(run)?;
        let checks = pipeline.steps[..run.current_step_index as usize]
            .iter()
            .filter(|s| s.kind == StagePipelineStepKind::Shell)
            .map(|s| format!("- {}: {}", s.name, s.command.as_deref().unwrap_or_default()))
            .collect::<Vec<_>>()
            .join("\n");
        let failure = self
            .last_failure(run, run.current_step_index)
            .await?
            .unwrap_or_default();
        let prompt = format!("Merge step (attempt {} of 3; {} attempts remaining).\nWorktree: {}\nBranch: {}\nBase branch: {}\nBase tip SHA: {}\nRe-run checks:\n{}\n{}\nRebase the recorded branch onto this base tip, resolve conflicts, and commit. Keep the checkout clean. Call complete_pipeline_step when finished; Ticketry verifies, re-runs checks, and advances the base with fast-forward only.",
            row.attempt_number, 4 - row.attempt_number, worktree.path, worktree.branch, worktree.base_branch, base_tip, checks, failure);
        let decision = Self::decision(run)?;
        match self
            .agent
            .deliver(&decision, run.agent_run_id.as_deref(), prompt, &row.id)
            .await
        {
            Ok(agent) => {
                row.agent_run_id = Some(agent.clone());
                run.agent_run_id = Some(agent.clone());
                *row = records::save(&self.database, row.clone(), run).await?;
                *run = records::save_run(&self.database, run.clone()).await?;
                turns::bind_agent(&self.database, &row.id, &agent)
                    .await
                    .map_err(|e| e.to_string())?;
            }
            Err(error) => self.fail(run, row, "delivery_failed", error).await?,
        }
        Ok(())
    }

    pub(crate) async fn merge_complete(
        &self,
        run: &mut run::Model,
        row: &mut attempt::Model,
    ) -> Result<(), String> {
        let worktree_id = run
            .worktree_id
            .clone()
            .ok_or("Merge requires run worktree")?;
        let base_tip = row
            .base_tip
            .clone()
            .ok_or("Merge has no verified base tip")?;
        {
            let _guard = ticketry_work_management::lock_pipeline_work_item(&run.issue_id).await;
            if !self.merge_attempt_live(run, row).await? {
                return Ok(());
            }
            row.merge_phase = Some("verifying".into());
            *row = records::save(&self.database, row.clone(), run).await?;
        }
        let verified = match self.integration.verify(&worktree_id, &base_tip).await {
            Ok(verified) => verified,
            Err(error) => {
                let _guard = ticketry_work_management::lock_pipeline_work_item(&run.issue_id).await;
                if !self.merge_attempt_live(run, row).await? {
                    return Ok(());
                }
                self.merge_error(run, row, error).await?;
                return Ok(());
            }
        };
        {
            let _guard = ticketry_work_management::lock_pipeline_work_item(&run.issue_id).await;
            if !self.merge_attempt_live(run, row).await? {
                return Ok(());
            }
            row.merge_phase = Some("checking".into());
            *row = records::save(&self.database, row.clone(), run).await?;
        }
        let pipeline = Self::definition(run)?;
        for step in &pipeline.steps[..run.current_step_index as usize] {
            if step.kind != StagePipelineStepKind::Shell {
                continue;
            }
            let check_id = records::id();
            let result = super::shell::run(
                std::path::Path::new(&run.checkout_path),
                &check_id,
                step.command.as_deref().ok_or("shell step has no command")?,
                step.timeout_seconds.unwrap_or(1800),
            )
            .await;
            let _check_guard =
                ticketry_work_management::lock_pipeline_work_item(&run.issue_id).await;
            if !self.merge_attempt_live(run, row).await? {
                return Ok(());
            }
            match result {
                Ok(result) => {
                    row.exit_code = Some(result.exit_code);
                    row.full_log_path = Some(result.log_path);
                    if result.exit_code != 0 || result.timed_out {
                        self.fail(
                            run,
                            row,
                            if result.timed_out {
                                "timed_out"
                            } else {
                                "exit_nonzero"
                            },
                            result.output,
                        )
                        .await?;
                        return Ok(());
                    }
                }
                Err(error) => {
                    self.fail(run, row, "checkout_unavailable", error).await?;
                    return Ok(());
                }
            }
        }
        row.merge_phase = Some("integrating".into());
        let _effect_guard = ticketry_work_management::lock_pipeline_work_item(&run.issue_id).await;
        if !self.merge_attempt_live(run, row).await? {
            return Ok(());
        }
        *row = records::save(&self.database, row.clone(), run).await?;
        match self.integration.integrate(&row.id, &verified).await {
            Ok(result) => {
                self.finish_merge(run, row, result).await?;
            }
            Err(error) => {
                match self
                    .integration
                    .recover(&row.id, &worktree_id, &base_tip)
                    .await
                {
                    Ok(Some(result)) => self.finish_merge(run, row, result).await?,
                    Ok(None) => self.merge_error(run, row, error).await?,
                    Err(recovery) => {
                        self.suspend_merge_effect(
                            run,
                            row,
                            &format!("{error} Recovery is pending: {recovery}"),
                        )
                        .await?
                    }
                }
            }
        }
        Ok(())
    }

    pub(crate) async fn fail(
        &self,
        run: &mut run::Model,
        row: &mut attempt::Model,
        code: &str,
        output: String,
    ) -> Result<(), String> {
        // Release even when recording the failure cannot commit; a rejected
        // attempt must never keep a sibling's module turn hostage.
        if row.step_kind == "merge" {
            turns::release(&self.database, &row.id)
                .await
                .map_err(|e| e.to_string())?;
        }
        row.status = "failed".into();
        row.failure_reason = Some(code.to_owned());
        row.output = Some(output.clone());
        *row = records::save(&self.database, row.clone(), run).await?;
        if row.attempt_number >= 3 {
            run.status = "held".into();
            run.held_reason = Some(output);
            *run = records::save_run(&self.database, run.clone()).await?;
        }
        Ok(())
    }

    pub(crate) async fn rerun_preceding_checks(&self, run: &run::Model) -> Result<(), String> {
        let definition = Self::definition(run)?;
        let preceding = &definition.steps[..run.current_step_index as usize];
        let start = preceding
            .iter()
            .rposition(|s| s.kind == StagePipelineStepKind::Agent)
            .map(|i| i + 1)
            .unwrap_or(0);
        for step in &preceding[start..] {
            if step.kind != StagePipelineStepKind::Shell {
                continue;
            }
            let result = super::shell::run(
                std::path::Path::new(&run.checkout_path),
                &records::id(),
                step.command.as_deref().unwrap_or_default(),
                step.timeout_seconds.unwrap_or(1800),
            )
            .await?;
            if result.exit_code != 0 || result.timed_out {
                return Err(result.output);
            }
        }
        Ok(())
    }
}
