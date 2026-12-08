//! The last T3 Connect status, so a Phone read never waits on the CLI.
//!
//! `t3 connect status --json` can take 30 seconds on a linked home while it
//! checks relay reachability. A read answers the cached result at once with
//! `checking`; when the cache is empty or older than a minute it starts the
//! one background refresh, and none starts while one runs. The refresh ends
//! with `phone-connect-status`, emitted like `chat-host-status`.
//!
//! Restart chat host invalidates the cache: the next read starts a refresh
//! whatever the result's age. A refresh already running when the restart came
//! read the old sidecar, so its result is never stored or reported. It runs
//! again only when a read arrived after the restart: reads come only from a
//! Ready host, so the rerun reads the restarted one. With no such read it ends
//! silently, and the read on Ready starts the refresh. (A read in the moment
//! between the restart command and the host leaving Ready still counts as
//! after it; the supervisor restarts asynchronously.)

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use ticketry_chat_host::{PhoneAccess, T3ConnectStatus};

pub(crate) const PHONE_CONNECT_STATUS_EVENT: &str = "phone-connect-status";
/// How long a result is shown without starting a refresh.
const FRESH_FOR: Duration = Duration::from_secs(60);

/// The T3 Connect part of a Phone read, and the refresh event's payload.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConnectView {
    pub(crate) connect: Option<T3ConnectStatus>,
    pub(crate) connect_error: Option<String>,
    /// A refresh is running; the values above are the previous result.
    pub(crate) checking: bool,
}

#[derive(Default)]
struct CacheState {
    last: Option<(Result<T3ConnectStatus, String>, Instant)>,
    refreshing: bool,
    /// Bumped by each invalidation; a refresh started under an older one is
    /// never stored.
    generation: u64,
    /// The result predates a restart: the next read refreshes.
    invalidated: bool,
    /// A read arrived after the last invalidation while an older refresh ran:
    /// that refresh runs again when it ends, for this reader.
    read_since_invalidation: bool,
}

/// How a refresh ends.
#[derive(Debug, PartialEq, Eq)]
enum RefreshEnd {
    /// Stored; emit this view.
    Done(ConnectView),
    /// Its result predates a restart and a reader waits: run again under this
    /// generation.
    Rerun(u64),
    /// Its result predates a restart and nobody waits: drop it, emit nothing.
    Dropped,
}

impl CacheState {
    fn view(&self) -> ConnectView {
        let (connect, connect_error) = match &self.last {
            Some((Ok(status), _)) => (Some(status.clone()), None),
            Some((Err(code), _)) => (None, Some(code.clone())),
            None => (None, None),
        };
        ConnectView {
            connect,
            connect_error,
            checking: self.refreshing,
        }
    }
}

/// Managed state in the agent-chat build.
#[derive(Default)]
pub(crate) struct PhoneConnectCache(Mutex<CacheState>);

impl PhoneConnectCache {
    fn state(&self) -> std::sync::MutexGuard<'_, CacheState> {
        self.0.lock().expect("phone connect cache lock poisoned")
    }

    /// The cached view, and the generation of the refresh this caller starts.
    fn begin_read(&self, now: Instant) -> (ConnectView, Option<u64>) {
        let mut state = self.state();
        let stale = state.invalidated
            || state
                .last
                .as_ref()
                .is_none_or(|(_, at)| now.saturating_duration_since(*at) >= FRESH_FOR);
        let start = stale && !state.refreshing;
        if start {
            state.refreshing = true;
        } else if state.invalidated && state.refreshing {
            state.read_since_invalidation = true;
        }
        (state.view(), start.then_some(state.generation))
    }

    /// Ends a refresh. A result from before the last invalidation is never
    /// stored: the refresh runs again for a reader that came after it, or
    /// ends unreported.
    fn finish(
        &self,
        generation: u64,
        result: Result<T3ConnectStatus, String>,
        now: Instant,
    ) -> RefreshEnd {
        let mut state = self.state();
        if generation != state.generation {
            if std::mem::take(&mut state.read_since_invalidation) {
                return RefreshEnd::Rerun(state.generation);
            }
            state.refreshing = false;
            return RefreshEnd::Dropped;
        }
        state.last = Some((result, now));
        state.refreshing = false;
        state.invalidated = false;
        state.read_since_invalidation = false;
        RefreshEnd::Done(state.view())
    }

    /// Restart chat host: the cached status no longer says anything.
    pub(crate) fn invalidate(&self) {
        let mut state = self.state();
        state.generation += 1;
        state.invalidated = true;
        state.read_since_invalidation = false;
    }
}

/// The cached T3 Connect view for a read, starting the one refresh when the
/// cache is empty or stale. Never waits on the CLI.
pub(crate) fn connect_for_read<R: Runtime>(
    app: &AppHandle<R>,
    access: &PhoneAccess,
) -> ConnectView {
    let Some(cache) = app.try_state::<PhoneConnectCache>() else {
        return ConnectView::default();
    };
    let (view, start) = cache.begin_read(Instant::now());
    if let Some(mut generation) = start {
        let app = app.clone();
        let access = access.clone();
        tauri::async_runtime::spawn(async move {
            let view = loop {
                let result = access.connect_status().await.map_err(|error| error.code());
                match app
                    .state::<PhoneConnectCache>()
                    .finish(generation, result, Instant::now())
                {
                    RefreshEnd::Done(view) => break view,
                    RefreshEnd::Rerun(newer) => generation = newer,
                    RefreshEnd::Dropped => return,
                }
            };
            let _ = app.emit(PHONE_CONNECT_STATUS_EVENT, &view);
        });
    }
    view
}

#[cfg(test)]
#[path = "phone_connect_cache_tests.rs"]
mod tests;
