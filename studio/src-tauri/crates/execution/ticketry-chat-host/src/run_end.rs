//! The chat host closing a run's thread ends the run.
//!
//! Host archive ⇒ Terminated; host delete, or a 404 once the launch has
//! settled ⇒ Lost; both attributed to [`EndOfLifeOrigin::HostThreadClosed`].
//! A phone or web stop only finishes a turn and is never an end. Ticketry's
//! own End is recorded by `update_agent_run` (the fact plus a cleanup journal
//! row in one transaction); its cleanup is replayed by
//! [`crate::ChatLaunchRecovery`]'s drain on every Ready transition and tick.
//! Nothing here archives or deletes a thread.

use chrono::Utc;
use ticketry_runs::{
    EndOfLifeOrigin, LifecycleService, RunsPersistenceError, TerminalFact, TerminalOutcome,
};

use crate::thread_snapshot::ThreadStanding;

/// The end a standing calls for, if any.
pub(crate) fn host_outcome(standing: ThreadStanding) -> Option<TerminalOutcome> {
    match standing {
        ThreadStanding::Archived => Some(TerminalOutcome::Terminated),
        ThreadStanding::Deleted | ThreadStanding::Missing => Some(TerminalOutcome::Lost),
        ThreadStanding::Present | ThreadStanding::Unreachable => None,
    }
}

/// Ends a settled chat run whose thread the host closed, at T3's time when
/// it gave one. Returns whether the run was ended now.
pub(crate) async fn end_by_host(
    lifecycle: &LifecycleService,
    agent_run_id: &str,
    standing: ThreadStanding,
    host_time: Option<String>,
) -> Result<bool, RunsPersistenceError> {
    let Some(outcome) = host_outcome(standing) else {
        return Ok(false);
    };
    let occurred_at = host_time.unwrap_or_else(|| Utc::now().to_rfc3339());
    let acceptance = lifecycle
        .apply_terminal_fact_attributed(
            TerminalFact {
                agent_run_id: agent_run_id.to_owned(),
                outcome,
                occurred_at,
                exit_code: None,
            },
            EndOfLifeOrigin::HostThreadClosed,
        )
        .await?;
    Ok(acceptance.applied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_closed_thread_ends_a_run() {
        assert_eq!(
            host_outcome(ThreadStanding::Archived),
            Some(TerminalOutcome::Terminated)
        );
        assert_eq!(
            host_outcome(ThreadStanding::Deleted),
            Some(TerminalOutcome::Lost)
        );
        assert_eq!(
            host_outcome(ThreadStanding::Missing),
            Some(TerminalOutcome::Lost)
        );
        assert_eq!(host_outcome(ThreadStanding::Present), None);
        assert_eq!(host_outcome(ThreadStanding::Unreachable), None);
    }
}
