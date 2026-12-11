use super::*;
use ticketry_chat_host::{RouteVerdict, ThreadStanding};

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

fn created(views: &mut ChatViews, run: &str, counter: u64) -> String {
    views
        .select(run, &format!("thread-{run}"), counter)
        .expect("current selection")
        .create
        .expect("a new view")
}

#[test]
fn views_are_created_lazily_and_reused() {
    let mut views = ChatViews::default();
    let label = created(&mut views, "a", 1);
    assert!(label.starts_with(CHAT_VIEW_LABEL_PREFIX));
    let again = views.select("a", "thread-a", 2).unwrap();
    assert_eq!(again.create, None);
    assert!(views.is_current(&label, 2));
    assert!(!views.is_current(&label, 1));
}

#[test]
fn a_changed_origin_rebuilds_the_same_runs_child_view() {
    let mut views = ChatViews::default();
    let route = |origin: &str| BoundRoute {
        environment_id: "office".into(),
        origin: origin.into(),
        thread_path: "/office/thread".into(),
        remote: None,
    };
    let first = views
        .select_bound("a", "thread", 1, route("http://127.0.0.1:45000"))
        .unwrap()
        .create
        .unwrap();
    let changed = views
        .select_bound("a", "thread", 2, route("http://127.0.0.1:45001"))
        .unwrap();
    assert_eq!(changed.evict, vec![first.clone()]);
    let second = changed.create.unwrap();
    assert_ne!(first, second);
    assert!(views.is_current(&second, 2));
}

#[test]
fn source_sign_out_releases_the_remote_endpoint_with_its_child() {
    let directory = tempfile::tempdir().unwrap();
    let connection = directory.path().join("endpoint.json");
    std::fs::write(
        &connection,
        serde_json::json!({
            "origin": "http://127.0.0.1:45000",
            "environmentId": "office",
            "threads": {},
            "bearerTokenFile": directory.path().join("not-read"),
            "pairingCommand": ["/usr/bin/false"],
        })
        .to_string(),
    )
    .unwrap();
    let endpoint = Arc::new(ticketry_chat_host::DevEndpoint::from_file(&connection).unwrap());
    let mut views = ChatViews::default();
    let remote = views
        .select_bound(
            "remote",
            "thread",
            1,
            BoundRoute {
                environment_id: "office".into(),
                origin: endpoint.origin().into(),
                thread_path: "/office/thread".into(),
                remote: Some(RemoteRoute {
                    authority: crate::desktop::board_chat::BoardChatAuthority::fixture("home"),
                    endpoint: endpoint.clone(),
                }),
            },
        )
        .unwrap()
        .create
        .unwrap();
    // A Live view still checks its authority, at the slower local-read rate.
    views.view_mut(&remote).unwrap().state = ChatTabState::Live;
    let now = Instant::now();
    assert!(views.claim_remote_check(&remote, 1, now));
    assert!(!views.claim_remote_check(&remote, 1, now + Duration::from_millis(250)));
    assert!(views.claim_remote_check(&remote, 1, now + Duration::from_secs(2)));
    let local = created(&mut views, "local", 2);
    assert!(!views.claim_remote_check(&remote, 1, now + Duration::from_secs(4)));
    assert!(!views.claim_remote_check(&local, 2, now + Duration::from_secs(4)));
    assert_eq!(Arc::strong_count(&endpoint), 2);
    assert_eq!(
        views.remove_routes(|route| route.depends_on_environment("home")),
        vec![remote]
    );
    assert_eq!(Arc::strong_count(&endpoint), 1);
    assert!(views.is_current(&local, 2));
}

#[test]
fn a_stale_selection_is_ignored() {
    let mut views = ChatViews::default();
    created(&mut views, "a", 5);
    assert!(views.select("b", "thread-b", 4).is_none());
    assert_eq!(views.selected().unwrap().run_id, "a");
}

#[test]
fn selecting_hides_every_other_chat_view() {
    let mut views = ChatViews::default();
    let a = created(&mut views, "a", 1);
    views.mark_shown(&a, true);
    let outcome = views.select("b", "thread-b", 2).unwrap();
    assert_eq!(outcome.hide, vec![a.clone()]);
    assert!(!views.view(&a).unwrap().shown);
}

#[test]
fn the_cap_closes_the_least_recently_selected_view() {
    let mut views = ChatViews::default();
    let a = created(&mut views, "a", 1);
    created(&mut views, "b", 2);
    created(&mut views, "c", 3);
    views.select("a", "thread-a", 4).unwrap();
    let outcome = views.select("d", "thread-d", 5).unwrap();
    assert_eq!(outcome.evict.len(), 1);
    assert_ne!(outcome.evict[0], a, "a was selected more recently than b");
    assert!(views.view_for_run("b").is_none());
    assert!(views.view_for_run("a").is_some());
}

