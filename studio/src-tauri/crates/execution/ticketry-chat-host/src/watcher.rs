//! [`ChatWatcherRuntime`]: keeps each chat run's lifecycle in step with T3.
//!
//! It holds the host's status. On every transition into Ready (the cold
//! start's first included) it runs [`ChatLaunchRecovery`], then one reconcile
//! poll of every live run, then the regular loop: live runs every
//! [`LIVE_POLL`], recovery and the ended chats every [`SLOW_TICK`]. A
//! transition is counted by the host's Ready epoch, so a flap the status
//! channel collapsed while a pass ran still triggers recovery. Each live poll
//! first tries the End cleanups it owes: a new one at once, an interrupted or
//! unreachable one again after [`LIVE_POLL`], twice that, four times that,
//! then only on the slow tick. A slow live poll delays the next live poll and
//! never the slow tick. While the host is not Ready nothing is polled and
//! nothing ends. While its unused sidecar rests nothing is polled either,
//! unless Ticketry owes a run work. Errors are logged per run and never propagate.

use std::sync::Arc;
use std::time::Duration;

use sea_orm::TransactionTrait;
use ticketry_runs::{LifecycleFact, RunsPersistenceError};
use tokio::sync::{Notify, watch};
use tokio::task::JoinHandle;
use tokio::time::{Instant, MissedTickBehavior};

use crate::chat_endpoint::ChatEndpoint;
use crate::command_journal::CommandJournal;
use crate::first_turn_check::check_first_turn;
use crate::host_status::ChatHostStatus;
use crate::launch_participant::TICKET_SCOPE;
use crate::launch_recovery::ChatLaunchRecovery;
use crate::launch_service::ChatRunHost;
use crate::lifecycle_mapping::stored_time;
use crate::lifecycle_mapping::{MappedFact, WatchCursor, map_snapshot, state_of};
use crate::outside_activity::{outside_turn, record};
use crate::owed_chat_work::owes_chat_work;
use crate::run_end::end_by_host;
use crate::t3_watch_store::{WatchedRun, ended_runs, live_runs, save_cursor};
use crate::snapshot_request::fetch_snapshot;
use crate::thread_snapshot::{SnapshotRead, ThreadClosure, ThreadStanding};

/// Proposed live poll interval, and the first End cleanup retry's wait.
const LIVE_POLL: Duration = Duration::from_secs(2);
/// Proposed interval for recovery and the ended chats.
const SLOW_TICK: Duration = Duration::from_secs(60);
/// Proposed bound on the ended chats polled for outside activity.
const ENDED_CHATS: u64 = 20;
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(3);

fn log(context: &str, error: impl std::fmt::Display) {
    eprintln!("[chat-host] watcher {context}: {error}");
}

/// What one poll did, for tests and logs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WatchPass {
    pub(crate) polled: usize,
    pub(crate) facts: usize,
    pub(crate) ended: usize,
    pub(crate) marked: usize,
}

/// The watcher for one chat host.
pub struct ChatWatcherRuntime {
    stop: Arc<Notify>,
    worker: JoinHandle<()>,
}

impl std::fmt::Debug for ChatWatcherRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChatWatcherRuntime").finish_non_exhaustive()
    }
}

impl ChatWatcherRuntime {
    /// Starts watching `host` while `status` says Ready; recovery runs here.
    pub fn start(host: Arc<ChatRunHost>, status: watch::Receiver<ChatHostStatus>) -> Self {
        Self::start_with(Watcher::new(host), status, LIVE_POLL, SLOW_TICK)
    }

    fn start_with(
        watcher: Watcher,
        mut status: watch::Receiver<ChatHostStatus>,
        live_every: Duration,
        slow_every: Duration,
    ) -> Self {
        let stop_handle = Arc::new(Notify::new());
        let stop = stop_handle.clone();
        let worker = tokio::spawn(async move {
            let mut live = tokio::time::interval_at(Instant::now() + live_every, live_every);
            live.set_missed_tick_behavior(MissedTickBehavior::Delay);
            let mut next_slow = Instant::now() + slow_every;
            let mut seen_epoch = None;
            loop {
                let ready = *status.borrow_and_update() == ChatHostStatus::Ready;
                if ready {
                    let epoch = watcher.host.ready_epoch();
                    if seen_epoch != Some(epoch) {
                        seen_epoch = Some(epoch);
                        watcher.on_ready().await;
                        next_slow = Instant::now() + slow_every;
                    }
                } else {
                    seen_epoch = None;
                }
                // Checked on every turn of the loop, so live polls that run
                // longer than their interval cannot starve the slow tick.
                if Instant::now() >= next_slow {
                    if ready && watcher.has_reason_to_poll().await {
                        watcher.slow_pass().await;
                    }
                    next_slow = Instant::now() + slow_every;
                }
                tokio::select! {
                    biased;
                    _ = stop.notified() => break,
                    changed = status.changed() => if changed.is_err() { break },
                    _ = tokio::time::sleep_until(next_slow) => {}
                    _ = live.tick() => if ready && !watcher.host.access.is_resting() {
                        watcher.live_pass().await;
                    },
                }
            }
        });
        Self {
            stop: stop_handle,
            worker,
        }
    }

