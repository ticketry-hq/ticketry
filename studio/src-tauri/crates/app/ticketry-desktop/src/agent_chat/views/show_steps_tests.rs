use std::time::Instant;

use ticketry_chat_host::RouteVerdict;

use super::super::{ChatTabState, ChatViews};
use crate::native_terminal::frames::NativeTerminalFrame;

fn frame() -> NativeTerminalFrame {
    NativeTerminalFrame {
        x: 0.0,
        y: 40.0,
        width: 800.0,
        height: 600.0,
        viewport_width: 800.0,
        viewport_height: 640.0,
    }
}

/// Selects `run` as `counter`, places it and takes a Live sample: ready to show.
fn live(views: &mut ChatViews, run: &str, counter: u64) -> String {
    views
        .select(run, &format!("thread-{run}"), counter)
        .unwrap();
    let label = views.view_for_run(run).unwrap().label.clone();
    views.place(run, frame());
    views.decide(&label, RouteVerdict::Live, Instant::now());
    label
}

#[test]
fn the_show_marks_the_view_shown_once() {
    let mut views = ChatViews::default();
    let a = live(&mut views, "a", 1);
    let showing = views.begin_show(&a, 1).expect("shown");
    assert_eq!(showing.run_id, "a");
    assert!(!showing.take_keyboard);
    assert!(views.view(&a).unwrap().shown);
    assert!(
        views.begin_show(&a, 1).is_none(),
        "already shown: Live is not reported twice"
    );
}

#[test]
fn nothing_is_shown_under_an_overlay_for_an_older_selection_or_before_live() {
    let mut views = ChatViews::default();
    let a = live(&mut views, "a", 1);
    views.overlay_open = true;
    assert!(views.begin_show(&a, 1).is_none());
    views.overlay_open = false;
    assert!(views.begin_show(&a, 0).is_none(), "older selection");
    let mut fresh = ChatViews::default();
    let b = fresh.select("b", "thread-b", 1).unwrap().create.unwrap();
    fresh.place("b", frame());
    assert!(fresh.begin_show(&b, 1).is_none(), "still loading");
    assert_eq!(fresh.view(&b).unwrap().state, ChatTabState::Loading);
}

#[test]
fn a_focus_request_before_the_show_gives_the_keyboard_at_the_show() {
    let mut views = ChatViews::default();
    let a = live(&mut views, "a", 1);
    assert_eq!(
        views.request_focus("a"),
        None,
        "hidden: nothing to focus yet"
    );
    assert_eq!(views.refocus_label.as_deref(), Some(a.as_str()));
    let showing = views.begin_show(&a, 1).unwrap();
    assert!(showing.take_keyboard);
    assert_eq!(views.refocus_label, None);
}

#[test]
fn a_focus_request_under_an_overlay_waits_for_the_overlay_to_close() {
    let mut views = ChatViews::default();
    let a = live(&mut views, "a", 1);
    views.overlay_open = true;
    assert_eq!(views.request_focus("a"), None);
    assert!(views.begin_show(&a, 1).is_none());
    views.overlay_open = false;
    assert!(views.begin_show(&a, 1).unwrap().take_keyboard);
}

#[test]
fn a_shown_chat_is_focused_at_once_and_another_run_is_ignored() {
    let mut views = ChatViews::default();
    let a = live(&mut views, "a", 1);
    views.begin_show(&a, 1).unwrap();
    assert_eq!(views.request_focus("a"), Some(a));
    assert_eq!(views.request_focus("b"), None);
    assert_eq!(views.refocus_label, None);
}

#[test]
fn a_new_selection_drops_a_pending_focus_request() {
    let mut views = ChatViews::default();
    let a = live(&mut views, "a", 1);
    views.request_focus("a");
    views.select("a", "thread-a", 2).unwrap();
    views.place("a", frame());
    views.decide(&a, RouteVerdict::Live, Instant::now());
    assert!(!views.begin_show(&a, 2).unwrap().take_keyboard);
}