#[test]
fn deselect_only_clears_the_matching_selection() {
    let mut views = ChatViews::default();
    let a = created(&mut views, "a", 1);
    views.select("a", "thread-a", 2).unwrap();
    assert_eq!(views.deselect("a", 1), None, "older counter");
    assert_eq!(views.deselect("a", 2), Some(a));
    assert!(views.selected().is_none());
}

#[test]
fn place_reports_a_shown_view_only() {
    let mut views = ChatViews::default();
    let a = created(&mut views, "a", 1);
    assert_eq!(views.place("a", frame()), None);
    views.mark_shown(&a, true);
    assert_eq!(views.place("a", frame()), Some(a));
}

#[test]
fn live_shows_and_returning_hides() {
    let mut views = ChatViews::default();
    let a = created(&mut views, "a", 1);
    let now = Instant::now();
    assert_eq!(
        views.decide(&a, RouteVerdict::Live, now),
        Some((GuardStep::Show, None)),
        "Live is reported by the show, not by the sample"
    );
    assert_eq!(
        views.decide(&a, RouteVerdict::Returning, now),
        Some((GuardStep::Hide, Some(ChatTabState::Returning)))
    );
}

#[test]
fn sign_in_is_tried_twice_then_fails() {
    let mut views = ChatViews::default();
    let a = created(&mut views, "a", 1);
    let start = Instant::now();
    assert_eq!(
        views.decide(&a, RouteVerdict::SignIn, start).unwrap().0,
        GuardStep::SignIn
    );
    // While the first sign-in may still be running, samples only wait.
    let soon = start + Duration::from_secs(1);
    assert_eq!(
        views.decide(&a, RouteVerdict::SignIn, soon).unwrap().0,
        GuardStep::Hide
    );
    let later = start + SIGN_IN_WAIT;
    assert_eq!(
        views.decide(&a, RouteVerdict::SignIn, later).unwrap().0,
        GuardStep::SignIn
    );
    let last = later + SIGN_IN_WAIT;
    assert_eq!(
        views.decide(&a, RouteVerdict::SignIn, last),
        Some((GuardStep::Hide, Some(ChatTabState::SignInFailed)))
    );
    assert!(!views.wants_sample(&a));
}

#[test]
fn a_second_return_inside_the_window_checks_the_thread() {
    let mut views = ChatViews::default();
    let a = created(&mut views, "a", 1);
    let start = Instant::now();
    assert_eq!(
        views.decide(&a, RouteVerdict::Return, start).unwrap().0,
        GuardStep::Return
    );
    let waiting = start + Duration::from_secs(1);
    assert_eq!(
        views.decide(&a, RouteVerdict::Return, waiting).unwrap().0,
        GuardStep::Hide
    );
    let again = start + RETURN_WAIT;
    assert_eq!(
        views.decide(&a, RouteVerdict::Return, again).unwrap().0,
        GuardStep::CheckStanding
    );
    assert!(!views.wants_sample(&a));
    assert_eq!(
        views.settle_from_standing(&a, 1, Some(ThreadStanding::Present)),
        Some(ChatTabState::Wandered)
    );
}

#[test]
fn a_page_that_never_runs_the_lock_is_checked_against_the_host() {
    let mut views = ChatViews::default();
    let a = created(&mut views, "a", 1);
    let start = Instant::now();
    assert_eq!(
        views.decide(&a, RouteVerdict::Loading, start).unwrap().0,
        GuardStep::Hide
    );
    assert_eq!(
        views
            .decide(&a, RouteVerdict::Loading, start + LOADING_LIMIT)
            .unwrap()
            .0,
        GuardStep::CheckStanding
    );
    assert_eq!(
        views.settle_from_standing(&a, 1, None),
        Some(ChatTabState::HostUnreachable)
    );
}

#[test]
fn a_reselected_view_ignores_the_previous_standing_check() {
    let mut views = ChatViews::default();
    let a = created(&mut views, "a", 1);
    let now = Instant::now();
    assert_eq!(
        views.decide(&a, RouteVerdict::CheckThread, now).unwrap().0,
        GuardStep::CheckStanding
    );

    views.select("a", "thread-a", 2).unwrap();
    assert!(views.wants_sample(&a));
    assert_eq!(
        views.decide(&a, RouteVerdict::CheckThread, now).unwrap().0,
        GuardStep::CheckStanding
    );
    assert_eq!(views.settle_from_standing(&a, 1, None), None);
    assert!(!views.wants_sample(&a));
    assert_eq!(
        views.settle_from_standing(&a, 2, Some(ThreadStanding::Present)),
        Some(ChatTabState::Wandered)
    );
}

