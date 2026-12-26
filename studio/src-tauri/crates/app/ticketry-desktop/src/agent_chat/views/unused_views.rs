//! Which chat views nobody has looked at for a while.
//!
//! A hidden view keeps a whole web page, and its connection keeps the chat
//! host up. Closing one is what the view cap already does: the chat reloads
//! when it is selected again, and T3 keeps its unsent draft. Pure: the sweep
//! in `agent_chat::unused_view_sweep` supplies the clock and closes the views.

use std::time::{Duration, Instant};

use super::ChatViews;

impl ChatViews {
    /// Removes the views that have stayed unselected for `limit` and returns
    /// their labels for closing. A view counts from the first sweep that finds
    /// it unselected; the selected one stays, shown or behind an overlay.
    pub(crate) fn take_unused(&mut self, now: Instant, limit: Duration) -> Vec<String> {
        let selected = self.selected.as_ref().map(|selection| &selection.run_id);
        let mut unused = Vec::new();
        self.views.retain_mut(|view| {
            if Some(&view.run_id) == selected {
                view.unused_since = None;
                return true;
            }
            let since = *view.unused_since.get_or_insert(now);
            let keep = now.saturating_duration_since(since) < limit;
            if !keep {
                unused.push(view.label.clone());
            }
            keep
        });
        unused
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: Duration = Duration::from_secs(600);

    fn select(views: &mut ChatViews, run: &str, counter: u64) -> Option<String> {
        views
            .select(run, &format!("thread-{run}"), counter)
            .expect("current selection")
            .create
    }

    #[test]
    fn a_view_left_for_the_whole_limit_is_closed_and_built_again_on_select() {
        let mut views = ChatViews::default();
        let start = Instant::now();
        let first = select(&mut views, "a", 1).unwrap();
        let second = select(&mut views, "b", 2).unwrap();

        assert!(views.take_unused(start, LIMIT).is_empty());
        assert!(views
            .take_unused(start + LIMIT - Duration::from_secs(1), LIMIT)
            .is_empty());
        assert_eq!(views.take_unused(start + LIMIT, LIMIT), vec![first.clone()]);
        assert!(views.view(&second).is_some(), "the selected chat stays");

        let rebuilt = select(&mut views, "a", 3).expect("a fresh view");
        assert_ne!(rebuilt, first);
    }

    #[test]
    fn the_selected_chat_stays_however_long_it_is_open() {
        let mut views = ChatViews::default();
        let start = Instant::now();
        select(&mut views, "a", 1).unwrap();
        views.overlay_open = true;
        assert!(views.take_unused(start, LIMIT).is_empty());
        assert!(views.take_unused(start + LIMIT * 10, LIMIT).is_empty());
    }

    #[test]
    fn a_visit_between_sweeps_starts_the_wait_over() {
        let mut views = ChatViews::default();
        let start = Instant::now();
        select(&mut views, "a", 1).unwrap();
        views.deselect("a", 1);
        views.take_unused(start, LIMIT);

        assert_eq!(select(&mut views, "a", 2), None, "the view is reused");
        views.deselect("a", 2);
        assert!(views.take_unused(start + LIMIT, LIMIT).is_empty());
        assert_eq!(views.take_unused(start + LIMIT * 2, LIMIT).len(), 1);
    }
}
