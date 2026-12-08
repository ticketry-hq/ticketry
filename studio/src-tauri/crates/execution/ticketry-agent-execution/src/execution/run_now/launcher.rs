use async_trait::async_trait;
use sea_orm::DatabaseConnection;

use ticketry_terminal::TerminalLaunchService;
use ticketry_work_management::LaunchPolicyDecision;

use super::RunNowRun;

#[async_trait]
pub trait RunNowLauncher: Send + Sync {
    async fn launch(&self, decision: &LaunchPolicyDecision) -> Result<RunNowRun, String>;
}

pub struct TerminalRunNowLauncher {
    database: DatabaseConnection,
    terminals: TerminalLaunchService,
}

impl TerminalRunNowLauncher {
    pub fn new(database: DatabaseConnection, terminals: TerminalLaunchService) -> Self {
        Self {
            database,
            terminals,
        }
    }
}

#[async_trait]
impl RunNowLauncher for TerminalRunNowLauncher {
    async fn launch(&self, decision: &LaunchPolicyDecision) -> Result<RunNowRun, String> {
        let cleanup = ticketry_terminal::TerminalCleanupService::with_tmux(self.database.clone());
        let launched = Box::pin(crate::execution::launch_delivery::execute(
            &self.database,
            &self.terminals,
            &cleanup,
            decision,
        ))
        .await?;
        Ok(RunNowRun {
            target_id: decision.task_id.clone(),
            agent: launched.provider.unwrap_or_else(|| decision.provider.clone()),
            agent_run_id: launched.agent_run_id,
        })
    }
}
