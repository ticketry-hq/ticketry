use super::{
    records,
    service::{try_lock, StagePipelineService},
};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use ticketry_entities::{agent_run, merge_turn, stage_pipeline_run as run};

impl StagePipelineService {
    /// Drive waiting turns and failed deliveries from persisted current state.
    /// Shell and Git work in unrelated pipelines are polled independently.
    pub async fn reconcile(&self) -> Vec<String> {
        if !ticketry_edition::has(ticketry_edition::EditionCapability::StagePipelines) {
            return Vec::new();
        }
        let (released, mut errors) = self.maintain_merge_leases().await;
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
            if released.contains(&row.id) {
                continue;
            }
            let service = self.clone();
            // Dropping the pass cancels only this waiter, not its active check.
            tasks.spawn(async move {
                tokio::spawn(async move { service.reconcile_one(&row.id).await })
                    .await
                    .map_err(|error| error.to_string())?
            });
        }

        while let Some(result) = tasks.join_next().await {
            match result {
                Ok(Ok(())) => {}
                Ok(Err(error)) => errors.push(error),
                Err(error) => errors.push(error.to_string()),
            }
        }
        errors
    }

    async fn reconcile_one(&self, run_id: &str) -> Result<(), String> {
        let Some(_guard) = try_lock(run_id) else {
            return Ok(());
        };
        let mut run = self.get(run_id).await?;
        if run.status != "running" {
            return Ok(());
        }
        if let Some(mut attempt) = records::current(&self.database, &run).await? {
            let interrupted_recovery = attempt.status == "interrupted"
                && matches!(
                    attempt.merge_phase.as_deref(),
                    Some(
                        "waiting_for_turn" | "rebasing" | "verifying" | "checking" | "integrating"
                    )
                );
            let lost_effect_turn = attempt.status == "running"
                && matches!(
                    attempt.merge_phase.as_deref(),
                    Some("verifying" | "checking" | "integrating")
                )
                && merge_turn::Entity::find()
                    .filter(merge_turn::Column::StepAttemptId.eq(&attempt.id))
                    .filter(merge_turn::Column::Status.eq("holding"))
                    .one(&self.database)
                    .await
                    .map_err(|e| e.to_string())?
                    .is_none();
            if attempt.step_kind == "merge" && (interrupted_recovery || lost_effect_turn) {
                self.recover_merge_locked(&run, &mut attempt, "The Merge holder ended during verification or checks. Queue position and attempt budget are retained.").await?;
                return Ok(());
            }
            if attempt.status == "running"
                && (attempt.step_kind == "agent"
                    || attempt.purpose == "fix"
                    || attempt.merge_phase.as_deref() == Some("rebasing"))
            {
                if let Some(agent_id) = attempt.agent_run_id.as_deref() {
                    if agent_run::Entity::find_by_id(agent_id)
                        .one(&self.database)
                        .await
                        .map_err(|e| e.to_string())?
                        .is_some_and(|a| a.ended_at.is_some())
                    {
                        self.fail(
                            &mut run,
                            &mut attempt,
                            "agent_exited",
                            "The pipeline agent ended before completing its step.".into(),
                        )
                        .await?;
                    }
                }
            }
        }
        self.advance_locked(run_id).await.map(|_| ())
    }
}
