//! The selection a remote version mismatch left open. Pure registry state: the
//! recovery task in `agent_chat::remote_version_recovery` re-checks the owning
//! Mac and mounts the view for this same selection once the versions match.
//!
//! The page keeps the tab selected and sends no new select, so the registry
//! remembers the refused selection and the frame the page placed for it. Any
//! newer selection, a deselect of this one, a close or a page load ends it.

use crate::native_terminal::frames::NativeTerminalFrame;

use super::{ChatTabState, ChatViews};

#[derive(Debug)]
pub(crate) struct PendingRecovery {
    run_id: String,
    counter: u64,
    generation: u64,
    state: ChatTabState,
    frame: Option<NativeTerminalFrame>,
}

impl ChatViews {
    /// Remembers a mismatched selection that is still the newest one.
    /// Returns the generation the recovery task carries, or `None` when the
    /// state is not a version mismatch or the selection is already stale.
    pub(crate) fn arm_recovery(
        &mut self,
        run_id: &str,
        counter: u64,
        state: ChatTabState,
    ) -> Option<u64> {
        let mismatch = matches!(
            state,
            ChatTabState::RemoteVersionMismatch | ChatTabState::RemoteVersionMismatchNoExternal
        );
        if !mismatch || counter != self.highest_counter || self.selected.is_some() {
            return None;
        }
        self.recovery_generation += 1;
        self.recovering = Some(PendingRecovery {
            run_id: run_id.to_owned(),
            counter,
            generation: self.recovery_generation,
            state,
            frame: None,
        });
        Some(self.recovery_generation)
    }

    /// Whether the recovery task `generation` still owns this selection.
    pub(crate) fn recovery_matches(&self, run_id: &str, counter: u64, generation: u64) -> bool {
        self.recovering.as_ref().is_some_and(|pending| {
            pending.run_id == run_id
                && pending.counter == counter
                && pending.generation == generation
                && counter == self.highest_counter
        })
    }

    /// Whether a recovery waits on this selection, whatever its generation.
    #[cfg(test)]
    pub(crate) fn is_recovering(&self, run_id: &str, counter: u64) -> bool {
        self.recovering
            .as_ref()
            .is_some_and(|pending| pending.run_id == run_id && pending.counter == counter)
    }

    /// Records a re-checked mismatch state. True when it changed, so the
    /// caller reports it (an external thread became available, or went away).
    pub(crate) fn recovery_report(
        &mut self,
        run_id: &str,
        counter: u64,
        generation: u64,
        state: ChatTabState,
    ) -> bool {
        if !self.recovery_matches(run_id, counter, generation) {
            return false;
        }
        let pending = self.recovering.as_mut().expect("matched above");
        let changed = pending.state != state;
        pending.state = state;
        changed
    }

    /// Keeps the frame the page placed for a waiting selection that has no view.
    pub(super) fn keep_recovery_frame(&mut self, run_id: &str, frame: NativeTerminalFrame) {
        if let Some(pending) = self
            .recovering
            .as_mut()
            .filter(|pending| pending.run_id == run_id)
        {
            pending.frame = Some(frame);
        }
    }

    /// Ends any waiting recovery. A select for the same run and counter (the
    /// recovery's own mount) receives the frame the page placed meanwhile.
    pub(super) fn end_recovery_for_select(
        &mut self,
        run_id: &str,
        counter: u64,
    ) -> Option<NativeTerminalFrame> {
        self.recovering
            .take()
            .filter(|pending| pending.run_id == run_id && pending.counter == counter)
            .and_then(|pending| pending.frame)
    }

    /// Ends the waiting recovery of `run_id`, for `counter` if one is given.
    pub(super) fn end_recovery(&mut self, run_id: &str, counter: Option<u64>) {
        if self.recovering.as_ref().is_some_and(|pending| {
            pending.run_id == run_id && counter.is_none_or(|counter| pending.counter == counter)
        }) {
            self.recovering = None;
        }
    }
}
