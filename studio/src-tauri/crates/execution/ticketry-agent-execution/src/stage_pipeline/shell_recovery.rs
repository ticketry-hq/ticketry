//! A running Shell without its run-lock owner was interrupted by shutdown.
use super::{records, service::StagePipelineService};
use ticketry_entities::{stage_pipeline_run as run, stage_pipeline_step_attempt as attempt};

impl StagePipelineService {
    /// The caller owns the run lock, so no live check can own this row.
    pub(crate) async fn recover_shell_locked(
        &self,
        run: &run::Model,
        row: &mut attempt::Model,
    ) -> Result<(), String> {
        if row.step_kind != "shell" || row.purpose == "fix" || row.status != "running" {
            return Ok(());
        }
        row.status = "interrupted".into();
        row.output = Some("Ticketry interrupted this Shell check before its result was recorded. The check will retry without spending its attempt budget.".into());
        *row = records::save(&self.database, row.clone(), run).await?;
        Ok(())
    }
}
