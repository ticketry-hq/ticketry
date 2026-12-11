//! The app composes each higher-tier crate's pending-work check for a board
//! join. Work Management runs them inside its reserved write transaction.

use sea_orm::DatabaseTransaction;
use ticketry_work_management::{JoinQuiescence, PendingWorkCheck};

/// Terminal cleanup, workspace operations and merge turns on this Mac.
pub(super) struct DesktopJoinQuiescence;

impl JoinQuiescence for DesktopJoinQuiescence {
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

#[cfg(test)]
mod tests {
    use sea_orm::{ConnectionTrait, Database, TransactionTrait};

    use super::*;

    async fn pending(setup: &str) -> bool {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        if !setup.is_empty() {
            db.execute_unprepared(setup).await.unwrap();
        }
        let transaction = db.begin().await.unwrap();
        DesktopJoinQuiescence
            .has_pending_work(&transaction)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn each_higher_tier_source_holds_the_join() {
        assert!(!pending("").await);
        assert!(
            pending(
                "CREATE TABLE terminal_cleanup_effects (state TEXT);
                 INSERT INTO terminal_cleanup_effects VALUES ('leased');"
            )
            .await
        );
        assert!(
            pending(
                "CREATE TABLE workspace_operations (state TEXT);
                 INSERT INTO workspace_operations VALUES ('prepared');"
            )
            .await
        );
        assert!(
            pending(
                "CREATE TABLE merge_turns (id TEXT);
                 INSERT INTO merge_turns VALUES ('turn');"
            )
            .await
        );
    }
}
