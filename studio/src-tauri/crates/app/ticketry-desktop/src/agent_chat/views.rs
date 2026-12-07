//! Registry of chat web views and the route guard's decisions, free of Tauri.
//!
//! One view per open chat tab, keyed by agent run and labelled
//! `agent-chat-<seq>`. At most [`LIVE_VIEW_CAP`] views exist: creating one more
//! closes the least recently selected view that is not selected, and that chat
//! reloads when it is selected again. Nothing here shows a view. The guard
//! asks [`ChatViews::decide`] what a sample means and shows a view only when
//! the answer is [`GuardStep::Show`] for the current selection with no overlay
//! open.

use std::time::{Duration, Instant};

use ticketry_chat_host::{RouteVerdict, ThreadStanding};

use crate::native_terminal::frames::NativeTerminalFrame;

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
                | Self::ThreadArchived
                | Self::ThreadMissing
        )
    }
}

/// What the guard does after one sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GuardStep {
    /// Show the view if it is still selected and no overlay is open.
    Show,
    /// Keep the view hidden and wait for the next sample.
    Hide,
    /// Mint a pairing token and navigate to the thread with it.
    SignIn,
    /// Navigate the view back to its thread.
    Return,
    /// Read the thread's standing, then call [`ChatViews::settle_from_standing`].
    CheckStanding,
}

#[derive(Debug)]
pub(crate) struct ChatView {
    pub(crate) label: String,
    pub(crate) run_id: String,
    pub(crate) thread_id: String,
    pub(crate) frame: Option<NativeTerminalFrame>,
    pub(crate) state: ChatTabState,
    pub(crate) shown: bool,
    last_selected: u64,
    loading_since: Option<Instant>,
    sign_in_attempts: u8,
    sign_in_until: Option<Instant>,
    returning_until: Option<Instant>,
    returns: Vec<Instant>,
    checking: bool,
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
    pub(crate) refocus_after_overlay: bool,
}

impl ChatViews {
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

    /// Selects a run. A counter older than one already seen is stale and ignored.
    pub(crate) fn select(
        &mut self,
        run_id: &str,
        thread_id: &str,
        counter: u64,
    ) -> Option<SelectOutcome> {
        if counter < self.highest_counter {
            return None;
        }
        self.highest_counter = counter;
        self.selected = Some(Selection {
            run_id: run_id.to_owned(),
            counter,
        });
        self.uses += 1;
        let mut outcome = SelectOutcome::default();
        let existing = self.views.iter().position(|view| view.run_id == run_id);
        match existing {
            Some(index) => {
                let view = &mut self.views[index];
                view.last_selected = self.uses;
                if view.thread_id != thread_id {
                    // The run's thread changed: the old view is closed and rebuilt.
                    outcome.evict.push(view.label.clone());
                    self.views.remove(index);
                    outcome.create = Some(self.push_view(run_id, thread_id));
                }
            }
            None => {
                while self.views.len() >= LIVE_VIEW_CAP {
                    let oldest = self
                        .views
                        .iter()
                        .enumerate()
                        .min_by_key(|(_, view)| view.last_selected)
                        .map(|(index, _)| index)
                        .expect("a full registry has a view");
                    outcome.evict.push(self.views.remove(oldest).label);
                }
                outcome.create = Some(self.push_view(run_id, thread_id));
            }
        }
        for view in &mut self.views {
            if view.run_id != run_id {
                view.shown = false;
                outcome.hide.push(view.label.clone());
            }
        }
        Some(outcome)
    }

    fn push_view(&mut self, run_id: &str, thread_id: &str) -> String {
        self.next_label += 1;
        let label = format!("{CHAT_VIEW_LABEL_PREFIX}{}", self.next_label);
        self.views.push(ChatView {
            label: label.clone(),
            run_id: run_id.to_owned(),
            thread_id: thread_id.to_owned(),
            frame: None,
            state: ChatTabState::Loading,
            shown: false,
            last_selected: self.uses,
            loading_since: None,
            sign_in_attempts: 0,
            sign_in_until: None,
            returning_until: None,
            returns: Vec::new(),
            checking: false,
        });
        label
    }

    /// Clears the selection if it is still `counter` for `run_id`; returns the view to hide.
    pub(crate) fn deselect(&mut self, run_id: &str, counter: u64) -> Option<String> {
        let current = self.selected.as_ref()?;
        if current.run_id != run_id || current.counter != counter {
            return None;
        }
        self.selected = None;
        let view = self.views.iter_mut().find(|view| view.run_id == run_id)?;
        view.shown = false;
        Some(view.label.clone())
    }

