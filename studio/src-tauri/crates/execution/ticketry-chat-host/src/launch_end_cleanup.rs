//! End cleanup for [`ChatLaunchRecovery`]: interrupting the T3 work of
//! chat runs a person ended, as journaled by the end transaction, on recovery
//! passes and, backed off, on the watcher's live polls. The steps themselves
//! are `run_cleanup`'s, a ticket run's child threads included, and so is the
//! re-read that confirms them idle; a pass never waits for a busy thread.

use std::time::Duration;

use super::{log, ChatLaunchRecovery, RecoveryPass};
use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::command_journal::{CleanupRow, CommandJournal};
use crate::run_cleanup::{
    confirm_idle, finish_cleanup, run_and_child_threads, stop_threads, CleanupConfirmation,
};
use crate::run_threads::{launch_unsettled, on_other_environment};

impl ChatLaunchRecovery {
    /// Only the End cleanups a live poll owes: untried ones, and tried ones
    /// whose backoff from `base` has passed (see [`CleanupRow`]).
    pub(crate) async fn drain_due_cleanups(&self, base: Duration) -> RecoveryPass {
        let mut pass = RecoveryPass::default();
        if let Ok(endpoint) = self.host.ready_endpoint() {
            self.drain_cleanups(&endpoint, &mut pass, Some(base)).await;
            crate::thread_settle_drain::drain(&self.host, &endpoint).await;
        }
        pass
    }

    /// Ended runs recorded by the end transaction: stop their T3 work. With
    /// `live`, only the rows due on a live poll. A run whose launch is still
    /// prepared or being sent waits: a thread read now could miss the turn
    /// the send is about to start. A pass that could not read T3 still counts
    /// as an attempt, so the row backs off instead of being retried at once.
    pub(super) async fn drain_cleanups(
        &self,
        endpoint: &SupervisedEndpoint,
        pass: &mut RecoveryPass,
        live: Option<Duration>,
    ) {
        let rows = match CommandJournal::pending_cleanups(&self.host.database).await {
            Ok(rows) => rows,
            Err(error) => return log("cleanups", error),
        };
        let now = chrono::Utc::now();
        for CleanupRow {
            agent_run_id: run,
            state: current,
            ..
        } in rows
            .into_iter()
            .filter(|row| live.is_none_or(|base| row.due_on_live_poll(now, base)))
        {
            if on_other_environment(&self.host.database, endpoint.environment_id(), &run).await {
                continue;
            }
            match launch_unsettled(&self.host.database, &run).await {
                Ok(false) => {}
                Ok(true) => continue,
                Err(error) => {
                    log("cleanup launch", error);
                    continue;
                }
            }
            let stopped = match run_and_child_threads(&self.host, endpoint, &run).await {
                Ok(mut threads) => match stop_threads(&self.host, endpoint, &run, &threads).await {
                    // Idle: confirmed only if a re-read finds nothing new or busy.
                    Some(true) => confirm_idle(&self.host, endpoint, &run, &mut threads)
                        .await
                        .ok(),
                    stopped => stopped,
                },
                Err(_) => None,
            };
            let state = match stopped {
                // Idle: the run's server off and removed, then confirmed.
                Some(true) => match finish_cleanup(&self.host, endpoint, &run).await {
                    Ok(CleanupConfirmation::Done) => {
                        pass.cleaned += 1;
                        continue;
                    }
                    Ok(CleanupConfirmation::Pending(_)) => "interrupted",
                    Err(error) => {
                        log("cleanup finish", error);
                        "interrupted"
                    }
                },
                Some(false) => "interrupted",
                None => current.as_str(),
            };
            let marked = CommandJournal::mark_cleanup(&self.host.database, &run, state, None).await;
            if let Err(error) = marked {
                log("cleanup mark", error);
            }
        }
    }
}
