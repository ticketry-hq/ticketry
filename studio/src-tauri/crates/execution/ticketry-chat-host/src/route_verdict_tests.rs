use super::*;

const THREAD: &str = "/env/thread-a";

fn on(path: &str) -> RouteReport {
    RouteReport {
        path: path.into(),
        locked: Some(THREAD.into()),
        hidden: false,
        gave_up: None,
        lock_running: true,
    }
}

#[test]
fn no_sample_yet_is_loading() {
    assert_eq!(route_verdict(None, THREAD), RouteVerdict::Loading);
}

#[test]
fn the_locked_thread_visible_is_live() {
    assert_eq!(route_verdict(Some(&on(THREAD)), THREAD), RouteVerdict::Live);
}

#[test]
fn a_drift_being_snapped_back_is_returning() {
    let mut report = on("/env/thread-b");
    report.hidden = true;
    assert_eq!(
        route_verdict(Some(&report), THREAD),
        RouteVerdict::Returning
    );
    // Snapped back but not yet shown again by the lock.
    let mut snapped = on(THREAD);
    snapped.hidden = true;
    assert_eq!(
        route_verdict(Some(&snapped), THREAD),
        RouteVerdict::Returning
    );
}

#[test]
fn pair_is_sign_in_whether_or_not_the_lock_ran() {
    let mut report = on("/pair");
    report.locked = None;
    report.hidden = true;
    assert_eq!(route_verdict(Some(&report), THREAD), RouteVerdict::SignIn);
    report.lock_running = false;
    assert_eq!(route_verdict(Some(&report), THREAD), RouteVerdict::SignIn);
}

#[test]
fn a_reload_off_the_thread_is_navigated_back() {
    let mut report = on("/draft/x");
    report.locked = None;
    report.hidden = true;
    assert_eq!(route_verdict(Some(&report), THREAD), RouteVerdict::Return);
}

#[test]
fn a_page_without_the_lock_is_loading_on_the_thread_and_returned_elsewhere() {
    let mut report = on(THREAD);
    report.lock_running = false;
    assert_eq!(route_verdict(Some(&report), THREAD), RouteVerdict::Loading);
    report.path = "/".into();
    assert_eq!(route_verdict(Some(&report), THREAD), RouteVerdict::Return);
}

#[test]
fn a_page_locked_to_another_thread_is_returned() {
    let mut report = on("/env/thread-b");
    report.locked = Some("/env/thread-b".into());
    assert_eq!(route_verdict(Some(&report), THREAD), RouteVerdict::Return);
}

#[test]
fn giving_up_checks_the_thread_before_calling_it_wandered() {
    for reason in ["bounced", "wandered"] {
        let mut report = on("/");
        report.hidden = true;
        report.gave_up = Some(reason.into());
        assert_eq!(
            route_verdict(Some(&report), THREAD),
            RouteVerdict::CheckThread
        );
    }
    assert_eq!(
        RouteVerdict::after_standing(ThreadStanding::Archived),
        RouteVerdict::ThreadArchived
    );
    assert_eq!(
        RouteVerdict::after_standing(ThreadStanding::Deleted),
        RouteVerdict::ThreadMissing
    );
    assert_eq!(
        RouteVerdict::after_standing(ThreadStanding::Missing),
        RouteVerdict::ThreadMissing
    );
    assert_eq!(
        RouteVerdict::after_standing(ThreadStanding::Present),
        RouteVerdict::Wandered
    );
    assert_eq!(
        RouteVerdict::after_standing(ThreadStanding::Unreachable),
        RouteVerdict::HostUnreachable
    );
}

#[test]
fn the_route_report_reads_the_lock_object() {
    let report: RouteReport = serde_json::from_str(
        r#"{"path":"/","locked":"/env/thread-a","hidden":true,"gaveUp":"bounced","lockRunning":true}"#,
    )
    .unwrap();
    assert_eq!(report.gave_up.as_deref(), Some("bounced"));
}
