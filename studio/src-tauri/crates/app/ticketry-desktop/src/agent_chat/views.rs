//! Registry of chat web views and the route guard's decisions, free of Tauri.
//!
//! One view per open chat tab, keyed by agent run and labelled
//! `agent-chat-<seq>`. At most [`LIVE_VIEW_CAP`] views exist: creating one more
//! closes the least recently selected view that is not selected, and that chat
//! reloads when it is selected again. A view left unselected for long is closed
//! the same way ([`ChatViews::take_unused`]). Nothing here shows a view. The guard
//! asks [`ChatViews::decide`] what a sample means and shows a view only when
//! the answer is [`GuardStep::Show`] for the current selection with no overlay
//! open, and reports Live only once it has shown it ([`ChatViews::begin_show`]).

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use ticketry_chat_host::ChatEndpoint;

use crate::native_terminal::frames::NativeTerminalFrame;

mod guard_steps;
mod remote_recovery;
mod select_steps;
mod show_steps;
mod unused_views;
pub(crate) use guard_steps::GuardStep;

/// Chat web views alive at once.
pub(crate) const LIVE_VIEW_CAP: usize = 3;
/// Label prefix of every chat web view; the chord bridge routes on it.
pub(crate) const CHAT_VIEW_LABEL_PREFIX: &str = "agent-chat-";
/// Sign-in navigations per view before the tab reports Sign-in failed.
const SIGN_IN_ATTEMPTS: u8 = 2;
/// How long one sign-in may take before another is tried.
const SIGN_IN_WAIT: Duration = Duration::from_secs(10);
/// How long a navigation back to the thread may take before the next sample acts again.
const RETURN_WAIT: Duration = Duration::from_secs(4);
/// Two navigations back inside this window mean the page keeps leaving.
const RETURN_WINDOW: Duration = Duration::from_secs(10);
/// A page that has not run the route lock for this long is checked against the host.
const LOADING_LIMIT: Duration = Duration::from_secs(8);

/// What the chat tab shows; the frontend draws each state from its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChatTabState {
    Loading,
    Live,
    Returning,
    SigningIn,
    SignInFailed,
    Wandered,
    HostUnreachable,
    RemoteVersionMismatch,
    RemoteVersionMismatchNoExternal,
    ThreadArchived,
    ThreadMissing,
}

impl ChatTabState {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Loading => "loading",
            Self::Live => "live",
            Self::Returning => "returning",
            Self::SigningIn => "signing-in",
            Self::SignInFailed => "sign-in-failed",
            Self::Wandered => "wandered",
            Self::HostUnreachable => "host-unreachable",
            Self::RemoteVersionMismatch => "remote-version-mismatch",
            Self::RemoteVersionMismatchNoExternal => "remote-version-mismatch-no-external",
            Self::ThreadArchived => "thread-archived",
            Self::ThreadMissing => "thread-missing",
        }
    }

    /// States the guard stops sampling in; the tab offers a way back instead.
    fn is_settled(self) -> bool {
        matches!(
            self,
            Self::SignInFailed
                | Self::Wandered
                | Self::HostUnreachable
                | Self::RemoteVersionMismatch
                | Self::RemoteVersionMismatchNoExternal
                | Self::ThreadArchived
                | Self::ThreadMissing
        )
    }
}

#[derive(Clone, Debug)]
pub(crate) struct BoundRoute {
    pub(crate) environment_id: String,
    pub(crate) origin: String,
    pub(crate) thread_path: String,
    pub(crate) remote: Option<RemoteRoute>,
}

#[derive(Clone, Debug)]
pub(crate) struct RemoteRoute {
    pub(crate) authority: crate::desktop::board_chat::BoardChatAuthority,
    pub(crate) endpoint: Arc<dyn ChatEndpoint>,
}

impl BoundRoute {
    pub(crate) fn depends_on_environment(&self, environment: &str) -> bool {
        self.environment_id == environment || self.source_environment() == Some(environment)
    }

    pub(crate) fn source_environment(&self) -> Option<&str> {
        self.remote
            .as_ref()
            .map(|remote| remote.authority.source_environment_id.as_str())
    }

    fn same_view_as(&self, other: &Self) -> bool {
        self.environment_id == other.environment_id
            && self.origin == other.origin
            && self.thread_path == other.thread_path
            && match (&self.remote, &other.remote) {
                (None, None) => true,
                (Some(first), Some(second)) => first.authority.same_session(&second.authority),
                _ => false,
            }
    }
}

#[derive(Debug)]
pub(crate) struct ChatView {
    pub(crate) label: String,
    pub(crate) run_id: String,
    pub(crate) thread_id: String,
    pub(crate) route: Option<BoundRoute>,
    pub(crate) frame: Option<NativeTerminalFrame>,
    pub(crate) state: ChatTabState,
    pub(crate) shown: bool,
    last_selected: u64,
    /// When a sweep first found the view unselected since it was last selected.
    unused_since: Option<Instant>,
    loading_since: Option<Instant>,
    sign_in_attempts: u8,
    sign_in_until: Option<Instant>,
    returning_until: Option<Instant>,
    returns: Vec<Instant>,
    checking: bool,
    remote_checked_at: Option<Instant>,
}

/// The selected chat: its run and the frontend's selection counter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Selection {
    pub(crate) run_id: String,
    pub(crate) counter: u64,
}

/// What `select` did, for the caller to carry out with Tauri.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct SelectOutcome {
    /// The view to create, if the run has none.
    pub(crate) create: Option<String>,
    /// Views to close to stay within the cap.
    pub(crate) evict: Vec<String>,
    /// Views to hide at once: every other chat view.
    pub(crate) hide: Vec<String>,
}

