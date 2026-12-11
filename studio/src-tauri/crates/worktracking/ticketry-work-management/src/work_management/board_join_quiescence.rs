//! A join replaces the board only while this Mac has no live or pending local
//! work. Work Management checks the run records of its own tier; crates above
//! it own their journals, so the app composes their checks and passes them in.
//! Every check runs inside the join's reserved write transaction, so no new
//! work can start between the check and the replacement.

use std::{future::Future, pin::Pin};

use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, DbErr, Statement};

use super::board_join_error::{BoardJoinError, BoardJoinRefusal};

/// The answer of one [`JoinQuiescence`] check.
pub type PendingWorkCheck<'t> = Pin<Box<dyn Future<Output = Result<bool, DbErr>> + Send + 't>>;

/// Pending work owned by crates above Work Management, such as terminal
/// cleanup, workspace operations and merge turns.
pub trait JoinQuiescence: Send + Sync {
    /// Whether any such work is pending. A table that is not installed holds
    /// no pending work.
    fn has_pending_work<'t>(&'t self, transaction: &'t DatabaseTransaction)
        -> PendingWorkCheck<'t>;
}

const LIVE_RUNS: (&str, &str) = (
    "agent_runs",
    "SELECT 1 FROM agent_runs WHERE ended_at IS NULL LIMIT 1",
);

const PENDING_RUN_WORK: [(&str, &str); 3] = [
    (
        "t3_cleanup_journal",
        "SELECT 1 FROM t3_cleanup_journal WHERE state IN ('pending', 'interrupted') LIMIT 1",
    ),
    (
        "runs_launch_effects",
        "SELECT 1 FROM runs_launch_effects
         WHERE state IN ('prepared', 'leased', 'cleanup_pending') LIMIT 1",
    ),
    (
        "board_chat_move_receipts",
        "SELECT 1 FROM board_chat_move_receipts WHERE phase = 'prepared' LIMIT 1",
    ),
];

pub(crate) async fn ensure_quiescent(
    transaction: &DatabaseTransaction,
    above: &dyn JoinQuiescence,
) -> Result<(), BoardJoinError> {
    if pending(transaction, LIVE_RUNS).await? {
        return Err(BoardJoinRefusal::LiveRun.into());
    }
    for check in PENDING_RUN_WORK {
        if pending(transaction, check).await? {
            return Err(BoardJoinRefusal::PendingWork.into());
        }
    }
    if above.has_pending_work(transaction).await? {
        return Err(BoardJoinRefusal::PendingWork.into());
    }
    Ok(())
}

async fn pending(
    transaction: &impl ConnectionTrait,
    (table, sql): (&str, &str),
) -> Result<bool, DbErr> {
    let installed = transaction
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?",
            [table.into()],
        ))
        .await?
        .is_some();
    Ok(installed
        && transaction
            .query_one_raw(Statement::from_string(DbBackend::Sqlite, sql))
            .await?
            .is_some())
}

#[cfg(test)]
mod tests {
    use sea_orm::{Database, TransactionTrait};

    use super::*;

    struct Idle;

    impl JoinQuiescence for Idle {
        fn has_pending_work<'t>(&'t self, _: &'t DatabaseTransaction) -> PendingWorkCheck<'t> {
            Box::pin(async { Ok(false) })
        }
    }

    struct Busy;

    impl JoinQuiescence for Busy {
        fn has_pending_work<'t>(&'t self, _: &'t DatabaseTransaction) -> PendingWorkCheck<'t> {
            Box::pin(async { Ok(true) })
        }
    }

    #[tokio::test]
    async fn a_store_without_run_tables_is_quiescent() {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        let transaction = db.begin().await.unwrap();
        ensure_quiescent(&transaction, &Idle).await.unwrap();
    }

    #[tokio::test]
    async fn live_runs_and_pending_work_above_this_tier_refuse_the_join() {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        let transaction = db.begin().await.unwrap();
        let error = ensure_quiescent(&transaction, &Busy).await.unwrap_err();
        assert!(
            matches!(error, BoardJoinError::Refused(BoardJoinRefusal::PendingWork)),
            "{error:?}"
        );
        assert_eq!(
            error.to_string(),
            "Wait for this Mac's pending run or workspace actions before joining a board."
        );

        transaction
            .execute_unprepared(
                "CREATE TABLE agent_runs (ended_at TEXT); INSERT INTO agent_runs VALUES (NULL);",
            )
            .await
            .unwrap();
        let error = ensure_quiescent(&transaction, &Idle).await.unwrap_err();
        assert!(
            matches!(error, BoardJoinError::Refused(BoardJoinRefusal::LiveRun)),
            "{error:?}"
        );
        assert_eq!(
            error.to_string(),
            "End live runs on this Mac before joining a board."
        );
    }
}
