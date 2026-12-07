//! When a chat view is shown and when it takes the keyboard. Pure: the guard
//! and the focus command carry the answer out with Tauri.
//!
//! The page draws nothing over a chat it was told is Live, so the host reports
//! Live only from the step that actually shows the view: a Live sample of a
//! view that cannot be shown yet (no frame, an overlay open) reports nothing,
//! and the page keeps its skeleton.

use crate::native_terminal::frames::NativeTerminalFrame;

use super::{ChatTabState, ChatViews};

/// A view the guard is to show now, for the current selection.
#[derive(Debug)]
pub(crate) struct Showing {
    pub(crate) run_id: String,
    pub(crate) frame: NativeTerminalFrame,
    /// Give it the keyboard: it held the keyboard when it was hidden, or the
    /// page asked for focus before it was shown.
    pub(crate) take_keyboard: bool,
}

impl ChatViews {
    /// Marks the view shown if it is still the selection `counter`, no overlay
    /// is open, its frame is known and it is not shown already. The caller
    /// shows it at `frame` and then reports Live.
    pub(crate) fn begin_show(&mut self, label: &str, counter: u64) -> Option<Showing> {
        if self.overlay_open || !self.is_current(label, counter) {
            return None;
        }
        let view = self.view_mut(label)?;
        let frame = view.frame?;
        if view.shown || view.state != ChatTabState::Live {
            return None;
        }
        view.shown = true;
        let run_id = view.run_id.clone();
        let take_keyboard = self.refocus_label.as_deref() == Some(label);
        if take_keyboard {
            self.refocus_label = None;
        }
        Some(Showing {
            run_id,
            frame,
            take_keyboard,
        })
    }

    /// The page asks for the keyboard in the run's chat. Returns the label to
    /// focus now when that chat is the selected, shown view. When it is
    /// selected but not shown yet (the guard has not sampled it, or an overlay
    /// is open), the request is remembered and [`Self::begin_show`] gives it
    /// the keyboard. A new selection or a deselect drops the request.
    pub(crate) fn request_focus(&mut self, run_id: &str) -> Option<String> {
        let view = self.selected_view().filter(|view| view.run_id == run_id)?;
        let label = view.label.clone();
        if view.shown {
            return Some(label);
        }
        self.refocus_label = Some(label);
        None
    }
}

#[cfg(test)]
#[path = "show_steps_tests.rs"]
mod tests;
