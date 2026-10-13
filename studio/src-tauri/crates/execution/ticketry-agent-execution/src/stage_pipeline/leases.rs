//! Lease maintenance runs outside pipeline locks so long checks cannot starve it.
use super::{
    clock::{MERGE_HOLD_SECONDS, MERGE_LEASE_SECONDS, MERGE_RENEW_SECONDS},
    service::StagePipelineService,
    turns,
};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use std::collections::HashSet;
use ticketry_entities::{agent_run, merge_turn, stage_pipeline_step_attempt as attempt};

impl StagePipelineService {
    pub(crate) async fn maintain_merge_leases(&self) -> (HashSet<String>, Vec<String>) {
        let holders = match merge_turn::Entity::find()
            .filter(merge_turn::Column::Status.eq("holding"))
            .all(&self.database)
            .await
        {
            Ok(rows) => rows,
            Err(error) => return (HashSet::new(), vec![error.to_string()]),
        };
        let mut released = HashSet::new();
        let mut errors = Vec::new();
        for holder in holders {
            match self.maintain_turn(holder).await {
                Ok((run_id, diagnostic)) => {
                    if let Some(run_id) = run_id {
                        released.insert(run_id);
                    }
                    if let Some(diagnostic) = diagnostic {
                        errors.push(diagnostic);
                    }
                }
                Err(error) => errors.push(error),
            }
        }
        (released, errors)
    }

    async fn maintain_turn(
        &self,
        holder: merge_turn::Model,
    ) -> Result<(Option<String>, Option<String>), String> {
        let Some(mut row) = attempt::Entity::find_by_id(&holder.step_attempt_id)
            .one(&self.database)
            .await
            .map_err(|e| e.to_string())?
        else {
            turns::release(&self.database, &holder.step_attempt_id)
                .await
                .map_err(|e| e.to_string())?;
            return Ok((None, None));
        };
        let mut run = self.get(&row.pipeline_run_id).await?;
        if run.status != "running"
            || !matches!(row.status.as_str(), "running" | "pending" | "interrupted")
        {
            let _guard = ticketry_work_management::lock_pipeline_work_item(&run.issue_id).await;
            run = self.get(&run.id).await?;
            row = attempt::Entity::find_by_id(&row.id)
                .one(&self.database)
                .await
                .map_err(|e| e.to_string())?
                .ok_or("attempt disappeared")?;
            if run.status != "running"
                || !matches!(row.status.as_str(), "running" | "pending" | "interrupted")
            {
                turns::release(&self.database, &row.id)
                    .await
                    .map_err(|e| e.to_string())?;
            }
            return Ok((None, None));
        }
        let now = self.clock.now();
        let acquired = chrono::DateTime::parse_from_rfc3339(
            holder
                .acquired_at
                .as_deref()
                .ok_or("holding turn has no acquired-at")?,
        )
        .map_err(|e| e.to_string())?;
        let expires = chrono::DateTime::parse_from_rfc3339(
            holder
                .lease_expires_at
                .as_deref()
                .ok_or("holding turn has no lease expiry")?,
        )
        .map_err(|e| e.to_string())?;
        let over_ceiling = now.signed_duration_since(acquired).num_seconds() >= MERGE_HOLD_SECONDS;
        let live = if now >= expires || over_ceiling {
            if let Some(agent) = row.agent_run_id.as_deref() {
                agent_run::Entity::find_by_id(agent)
                    .one(&self.database)
                    .await
                    .map_err(|e| e.to_string())?
                    .is_some_and(|run| run.ended_at.is_none())
            } else {
                false
            }
        } else {
            true
        };
        if now >= expires {
            if !live {
                let _guard = ticketry_work_management::lock_pipeline_work_item(&run.issue_id).await;
                row = attempt::Entity::find_by_id(&row.id)
                    .one(&self.database)
                    .await
                    .map_err(|e| e.to_string())?
                    .ok_or("attempt disappeared")?;
                if !matches!(row.status.as_str(), "pending" | "running" | "interrupted") {
                    return Ok((None, None));
                }
                let recovered = if let (Some(tree), Some(base)) =
                    (run.worktree_id.as_deref(), row.base_tip.as_deref())
                {
                    match self.integration.recover(&row.id, tree, base).await {
                        Ok(result) => result,
                        Err(error) => {
                            let diagnostic = error.to_string();
                            self.suspend_merge_effect(&run, &mut row, &diagnostic)
                                .await?;
                            return Ok((Some(run.id), Some(diagnostic)));
                        }
                    }
                } else {
                    None
                };
                if let Some(integrated) = recovered {
                    self.finish_merge(&run, &mut row, integrated).await?;
                } else {
                    self.requeue_interrupted(&run, &mut row, "The Merge lease expired after its holder ended. The queue position and attempt budget are retained.", false).await?;
                }
                return Ok((Some(run.id), None));
            }
        }
        if live && over_ceiling {
            let _guard = ticketry_work_management::lock_pipeline_work_item(&run.issue_id).await;
            let current = attempt::Entity::find_by_id(&row.id)
                .one(&self.database)
                .await
                .map_err(|e| e.to_string())?
                .ok_or("attempt disappeared")?;
            if !matches!(
                current.status.as_str(),
                "pending" | "running" | "interrupted"
            ) {
                return Ok((None, None));
            }
            self.fail(&mut run, &mut row, "timed_out", "The Merge attempt exceeded its 30 minute hold ceiling. Retry with the timeout feedback; the run worktree is retained.".into()).await?;
            drop(_guard);
            let diagnostic = if let Some(agent) = row.agent_run_id.as_deref() {
                self.agent.terminate(agent, &row.id).await.err()
            } else {
                None
            };
            return Ok((Some(run.id), diagnostic));
        }
        if expires.signed_duration_since(now).num_seconds()
            <= MERGE_LEASE_SECONDS - MERGE_RENEW_SECONDS
        {
            let expiry = (now + chrono::Duration::seconds(MERGE_LEASE_SECONDS))
                .to_rfc3339_opts(chrono::SecondsFormat::Nanos, true);
            turns::renew(&self.database, &row.id, &expiry)
                .await
                .map_err(|e| e.to_string())?;
        }
        Ok((None, None))
    }
}