    /// Stores the frame for the run's view; returns its label when it is shown now.
    pub(crate) fn place(&mut self, run_id: &str, frame: NativeTerminalFrame) -> Option<String> {
        let view = self.views.iter_mut().find(|view| view.run_id == run_id)?;
        view.frame = Some(frame);
        view.shown.then(|| view.label.clone())
    }

    /// Removes the run's view; returns its label for closing.
    pub(crate) fn remove(&mut self, run_id: &str) -> Option<String> {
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

    /// Decides one sample. Returns the step and, when it changed, the new state.
    pub(crate) fn decide(
        &mut self,
        label: &str,
        verdict: RouteVerdict,
        now: Instant,
    ) -> Option<(GuardStep, Option<ChatTabState>)> {
        let view = self.view_mut(label)?;
        if view.state.is_settled() || view.checking {
            return Some((GuardStep::Hide, None));
        }
        let before = view.state;
        let step = match verdict {
            RouteVerdict::Live => {
                view.loading_since = None;
                view.sign_in_attempts = 0;
                view.sign_in_until = None;
                view.returning_until = None;
                view.state = ChatTabState::Live;
                GuardStep::Show
            }
            RouteVerdict::Loading => {
                let since = *view.loading_since.get_or_insert(now);
                if now.duration_since(since) >= LOADING_LIMIT {
                    view.loading_since = None;
                    view.checking = true;
                    GuardStep::CheckStanding
                } else {
                    if view.state != ChatTabState::SigningIn {
                        view.state = ChatTabState::Loading;
                    }
                    GuardStep::Hide
                }
            }
            RouteVerdict::Returning => {
                view.loading_since = None;
                view.state = ChatTabState::Returning;
                GuardStep::Hide
            }
            RouteVerdict::SignIn => {
                view.loading_since = None;
                if view.sign_in_until.is_some_and(|until| until > now) {
                    view.state = ChatTabState::SigningIn;
                    GuardStep::Hide
                } else if view.sign_in_attempts >= SIGN_IN_ATTEMPTS {
                    view.state = ChatTabState::SignInFailed;
                    GuardStep::Hide
                } else {
                    view.sign_in_attempts += 1;
                    view.sign_in_until = Some(now + SIGN_IN_WAIT);
                    view.state = ChatTabState::SigningIn;
                    GuardStep::SignIn
                }
            }
            RouteVerdict::Return => {
                view.loading_since = None;
                if view.state != ChatTabState::SigningIn {
                    view.state = ChatTabState::Returning;
                }
                if view.returning_until.is_some_and(|until| until > now)
                    || view.sign_in_until.is_some_and(|until| until > now)
                {
                    GuardStep::Hide
                } else {
                    view.returns
                        .retain(|at| now.duration_since(*at) < RETURN_WINDOW);
                    view.returns.push(now);
                    if view.returns.len() >= 2 {
                        view.returns.clear();
                        view.checking = true;
                        GuardStep::CheckStanding
                    } else {
                        view.returning_until = Some(now + RETURN_WAIT);
                        GuardStep::Return
                    }
                }
            }
            RouteVerdict::CheckThread => {
                view.state = ChatTabState::Returning;
                view.checking = true;
                GuardStep::CheckStanding
            }
            RouteVerdict::ThreadArchived
            | RouteVerdict::ThreadMissing
            | RouteVerdict::Wandered
            | RouteVerdict::HostUnreachable => {
                unreachable!("only after_standing yields {verdict:?}")
            }
        };
        let changed = (view.state != before).then_some(view.state);
        Some((step, changed))
    }

    /// Settles a view whose page gave up or kept leaving, from the thread's standing.
    pub(crate) fn settle_from_standing(
        &mut self,
        label: &str,
        standing: ThreadStanding,
    ) -> Option<ChatTabState> {
        let view = self.view_mut(label)?;
        view.checking = false;
        view.shown = false;
        view.state = match RouteVerdict::after_standing(standing) {
            RouteVerdict::ThreadArchived => ChatTabState::ThreadArchived,
            RouteVerdict::ThreadMissing => ChatTabState::ThreadMissing,
            RouteVerdict::HostUnreachable => ChatTabState::HostUnreachable,
            _ => ChatTabState::Wandered,
        };
        Some(view.state)
    }
}

#[cfg(test)]
#[path = "views_tests.rs"]
mod tests;
