//! The same higher-tier pending-work checks the desktop app passes to a join.

use sea_orm::DatabaseTransaction;
use ticketry_work_management::{JoinQuiescence, PendingWorkCheck};

pub struct AppJoinQuiescence;

impl JoinQuiescence for AppJoinQuiescence {
    fn has_pending_work<'t>(
        &'t self,
        transaction: &'t DatabaseTransaction,
    ) -> PendingWorkCheck<'t> {
        Box::pin(async move {
            Ok(
                ticketry_terminal::has_pending_terminal_cleanup(transaction).await?
                    || ticketry_workspace_runtime::has_pending_workspace_operations(transaction)
                        .await?
                    || ticketry_agent_execution::has_open_merge_turns(transaction).await?,
            )
        })
    }
}
