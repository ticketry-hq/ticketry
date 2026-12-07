//! End cleanup for [`ChatLaunchRecovery`]: interrupting the T3 work of
//! chat runs a person ended, as journaled by the end transaction, on recovery
//! passes and, backed off, on the watcher's live polls.

use std::time::Duration;

use super::{log, ChatLaunchRecovery, RecoveryPass};
use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::command_journal::{CleanupRow, CommandJournal};
use crate::rpc_connection::RpcConnection;
use crate::run_interrupt::{interrupt_active_runs, Interrupted};
use crate::run_threads::launch_unsettled;
use crate::thread_projection::{read_projection, ProjectionRead};

impl ChatLaunchRecovery {
    /// Only the End cleanups a live poll owes: untried ones, and tried ones
    /// whose backoff from `base` has passed (see [`CleanupRow`]).
    pub(crate) async fn drain_due_cleanups(&self, base: Duration) -> RecoveryPass {
        let mut pass = RecoveryPass::default();
        if let Ok(endpoint) = self.host.ready_endpoint() {
            self.drain_cleanups(&endpoint, &mut pass, Some(base)).await;
        }
        pass
    }

    /// Interrupts the run's active T3 runs. `Some(true)` when none is left,
    /// `Some(false)` when one may be, `None` when nothing could be read.
    pub(super) async fn stop_thread_work(
        &self,
        endpoint: &SupervisedEndpoint,
        agent_run_id: &str,
    ) -> Option<bool> {
        let thread_id = crate::run_threads::thread_for_run(
            &self.host.database,
            endpoint.environment_id(),
            agent_run_id,
        )
        .await;
        let Some(thread_id) = thread_id else {
            return Some(true);
        };
        let bearer = endpoint.bearer_token();
        let projection = match read_projection(endpoint.origin(), &bearer, &thread_id).await {
            ProjectionRead::Present(projection) => projection,
            ProjectionRead::Missing => return Some(true),
            ProjectionRead::Unreachable => return None,
        };
        if projection.active_runs().next().is_none() {
            return Some(true);
        }
        let connection = RpcConnection::open(endpoint.origin(), &bearer).await.ok()?;
        let interrupted = interrupt_active_runs(
            &self.host.database,
            &connection,
            agent_run_id,
            &thread_id,
            &projection,
            "ticketry_cleanup",
        )
        .await;
        match interrupted {
            Ok(Interrupted::Settled { .. }) => {
                match read_projection(endpoint.origin(), &bearer, &thread_id).await {
                    ProjectionRead::Present(after) => Some(after.active_runs().next().is_none()),
                    ProjectionRead::Missing => Some(true),
                    ProjectionRead::Unreachable => Some(false),
                }
            }
            Ok(Interrupted::Unconfirmed) => Some(false),
            Err(error) => {
                log("interrupt", error);
                Some(false)
            }
        }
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
            match launch_unsettled(&self.host.database, &run).await {
                Ok(false) => {}
                Ok(true) => continue,
                Err(error) => {
                    log("cleanup launch", error);
                    continue;
                }
            }
            let state = match self.stop_thread_work(endpoint, &run).await {
                Some(true) => "confirmed",
                Some(false) => "interrupted",
                None => current.as_str(),
            };
            let marked = if state == "confirmed" {
                pass.cleaned += 1;
                CommandJournal::mark_cleanup_done(&self.host.database, &run).await
            } else {
                CommandJournal::mark_cleanup(&self.host.database, &run, state, None).await
            };
            if let Err(error) = marked {
                log("cleanup mark", error);
            }
        }
    }
}
