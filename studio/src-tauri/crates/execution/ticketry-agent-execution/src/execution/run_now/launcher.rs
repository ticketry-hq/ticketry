use async_trait::async_trait;
use sea_orm::DatabaseConnection;

use ticketry_terminal::TerminalLaunchService;
use ticketry_work_management::LaunchPolicyDecision;

use super::RunNowRun;
use crate::execution::launch_delivery::{self, launch_attempt_id};
use crate::execution::recorded_launch::{another_call_holds_the_launch, recorded_launch};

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
        let launched = match Box::pin(launch_delivery::execute(
            &self.database,
            &self.terminals,
            &cleanup,
            decision,
        ))
        .await
        {
            // The same decision again, after an answer that was lost.
            Err(code) if another_call_holds_the_launch(&code) => {
                recorded_launch(&self.database, launch_attempt_id(decision))
                    .await?
                    .ok_or(code)?
            }
            outcome => outcome?,
        };
        Ok(RunNowRun {
            target_id: decision.task_id.clone(),
            agent: launched.provider.unwrap_or_else(|| decision.provider.clone()),
            agent_run_id: launched.agent_run_id,
        })
    }
}
