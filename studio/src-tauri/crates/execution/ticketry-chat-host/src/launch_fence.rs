//! The check a ticket launch passes before each T3 step: it still holds its
//! lease (renewed here by compare-and-set), its run has not ended, and
//! neither launch row was rejected by the run's end. One transaction; this
//! sends nothing and never settles: the caller does.

use std::time::Duration;

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement, TransactionTrait};
use ticketry_launch::RunHostError;
use ticketry_runs::{RunsPersistenceErrorCode, RunsServices, MAX_LEASE_SECONDS};

use crate::command_journal::LaunchSteps;
use crate::launch_send::storage;

pub(crate) const READINESS_TIMEOUT_VARIABLE: &str = "TICKETRY_HANDOFF_READINESS_TIMEOUT_SECONDS";
const DEFAULT_READINESS_SECONDS: u64 = 120;
const LEASE_MARGIN_SECONDS: i64 = 120;

/// The handoff readiness timeout, read by name (default 120 s).
pub(crate) fn readiness_timeout() -> Duration {
    Duration::from_secs(
        std::env::var(READINESS_TIMEOUT_VARIABLE)
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|seconds| *seconds > 0)
            .unwrap_or(DEFAULT_READINESS_SECONDS),
    )
}

/// The lease a ticket launch holds: the readiness timeout plus a margin, at
/// most `MAX_LEASE_SECONDS`, as the terminal claimed it.
pub(crate) fn chat_lease_seconds() -> i64 {
    i64::try_from(readiness_timeout().as_secs())
        .unwrap_or(i64::MAX)
        .saturating_add(LEASE_MARGIN_SECONDS)
        .min(MAX_LEASE_SECONDS)
}

/// What the fence found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fence {
    /// The lease is renewed; go on.
    Held,
    /// The lease expired or another owner holds it: send nothing more.
    Lost,
    /// The run ended; the lease is still held, so the caller settles.
    RunEnded,
}

pub(crate) async fn pass_fence(
    runs: &RunsServices,
    database: &DatabaseConnection,
    steps: &LaunchSteps,
    effect_id: &str,
    lease_owner: &str,
    lease_seconds: i64,
) -> Result<Fence, RunHostError> {
    let transaction = database.begin().await.map_err(storage)?;
    if let Err(error) = runs
        .effects()
        .renew_in(&transaction, effect_id, lease_owner, lease_seconds)
        .await
    {
        return match error.code() {
            RunsPersistenceErrorCode::LaunchLeaseNotHeld => Ok(Fence::Lost),
            _ => Err(storage(error)),
        };
    }
    let ended = transaction
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT
               (SELECT ended_at IS NOT NULL FROM agent_runs WHERE id = ?) AS ended,
               (SELECT COUNT(*) FROM t3_thread_commands
                 WHERE command_id IN (?, ?) AND state = 'rejected') AS rejected",
            [
                steps.create.agent_run_id.clone().into(),
                steps.create.command_id.clone().into(),
                steps.first_message.command_id.clone().into(),
            ],
        ))
        .await
        .map_err(storage)?
        .map(|row| {
            let ended = row
                .try_get::<Option<bool>>("", "ended")
                .ok()
                .flatten()
                .unwrap_or(true);
            let rejected = row.try_get::<i64>("", "rejected").unwrap_or(0);
            ended || rejected > 0
        })
        .unwrap_or(true);
    transaction.commit().await.map_err(storage)?;
    Ok(if ended { Fence::RunEnded } else { Fence::Held })
}

#[cfg(test)]
#[path = "launch_fence_tests.rs"]
mod tests;
