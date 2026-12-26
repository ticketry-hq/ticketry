//! Selecting a run's view in the registry: a stale counter is ignored, the
//! selected run's view is reused or created (evicting the least recently
//! selected beyond [`LIVE_VIEW_CAP`]), and every other view is hidden. Pure:
//! `agent_chat::select_view` carries the outcome out with Tauri.

use super::{
    BoundRoute, ChatTabState, ChatView, ChatViews, SelectOutcome, Selection,
    CHAT_VIEW_LABEL_PREFIX, LIVE_VIEW_CAP,
};

impl ChatViews {
    /// Selects a run. A counter older than one already seen is stale and ignored.
    #[cfg(test)]
    pub(crate) fn select(
        &mut self,
        run_id: &str,
        thread_id: &str,
        counter: u64,
    ) -> Option<SelectOutcome> {
        self.select_view(run_id, thread_id, counter, None)
    }

    pub(crate) fn select_bound(
        &mut self,
        run_id: &str,
        thread_id: &str,
        counter: u64,
        route: BoundRoute,
    ) -> Option<SelectOutcome> {
        self.select_view(run_id, thread_id, counter, Some(route))
    }

    fn select_view(
        &mut self,
        run_id: &str,
        thread_id: &str,
        counter: u64,
        route: Option<BoundRoute>,
    ) -> Option<SelectOutcome> {
        if !self.accepts_selection(counter) {
            return None;
        }
        self.highest_counter = counter;
        self.refocus_label = None;
        let recovered_frame = self.end_recovery_for_select(run_id, counter);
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
                view.unused_since = None;
                view.checking = false;
                if !view.shown {
                    // The last selection's rectangle may be stale: the view
                    // waits for this selection's place before it is shown.
                    view.frame = None;
                    // Live means shown; until the guard shows it again the
                    // page keeps its skeleton.
                    if view.state == ChatTabState::Live {
                        view.state = ChatTabState::Loading;
                    }
                }
                let route_changed = view
                    .route
                    .as_ref()
                    .zip(route.as_ref())
                    .is_some_and(|(old, new)| !old.same_view_as(new));
                if view.thread_id != thread_id || route_changed {
                    // A changed origin needs a new navigation guard and child view.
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
            if view.run_id == run_id {
                view.route = route.clone();
                if view.frame.is_none() {
                    view.frame = recovered_frame;
                }
            } else {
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
            route: None,
            frame: None,
            state: ChatTabState::Loading,
            shown: false,
            last_selected: self.uses,
            unused_since: None,
            loading_since: None,
            sign_in_attempts: 0,
            sign_in_until: None,
            returning_until: None,
            returns: Vec::new(),
            checking: false,
            remote_checked_at: None,
        });
        label
    }

    /// A newer selection could not open. Hide whatever selection it replaced.
    pub(crate) fn select_unavailable(&mut self, counter: u64) -> Option<String> {
        if counter < self.highest_counter {
            return None;
        }
        self.highest_counter = counter;
        self.recovering = None;
        let selected = self.selected.as_ref()?.clone();
        self.deselect(&selected.run_id, selected.counter)
    }
}