    /// Stops the loop; an in-flight poll is dropped after a short wait.
    pub async fn shutdown(mut self) {
        self.stop.notify_one();
        if tokio::time::timeout(SHUTDOWN_TIMEOUT, &mut self.worker)
            .await
            .is_err()
        {
            self.worker.abort();
        }
    }
}

pub(crate) struct Watcher {
    host: Arc<ChatRunHost>,
    recovery: Arc<ChatLaunchRecovery>,
    cleanup_backoff: Duration,
}

impl Watcher {
    pub(crate) fn new(host: Arc<ChatRunHost>) -> Self {
        Self {
            recovery: ChatLaunchRecovery::new(host.clone()),
            host,
            cleanup_backoff: LIVE_POLL,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_cleanup_backoff(mut self, backoff: Duration) -> Self {
        self.cleanup_backoff = backoff;
        self
    }

    /// Always while the host's sidecar runs. While it rests no thread can
    /// change, so only work Ticketry owes is a reason to poll, and the poll
    /// wakes it.
    async fn has_reason_to_poll(&self) -> bool {
        if !self.host.access.is_resting() {
            return true;
        }
        let Some(endpoint) = self.host.access.endpoint() else {
            return false;
        };
        match owes_chat_work(&self.host.database, endpoint.environment_id()).await {
            Ok(owes) => owes,
            Err(error) => {
                log("owed work", error);
                false
            }
        }
    }

    /// Recovery, then a reconcile poll of every live run, then the ended chats.
    pub(crate) async fn on_ready(&self) -> WatchPass {
        let _in_use = self.host.access.use_sidecar();
        self.recovery.reconcile().await;
        let mut pass = self.reconcile_once().await;
        pass.marked += self.poll_ended().await.marked;
        pass
    }

    /// The End cleanups now due, then a reconcile poll.
    async fn live_pass(&self) {
        self.recovery.drain_due_cleanups(self.cleanup_backoff).await;
        self.reconcile_once().await;
    }

    async fn slow_pass(&self) {
        self.recovery.reconcile().await;
        self.poll_ended().await;
    }

    /// One poll of every live chat run whose launch has settled.
    pub(crate) async fn reconcile_once(&self) -> WatchPass {
        let mut pass = WatchPass::default();
        let Ok(endpoint) = self.host.checked_endpoint().await else {
            return pass;
        };
        let runs = match live_runs(&self.host.database, endpoint.environment_id()).await {
            Ok(runs) => runs,
            Err(error) => {
                log("scan", error);
                return pass;
            }
        };
        let bearer = endpoint.bearer_token();
        for run in runs {
            let from = run.cursor.ordinal;
            let read = fetch_snapshot(endpoint.origin(), &bearer, &run.thread_id, from).await;
            pass.polled += 1;
            if let Err(error) = self.follow(&run, read, &mut pass).await {
                log("run", error);
            }
        }
        pass
    }

    async fn follow(
        &self,
        run: &WatchedRun,
        read: SnapshotRead,
        pass: &mut WatchPass,
    ) -> Result<(), RunsPersistenceError> {
        let lifecycle = self.host.runs.lifecycle();
        let (standing, host_time) = match read {
            SnapshotRead::Unreachable => return Ok(()),
            SnapshotRead::Missing => (ThreadStanding::Missing, None),
            SnapshotRead::Present(snapshot) => {
                let (facts, cursor) = map_snapshot(&run.cursor, &snapshot);
                pass.facts += self.apply(run, facts, &cursor).await?;
                if first_turn_due(run, &snapshot, &cursor) {
                    self.check_first_turn(run).await;
                }
                match snapshot.projection.thread.closure() {
                    ThreadClosure::Open => return Ok(()),
                    ThreadClosure::Archived(at) => (ThreadStanding::Archived, at),
                    ThreadClosure::Deleted(at) => (ThreadStanding::Deleted, at),
                }
            }
        };
        if end_by_host(lifecycle, &run.id, standing, host_time).await? {
            pass.ended += 1;
        }
        Ok(())
    }

    /// The ticket chat's first T3 run has ended (or it ended before the
    /// agent reached Ticketry): did its agent reach Ticketry, from the
    /// worktree? Logged, never propagated.
    async fn check_first_turn(&self, run: &WatchedRun) {
        if let Err(error) = check_first_turn(&self.host.runs, &self.host.database, &run.id).await {
            log("first turn", error);
        }
    }

    /// Applies `facts` and stores `cursor` in one transaction. A fact that
    /// would not change the state is skipped, so no event repeats one. So is
    /// a fact before the batch's last one that is no later than the run's
    /// stored lifecycle time: a remap of the same turn (a waiting turn maps
    /// its start and its wait at one instant) would otherwise step the state
    /// back and forward again.
    async fn apply(
        &self,
        run: &WatchedRun,
        facts: Vec<MappedFact>,
        cursor: &WatchCursor,
    ) -> Result<usize, RunsPersistenceError> {
        if facts.is_empty() && *cursor == run.cursor {
            return Ok(0);
        }
        let lifecycle = self.host.runs.lifecycle();
        let transaction = self.host.database.begin().await?;
        let mut current = run.lifecycle_state.clone();
        let mut applied = 0;
        let settled = run.lifecycle_updated_at.as_deref().and_then(stored_time);
        let last = facts.len().saturating_sub(1);
        for (index, fact) in facts.into_iter().enumerate() {
            if current.as_deref() == Some(state_of(fact.kind)) {
                continue;
            }
            let replayed = settled
                .zip(stored_time(&fact.at))
                .is_some_and(|(settled, at)| at <= settled);
            if index < last && replayed {
                continue;
            }
            let acceptance = lifecycle
                .apply_lifecycle_fact_in(
                    &transaction,
                    LifecycleFact {
                        agent_run_id: run.id.clone(),
                        kind: fact.kind.to_owned(),
                        occurred_at: fact.at,
                        provider_session_id: None,
                    },
                )
                .await?;
            if acceptance.applied {
                applied += 1;
                current = acceptance.state;
            }
        }
        save_cursor(&transaction, &run.id, cursor).await?;
        transaction.commit().await?;
        if applied > 0 {
            lifecycle.events().wake_committed();
        }
        Ok(applied)
    }

    /// The most recent ended chats: a turn started after the end marks them.
    pub(crate) async fn poll_ended(&self) -> WatchPass {
        let mut pass = WatchPass::default();
        let Ok(endpoint) = self.host.checked_endpoint().await else {
            return pass;
        };
        let runs =
            match ended_runs(&self.host.database, endpoint.environment_id(), ENDED_CHATS).await {
                Ok(runs) => runs,
                Err(error) => {
                    log("ended scan", error);
                    return pass;
                }
            };
        let bearer = endpoint.bearer_token();
        for run in runs {
            // Only the runs are read here, and every snapshot has them all.
            let SnapshotRead::Present(snapshot) =
                fetch_snapshot(endpoint.origin(), &bearer, &run.thread_id, i64::MAX).await
            else {
                continue;
            };
            pass.polled += 1;
            let journaled =
                match CommandJournal::journaled_message_ids(&self.host.database, &run.id).await {
                    Ok(ids) => ids,
                    Err(error) => {
                        log("outside activity", error);
                        continue;
                    }
                };
            let (at, cursor) = outside_turn(&run, &snapshot, &journaled);
            if at.is_none() && cursor == run.cursor {
                continue;
            }
            match record(
                &self.host.runs,
                &self.host.database,
                &run,
                at.as_deref(),
                &cursor,
            )
            .await
            {
                Ok(true) => pass.marked += 1,
                Ok(false) => {}
                Err(error) => log("outside activity", error),
            }
        }
        pass
    }
}

/// A ticket chat's first-turn check is due on the poll whose cursor moves
/// past its first T3 run, and on every poll while that check is pending
/// (the agent had not reached Ticketry). The marker, not the attention
/// reason, keeps it due: the next lifecycle change clears the reason.
fn first_turn_due(
    run: &WatchedRun,
    snapshot: &crate::thread_snapshot::ThreadSnapshot,
    cursor: &WatchCursor,
) -> bool {
    run.scope == TICKET_SCOPE && (run.first_turn_pending || passed_first_run(run, snapshot, cursor))
}

/// True once, on the poll whose cursor moves past a ticket chat's first T3
/// run (it reached a final status).
fn passed_first_run(
    run: &WatchedRun,
    snapshot: &crate::thread_snapshot::ThreadSnapshot,
    cursor: &WatchCursor,
) -> bool {
    let Some(first) = snapshot
        .projection
        .runs
        .iter()
        .map(|turn| turn.ordinal)
        .min()
    else {
        return false;
    };
    run.scope == TICKET_SCOPE && run.cursor.ordinal <= first && cursor.ordinal > first
}

#[cfg(test)]
#[path = "watcher_tests.rs"]
mod tests;
