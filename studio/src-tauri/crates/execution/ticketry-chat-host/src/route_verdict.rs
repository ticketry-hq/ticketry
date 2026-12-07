//! What a chat tab shows, decided from one route-guard sample.
//!
//! The chat page runs a document-start route lock
//! (`studio/src-tauri/native/agent-chat/t3-chat-route-lock.js`). It publishes
//! `window.__ticketryRoute`; Ticketry polls that object and `location.pathname`
//! and passes the sample here. The page cannot report on its own: its IPC is
//! refused. A page that gave up is checked against the thread's standing before
//! it is called Wandered, because an archive sends T3's page to `/`.

use serde::Deserialize;

use crate::ThreadStanding;

/// One sample of the chat page. `None` fields mean the lock has not run yet.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RouteReport {
    /// `location.pathname` at the time of the sample.
    pub path: String,
    /// The thread path the lock recorded at document start; `None` when the
    /// page did not start on a thread path (a reload after drift, `/pair`).
    #[serde(default)]
    pub locked: Option<String>,
    /// Whether the lock has hidden the document.
    #[serde(default)]
    pub hidden: bool,
    /// `"pair"`, `"bounced"` or `"wandered"` once the lock stops snapping back.
    #[serde(default)]
    pub gave_up: Option<String>,
    /// False while the page has not run the lock (no `__ticketryRoute`).
    #[serde(default)]
    pub lock_running: bool,
}

/// What the tab does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteVerdict {
    /// The page has not reported yet: keep the view hidden, show the skeleton.
    Loading,
    /// The page is on this tab's thread and visible: the view may be shown.
    Live,
    /// The lock is snapping back: keep the view hidden.
    Returning,
    /// The page is on `/pair`: sign in with a fresh token.
    SignIn,
    /// The page is off the thread and its lock is not holding it: navigate
    /// back to the thread.
    Return,
    /// The lock gave up: read the thread's standing, then call
    /// [`RouteVerdict::after_standing`].
    CheckThread,
    ThreadArchived,
    ThreadMissing,
    /// The page keeps leaving a thread that still exists.
    Wandered,
    HostUnreachable,
}

/// Decides from one sample. `thread_path` is `/<environment>/<thread>`.
pub fn route_verdict(report: Option<&RouteReport>, thread_path: &str) -> RouteVerdict {
    let Some(report) = report else {
        return RouteVerdict::Loading;
    };
    if report.path == "/pair" || report.gave_up.as_deref() == Some("pair") {
        return RouteVerdict::SignIn;
    }
    if !report.lock_running {
        return if report.path == thread_path {
            RouteVerdict::Loading
        } else {
            RouteVerdict::Return
        };
    }
    if report.gave_up.is_some() {
        return RouteVerdict::CheckThread;
    }
    if report.locked.as_deref() != Some(thread_path) {
        // Started off the thread (a reload after drift) or on another thread.
        return RouteVerdict::Return;
    }
    if report.path == thread_path && !report.hidden {
        RouteVerdict::Live
    } else {
        RouteVerdict::Returning
    }
}

impl RouteVerdict {
    /// The verdict for a page whose lock gave up, once the thread's standing is known.
    pub fn after_standing(standing: ThreadStanding) -> Self {
        match standing {
            ThreadStanding::Present => Self::Wandered,
            ThreadStanding::Archived => Self::ThreadArchived,
            ThreadStanding::Deleted | ThreadStanding::Missing => Self::ThreadMissing,
            ThreadStanding::Unreachable => Self::HostUnreachable,
        }
    }

    /// Stable name used in the state event and the frontend.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Loading => "loading",
            Self::Live => "live",
            Self::Returning => "returning",
            Self::SignIn => "signing-in",
            Self::Return => "returning",
            Self::CheckThread => "returning",
            Self::ThreadArchived => "thread-archived",
            Self::ThreadMissing => "thread-missing",
            Self::Wandered => "wandered",
            Self::HostUnreachable => "host-unreachable",
        }
    }
}

#[cfg(test)]
#[path = "route_verdict_tests.rs"]
mod tests;