#[test]
fn a_page_that_gave_up_settles_from_the_thread_standing() {
    for (standing, state) in [
        (ThreadStanding::Archived, ChatTabState::ThreadArchived),
        (ThreadStanding::Deleted, ChatTabState::ThreadMissing),
        (ThreadStanding::Missing, ChatTabState::ThreadMissing),
        (ThreadStanding::Present, ChatTabState::Wandered),
    ] {
        let mut views = ChatViews::default();
        let a = created(&mut views, "a", 1);
        assert_eq!(
            views
                .decide(&a, RouteVerdict::CheckThread, Instant::now())
                .unwrap()
                .0,
            GuardStep::CheckStanding
        );
        assert_eq!(
            views.settle_from_standing(&a, 1, Some(standing)),
            Some(state)
        );
        assert_eq!(
            views.decide(&a, RouteVerdict::Live, Instant::now()),
            Some((GuardStep::Hide, None)),
            "a settled view is never shown again"
        );
    }
}

#[test]
fn removing_the_selected_run_clears_the_selection() {
    let mut views = ChatViews::default();
    let a = created(&mut views, "a", 1);
    assert_eq!(views.remove("a"), Some(a));
    assert!(views.selected().is_none());
    assert!(views.selected_view().is_none());
}

#[test]
fn a_failed_build_removes_only_its_own_view() {
    let mut views = ChatViews::default();
    let first = created(&mut views, "a", 1);
    views.remove("a");
    let second = created(&mut views, "a", 2);
    assert!(
        !views.remove_label(&first),
        "the first view is already gone"
    );
    assert_eq!(views.selected().unwrap().counter, 2);
    assert!(views.view(&second).is_some());
    assert!(views.remove_label(&second));
    assert!(views.selected().is_none());
}

#[test]
fn a_page_reload_starts_the_registry_over() {
    let mut views = ChatViews::default();
    let a = created(&mut views, "a", 7);
    views.overlay_open = true;
    views.refocus_label = Some(a.clone());
    assert_eq!(views.reset(), vec![a.clone()]);
    assert!(views.selected().is_none());
    assert!(!views.overlay_open);
    assert_eq!(views.refocus_label, None);
    let fresh = created(&mut views, "a", 1);
    assert_ne!(fresh, a, "labels are never reused");
}

#[test]
fn a_new_selection_drops_the_pending_refocus() {
    let mut views = ChatViews::default();
    let a = created(&mut views, "a", 1);
    views.refocus_label = Some(a);
    created(&mut views, "b", 2);
    assert_eq!(views.refocus_label, None);
}

/// A view shown for selection 1, then left (deselected) for another tab.
fn left_live_view(views: &mut ChatViews) -> String {
    let a = created(views, "a", 1);
    views.place("a", frame());
    views.decide(&a, RouteVerdict::Live, Instant::now());
    assert!(views.begin_show(&a, 1).is_some());
    assert_eq!(views.deselect("a", 1), Some(a.clone()));
    a
}

#[test]
fn reselecting_a_hidden_live_view_reports_loading_until_it_is_shown() {
    let mut views = ChatViews::default();
    let a = left_live_view(&mut views);
    views.select("a", "thread-a", 2).unwrap();
    let view = views.view(&a).unwrap();
    assert_eq!(
        view.state,
        ChatTabState::Loading,
        "select reports loading, not a stale live"
    );
    assert!(
        view.frame.is_none(),
        "the last selection's rectangle is dropped"
    );
    // The guard's Live sample reports nothing and cannot show it before place.
    assert_eq!(
        views.decide(&a, RouteVerdict::Live, Instant::now()),
        Some((GuardStep::Show, None))
    );
    assert!(
        views.begin_show(&a, 2).is_none(),
        "no frame for this selection yet"
    );
    views.place("a", frame());
    let showing = views.begin_show(&a, 2).expect("shown once placed");
    assert_eq!(showing.run_id, "a");
}

#[test]
fn reselecting_a_view_that_is_still_shown_keeps_it_live() {
    let mut views = ChatViews::default();
    let a = created(&mut views, "a", 1);
    views.place("a", frame());
    views.decide(&a, RouteVerdict::Live, Instant::now());
    views.begin_show(&a, 1).unwrap();
    views.select("a", "thread-a", 2).unwrap();
    let view = views.view(&a).unwrap();
    assert_eq!(view.state, ChatTabState::Live);
    assert!(view.frame.is_some());
}
