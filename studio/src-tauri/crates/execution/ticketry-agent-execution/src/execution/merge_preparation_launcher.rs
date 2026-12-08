//! The terminal-backed adapter for worktree merge preparation.
//!
//! Worktree owns the decision and the port; starting the agent is agent
//! execution's job, which is where the Terminal Launch Service lives.

use async_trait::async_trait;
use sea_orm::DatabaseConnection;

use ticketry_terminal::TerminalLaunchService;
use ticketry_work_management::{record, LaunchPolicyDecision};
use ticketry_workspace_runtime::{LaunchedAgent, MergePreparationError, MergePreparationLauncher};

pub struct TerminalMergePreparationLauncher {
    database: DatabaseConnection,
    terminals: TerminalLaunchService,
}

impl TerminalMergePreparationLauncher {
    pub fn new(database: DatabaseConnection, terminals: TerminalLaunchService) -> Self {
        Self {
            database,
            terminals,
        }
    }
}

#[async_trait]
impl MergePreparationLauncher for TerminalMergePreparationLauncher {
    async fn launch(
        &self,
        decision: &LaunchPolicyDecision,
    ) -> Result<LaunchedAgent, MergePreparationError> {
        // Merge preparation stays on the terminal host, whatever the
        // default host says.
        let mut decision = decision.clone();
        decision.host = Some(ticketry_runs::RunHostKind::Terminal.as_str().to_owned());
        let decision = record(&self.database, &decision).await?;
        let cleanup = ticketry_terminal::TerminalCleanupService::with_tmux(self.database.clone());
        let launched = Box::pin(super::launch_delivery::execute(
            &self.database,
            &self.terminals,
            &cleanup,
            &decision,
        ))
        .await
        .map_err(MergePreparationError::launch_failed)?;
        Ok(LaunchedAgent {
            agent: launched.provider.unwrap_or(decision.provider),
            agent_run_id: launched.agent_run_id,
        })
    }
}
