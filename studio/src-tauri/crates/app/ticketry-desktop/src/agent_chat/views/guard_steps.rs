//! The route guard's decision for one sample, and how a view settles from
//! its thread's standing on the host. Pure: the guard carries out the step.

use std::time::Instant;

use ticketry_chat_host::{RouteVerdict, ThreadStanding};

use super::{
    ChatTabState, ChatViews, LOADING_LIMIT, RETURN_WAIT, RETURN_WINDOW, SIGN_IN_ATTEMPTS,
    SIGN_IN_WAIT,
};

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

impl ChatViews {
    /// Decides one sample. Returns the step and, when it changed, the new
    /// state to report. Live is never reported here: it is reported by the
    /// show that follows a [`GuardStep::Show`] ([`ChatViews::begin_show`]).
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
        let changed =
            (view.state != before && view.state != ChatTabState::Live).then_some(view.state);
        Some((step, changed))
    }

    /// Settles the current check. A missing standing means its bound host could
    /// not be resolved. A later selection owns its own check.
    pub(crate) fn settle_from_standing(
        &mut self,
        label: &str,
        counter: u64,
        standing: Option<ThreadStanding>,
    ) -> Option<ChatTabState> {
        if !self.is_current(label, counter) {
            return None;
        }
        let view = self.view_mut(label).filter(|view| view.checking)?;
        view.checking = false;
        view.shown = false;
        let standing = standing.unwrap_or(ThreadStanding::Unreachable);
        view.state = match RouteVerdict::after_standing(standing) {
            RouteVerdict::ThreadArchived => ChatTabState::ThreadArchived,
            RouteVerdict::ThreadMissing => ChatTabState::ThreadMissing,
            RouteVerdict::HostUnreachable => ChatTabState::HostUnreachable,
            _ => ChatTabState::Wandered,
        };
        Some(view.state)
    }
}
