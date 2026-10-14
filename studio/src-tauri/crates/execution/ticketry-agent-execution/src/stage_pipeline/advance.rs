use super::{
    records,
    service::{lock, StagePipelineService},
};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter};
use ticketry_entities::{stage_pipeline_run as run, stage_pipeline_step_attempt as attempt};
use ticketry_work_management::StagePipelineStepKind;

impl StagePipelineService {
    pub async fn advance(&self, run_id: &str) -> Result<run::Model, String> {
        if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
            return Err("edition_feature_unavailable".into());
        }
        // Awaiting callers may have a shorter deadline than a Shell check.
        // The worker retains the run lock and persists its result independently.
        let service = self.clone();
        let run_id = run_id.to_owned();
        tokio::spawn(async move {
            let _guard = lock(&run_id).await;
            service.advance_locked(&run_id).await
        })
        .await
        .map_err(|error| error.to_string())?
    }

    pub(crate) async fn advance_locked(&self, run_id: &str) -> Result<run::Model, String> {
        let mut run = self.get(run_id).await?;
        if run.status != "running" {
            return Ok(run);
        }
        let pipeline = Self::definition(&run)?;
        let decision = Self::decision(&run)?;
        loop {
            if self.get(run_id).await?.status != "running" {
                return self.get(run_id).await;
            }
            let Some(step) = pipeline.steps.get(run.current_step_index as usize) else {
                let _success_guard =
                    ticketry_work_management::lock_pipeline_work_item(&run.issue_id).await;
                if self.get(run_id).await?.status != "running" {
                    return self.get(run_id).await;
                }
                return self.finish_success(run).await;
            };
            let mut previous = records::current(&self.database, &run).await?;
            if let Some(row) = previous.as_mut() {
                self.recover_shell_locked(&run, row).await?;
                if row.status == "interrupted" && row.step_kind == "shell" && row.purpose != "fix" {
                    previous = Some(records::replace_interrupted(&self.database, &run, row).await?);
                }
            }
            let mut row = match previous {
                Some(row) if row.status == "passed" => {
                    run.current_step_index += 1;
                    run = records::save_run(&self.database, run).await?;
                    continue;
                }
                Some(row) if row.status == "failed" => {
                    if row.step_kind == "merge"
                        && row.failure_reason.as_deref() == Some("timed_out")
                    {
                        if let Some(agent) = row.agent_run_id.as_deref() {
                            self.agent.terminate(agent, &row.id).await?;
                        }
                    }
                    if row.attempt_number >= 3 {
                        run.status = "held".into();
                        run.held_reason = row.output.clone();
                        return records::save_run(&self.database, run).await;
                    }
                    records::pending(&run, &step.id, kind(step.kind), row.attempt_number + 1)
                        .insert(&self.database)
                        .await
                        .map_err(|e| e.to_string())?
                }
                Some(row) => row,
                None => records::pending(&run, &step.id, kind(step.kind), 1)
                    .insert(&self.database)
                    .await
                    .map_err(|e| e.to_string())?,
            };
            if step.kind == StagePipelineStepKind::Merge {
                self.merge_advance(&mut run, &mut row).await?;
                return self.get(run_id).await;
            }
            if row.status == "running" {
                return Ok(run);
            }
            row.status = "running".into();
            row = records::save(&self.database, row, &run).await?;
            if step.kind == StagePipelineStepKind::Agent {
                let _delivery_guard =
                    ticketry_work_management::lock_pipeline_work_item(&run.issue_id).await;
                if self.get(run_id).await?.status != "running" {
                    return self.get(run_id).await;
                }
                let previous_failure = self.last_failure(&run, run.current_step_index).await?;
                let prompt = format!("{}\n\nPipeline step {} of {}: {}\n{}\nStep skills: {}\n{}\nCall complete_pipeline_step when finished. Ticketry owns the success move.",
                    decision.prompt, run.current_step_index + 1, pipeline.steps.len(), step.name,
                    step.prompt.as_deref().unwrap_or_default(), step.skills.join(", "), previous_failure.unwrap_or_default());
                row.delivery_marker = Some(row.id.clone());
                records::save(&self.database, row.clone(), &run).await?;
                match self
                    .agent
                    .deliver(&decision, run.agent_run_id.as_deref(), prompt, &row.id)
                    .await
                {
                    Ok(agent_run_id) => {
                        run.agent_run_id = Some(agent_run_id.clone());
                        row.agent_run_id = Some(agent_run_id);
                        records::save(&self.database, row, &run).await?;
                        return records::save_run(&self.database, run).await;
                    }
                    Err(error) => {
                        self.fail(&mut run, &mut row, "delivery_failed", error)
                            .await?;
                        continue;
                    }
                }
            }
            let result = super::shell::run(
                std::path::Path::new(&run.checkout_path),
                &row.id,
                step.command.as_deref().ok_or("shell step has no command")?,
                step.timeout_seconds.unwrap_or(1800),
            )
            .await;
            // Work-item cancellation may have committed while the check ran.
            if self.get(run_id).await?.status != "running" {
                return self.get(run_id).await;
            }
            match result {
                Ok(result) => {
                    row.exit_code = Some(result.exit_code);
                    row.output = Some(result.output.clone());
                    row.full_log_path = Some(result.log_path);
                    if result.exit_code == 0 && !result.timed_out {
                        row.status = "passed".into();
                        records::save(&self.database, row, &run).await?;
                    } else {
                        self.fail(
                            &mut run,
                            &mut row,
                            if result.timed_out {
                                "timed_out"
                            } else {
                                "exit_nonzero"
                            },
                            result.output,
                        )
                        .await?;
                        // A shell repair is delivered through the same agent seam.
                        // The check stays current; completing its fixing Agent re-runs it.
                        if run.status == "held" {
                            return Ok(run);
                        }
                        if pipeline.steps[..run.current_step_index as usize]
                            .iter()
                            .any(|s| s.kind == StagePipelineStepKind::Agent)
                        {
                            let repair = format!("Repair failed check {}:\n{}\nCall complete_pipeline_step when repaired; the preceding checks will be re-run.", step.name, row.output.as_deref().unwrap_or_default());
                            row.purpose = "fix".into();
                            row.status = "running".into();
                            row.delivery_marker = Some(row.id.clone());
                            row = records::save(&self.database, row, &run).await?;
                            let agent = self
                                .agent
                                .deliver(&decision, run.agent_run_id.as_deref(), repair, &row.id)
                                .await?;
                            row.agent_run_id = Some(agent.clone());
                            run.agent_run_id = Some(agent);
                            records::save(&self.database, row, &run).await?;
                            return records::save_run(&self.database, run).await;
                        }
                        run.status = "held".into();
                        run.held_reason = row.output;
                        return records::save_run(&self.database, run).await;
                    }
                }
                Err(error) => {
                    self.fail(&mut run, &mut row, "checkout_unavailable", error)
                        .await?;
                    return Ok(run);
                }
            }
        }
    }

    pub async fn complete(
        &self,
        agent_run_id: &str,
        success: bool,
        summary: Option<String>,
    ) -> Result<run::Model, String> {
        if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
            return Err("edition_feature_unavailable".into());
        }
        let candidate = run::Entity::find()
            .filter(run::Column::AgentRunId.eq(agent_run_id))
            .filter(run::Column::Status.eq("running"))
            .one(&self.database)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("no current pipeline agent step")?;
        let _guard = lock(&candidate.id).await;
        let mut run = self.get(&candidate.id).await?;
        let mut row = records::current(&self.database, &run)
            .await?
            .ok_or("no current step attempt")?;
        if row.status != "running" || row.agent_run_id.as_deref() != Some(agent_run_id) {
            return Err("no current pipeline agent step".into());
        }
        if row.step_kind == "shell" && row.purpose != "fix" {
            return Err("shell checks cannot be completed by an agent".into());
        }
        if row.step_kind == "merge" && row.merge_phase.as_deref() != Some("rebasing") {
            return Err("Merge is not an active agent step".into());
        }
        row.agent_summary = summary.clone();
        if !success {
            self.fail(
                &mut run,
                &mut row,
                "agent_reported_failure",
                summary.unwrap_or_else(|| "agent reported failure".into()),
            )
            .await?;
        } else if row.step_kind == "merge" {
            self.merge_complete(&mut run, &mut row).await?;
        } else if row.purpose == "fix" {
            row.status = "failed".into();
            records::save(&self.database, row, &run).await?;
            // Earlier checks between the fixing Agent and this failure also run again.
            self.rerun_preceding_checks(&run).await?;
        } else {
            row.status = "passed".into();
            records::save(&self.database, row, &run).await?;
        }
        self.advance_locked(&run.id).await
    }

    pub(crate) async fn last_failure(
        &self,
        run: &run::Model,
        step_index: i32,
    ) -> Result<Option<String>, String> {
        use sea_orm::QueryOrder;
        attempt::Entity::find()
            .filter(attempt::Column::PipelineRunId.eq(&run.id))
            .filter(attempt::Column::StepIndex.eq(step_index))
            .filter(attempt::Column::FailureReason.is_not_null())
            .order_by_desc(attempt::Column::AttemptNumber)
            .one(&self.database)
            .await
            .map(|r| r.and_then(|r| r.output))
            .map_err(|e| e.to_string())
    }
}

pub(crate) fn kind(kind: StagePipelineStepKind) -> &'static str {
    match kind {
        StagePipelineStepKind::Agent => "agent",
        StagePipelineStepKind::Shell => "shell",
        StagePipelineStepKind::Merge => "merge",
    }
}