#[derive(Debug, Default)]
pub(crate) struct ChatViews {
    views: Vec<ChatView>,
    selected: Option<Selection>,
    highest_counter: u64,
    next_label: u64,
    uses: u64,
    pub(crate) overlay_open: bool,
    /// The view that takes the keyboard when it is next shown for this
    /// selection: it held the keyboard when it was hidden for an overlay or a
    /// drift, or the page asked for focus before it was shown.
    pub(crate) refocus_label: Option<String>,
    /// A selection refused for a remote version mismatch, awaiting recovery.
    recovering: Option<remote_recovery::PendingRecovery>,
    recovery_generation: u64,
}

impl ChatViews {
    pub(crate) fn accepts_selection(&self, counter: u64) -> bool {
        counter >= self.highest_counter
    }
    pub(crate) fn view(&self, label: &str) -> Option<&ChatView> {
        self.views.iter().find(|view| view.label == label)
    }

    pub(crate) fn view_for_run(&self, run_id: &str) -> Option<&ChatView> {
        self.views.iter().find(|view| view.run_id == run_id)
    }

    fn view_mut(&mut self, label: &str) -> Option<&mut ChatView> {
        self.views.iter_mut().find(|view| view.label == label)
    }

    pub(crate) fn selected(&self) -> Option<&Selection> {
        self.selected.as_ref()
    }

    /// The selected run's view, when the selection is still `counter`.
    pub(crate) fn selected_view(&self) -> Option<&ChatView> {
        let selection = self.selected.as_ref()?;
        self.view_for_run(&selection.run_id)
    }

    pub(crate) fn is_current(&self, label: &str, counter: u64) -> bool {
        self.selected.as_ref().is_some_and(|selection| {
            selection.counter == counter
                && self
                    .view(label)
                    .is_some_and(|view| view.run_id == selection.run_id)
        })
    }

    /// Clears the selection if it is still `counter` for `run_id`; returns the view to hide.
    pub(crate) fn deselect(&mut self, run_id: &str, counter: u64) -> Option<String> {
        self.end_recovery(run_id, Some(counter));
        let current = self.selected.as_ref()?;
        if current.run_id != run_id || current.counter != counter {
            return None;
        }
        self.selected = None;
        self.refocus_label = None;
        let view = self.views.iter_mut().find(|view| view.run_id == run_id)?;
        view.shown = false;
        Some(view.label.clone())
    }

    /// Stores the frame for the run's view; returns its label when it is shown now.
    pub(crate) fn place(&mut self, run_id: &str, frame: NativeTerminalFrame) -> Option<String> {
        let Some(view) = self.views.iter_mut().find(|view| view.run_id == run_id) else {
            self.keep_recovery_frame(run_id, frame);
            return None;
        };
        view.frame = Some(frame);
        view.shown.then(|| view.label.clone())
    }

    pub(crate) fn remove_routes(&mut self, matches: impl Fn(&BoundRoute) -> bool) -> Vec<String> {
        let labels: Vec<_> = self
            .views
            .iter()
            .filter(|view| view.route.as_ref().is_some_and(&matches))
            .map(|view| view.label.clone())
            .collect();
        for label in &labels {
            self.remove_label(label);
        }
        labels
    }

    /// Removes the run's view; returns its label for closing.
    pub(crate) fn remove(&mut self, run_id: &str) -> Option<String> {
        self.end_recovery(run_id, None);
        let index = self.views.iter().position(|view| view.run_id == run_id)?;
        if self
            .selected
            .as_ref()
            .is_some_and(|selection| selection.run_id == run_id)
        {
            self.selected = None;
        }
        Some(self.views.remove(index).label)
    }

    /// Removes the view with `label`, if the registry still has it. The
    /// selection is cleared only when it points at that view.
    pub(crate) fn remove_label(&mut self, label: &str) -> bool {
        let Some(index) = self.views.iter().position(|view| view.label == label) else {
            return false;
        };
        let run_id = self.views.remove(index).run_id;
        if self
            .selected
            .as_ref()
            .is_some_and(|selection| selection.run_id == run_id)
        {
            self.selected = None;
        }
        true
    }

    /// Forgets every view, the selection, the counter and the overlay, as a
    /// main-page reload requires; returns the labels to close. Labels are
    /// never reused, so a view still closing cannot collide with a new one.
    pub(crate) fn reset(&mut self) -> Vec<String> {
        let next_label = self.next_label;
        let recovery_generation = self.recovery_generation;
        let labels = self.views.drain(..).map(|view| view.label).collect();
        *self = Self {
            next_label,
            recovery_generation,
            ..Self::default()
        };
        labels
    }

    pub(crate) fn mark_shown(&mut self, label: &str, shown: bool) {
        if let Some(view) = self.view_mut(label) {
            view.shown = shown;
        }
    }

    /// Whether a sample for `label` should be taken at all.
    pub(crate) fn wants_sample(&self, label: &str) -> bool {
        self.view(label)
            .is_some_and(|view| !view.state.is_settled() && !view.checking)
    }

    pub(crate) fn claim_remote_check(&mut self, label: &str, counter: u64, now: Instant) -> bool {
        const INTERVAL: Duration = Duration::from_secs(2);
        if !self.is_current(label, counter) {
            return false;
        }
        let Some(view) = self.view_mut(label) else {
            return false;
        };
        if view
            .route
            .as_ref()
            .and_then(BoundRoute::source_environment)
            .is_none()
            || view
                .remote_checked_at
                .is_some_and(|last| now.saturating_duration_since(last) < INTERVAL)
        {
            return false;
        }
        view.remote_checked_at = Some(now);
        true
    }
}

#[cfg(test)]
#[path = "views_tests.rs"]
mod tests;
