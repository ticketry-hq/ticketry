//! A slow `connect status` never delays a Phone read, and one refresh runs at
//! a time. The `t3` here is a shell script that answers only `connect status`,
//! after two seconds; the supervisor it is handed never becomes Ready.
//! Restart chat host invalidates the cache, so the next read refreshes, and a
//! refresh running across a restart is never stored or reported.

use std::os::unix::fs::PermissionsExt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;
use tauri::{Listener, Manager};
use ticketry_chat_host::{ChatHostConfig, ChatHostSupervisor};

use super::*;
use crate::desktop::child_webview_harness::{app_with_chat_child, invoke};

const SLOW_CONNECT_T3: &str = r#"#!/bin/sh
case "$1 $2 $3" in
  "connect status --json")
    echo connect >> "__LOG__"
    sleep 2
    echo '{"authenticated":true,"linked":true,"revoked":false}' ;;
  *) exit 2 ;;
esac
"#;

fn linked() -> T3ConnectStatus {
    T3ConnectStatus {
        authenticated: true,
        linked: true,
        revoked: false,
        reachable: None,
    }
}

#[test]
fn phone_connect_cache_refreshes_once_when_empty_or_stale() {
    let cache = PhoneConnectCache::default();
    let start = Instant::now();
    assert_eq!(
        cache.begin_read(start),
        (
            ConnectView {
                checking: true,
                ..ConnectView::default()
            },
            Some(0)
        )
    );
    assert!(
        cache.begin_read(start).1.is_none(),
        "a refresh is already running"
    );
    let RefreshEnd::Done(done) = cache.finish(0, Ok(linked()), start) else {
        panic!("a current refresh is stored");
    };
    assert_eq!(
        done,
        ConnectView {
            connect: Some(linked()),
            connect_error: None,
            checking: false
        }
    );
    assert_eq!(
        cache.begin_read(start + Duration::from_secs(59)),
        (done.clone(), None)
    );
    let (stale, refresh) = cache.begin_read(start + FRESH_FOR);
    assert_eq!(refresh, Some(0));
    assert_eq!(
        stale.connect,
        Some(linked()),
        "the old result shows while checking"
    );
    assert!(stale.checking);
    let RefreshEnd::Done(failed) = cache.finish(0, Err("timedOut".to_owned()), start + FRESH_FOR)
    else {
        panic!("a current refresh is stored");
    };
    assert_eq!(failed.connect, None);
    assert_eq!(failed.connect_error.as_deref(), Some("timedOut"));
}

#[test]
fn phone_connect_cache_invalidation_refreshes_a_fresh_result() {
    let cache = PhoneConnectCache::default();
    let start = Instant::now();
    let (_, generation) = cache.begin_read(start);
    let RefreshEnd::Done(done) = cache.finish(generation.unwrap(), Ok(linked()), start) else {
        panic!("a current refresh is stored");
    };
    assert_eq!(cache.begin_read(start).1, None, "fresh");

    cache.invalidate();
    let (view, generation) = cache.begin_read(start);
    assert_eq!(
        generation,
        Some(1),
        "a fresh result refreshes after a restart"
    );
    assert!(view.checking);
    assert_eq!(
        view.connect, done.connect,
        "the old result shows while checking"
    );
    assert!(matches!(
        cache.finish(1, Ok(linked()), start),
        RefreshEnd::Done(_)
    ));
    assert_eq!(cache.begin_read(start).1, None);
}

#[test]
fn phone_connect_cache_a_refresh_across_a_restart_with_no_later_read_is_dropped() {
    let cache = PhoneConnectCache::default();
    let start = Instant::now();
    let not_linked = T3ConnectStatus {
        linked: false,
        ..linked()
    };
    assert_eq!(cache.begin_read(start).1, Some(0));

    // Restart while the refresh runs against the old sidecar: its answer is
    // neither stored nor run again at once, so nothing marks it fresh.
    cache.invalidate();
    assert_eq!(cache.finish(0, Ok(not_linked), start), RefreshEnd::Dropped);

    // The read on Ready starts the post-restart refresh.
    let (view, generation) = cache.begin_read(start);
    assert_eq!(generation, Some(1));
    assert!(view.checking);
    assert_eq!(view.connect, None, "the pre-restart answer was not stored");
    assert!(matches!(
        cache.finish(1, Ok(linked()), start),
        RefreshEnd::Done(ConnectView { connect: Some(_), checking: false, .. })
    ));
}

#[test]
fn phone_connect_cache_a_read_after_a_restart_reruns_the_refresh_in_flight() {
    let cache = PhoneConnectCache::default();
    let start = Instant::now();
    assert_eq!(cache.begin_read(start).1, Some(0));
    cache.invalidate();

    // The read on Ready lands while the old refresh still runs.
    let (view, generation) = cache.begin_read(start);
    assert_eq!(generation, None, "one refresh at a time");
    assert!(view.checking);
    assert_eq!(cache.finish(0, Ok(linked()), start), RefreshEnd::Rerun(1));
    assert!(cache.begin_read(start).0.checking, "still checking");
    assert!(matches!(
        cache.finish(1, Ok(linked()), start),
        RefreshEnd::Done(_)
    ));
    assert_eq!(cache.begin_read(start).1, None);

    // A second restart forgets a reader of the first.
    assert_eq!(cache.begin_read(start + FRESH_FOR).1, Some(1));
    cache.invalidate();
    cache.begin_read(start + FRESH_FOR);
    cache.invalidate();
    assert_eq!(
        cache.finish(1, Ok(linked()), start + FRESH_FOR),
        RefreshEnd::Dropped
    );
}

fn slow_t3(root: &std::path::Path) -> (Arc<ChatHostSupervisor>, std::path::PathBuf) {
    let log = root.join("connect.log");
    let script = root.join("t3");
    std::fs::write(
        &script,
        SLOW_CONNECT_T3.replace("__LOG__", log.to_str().unwrap()),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let config = ChatHostConfig::new(script, 47333, &data).unwrap();
    let supervisor = tauri::async_runtime::block_on(async { ChatHostSupervisor::start(config) });
    (supervisor, log)
}

fn wait_for_events(events: &Mutex<Vec<String>>, count: usize) -> Value {
    let deadline = Instant::now() + Duration::from_secs(15);
    while events.lock().unwrap().len() < count && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    let payload = events
        .lock()
        .unwrap()
        .get(count - 1)
        .cloned()
        .expect("the event");
    serde_json::from_str(&payload).unwrap()
}

#[test]
fn phone_connect_cache_a_read_after_restart_checks_again_and_reports() {
    let root = tempfile::tempdir().unwrap();
    let (supervisor, log) = slow_t3(root.path());
    let access = supervisor.phone_access();
    let app = app_with_chat_child(
        |builder| builder.manage(PhoneConnectCache::default()),
        tauri::generate_handler![super::super::commands::agent_chat_host_restart],
    );
    let handle = app.main.app_handle();
    let events = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen = events.clone();
    handle.listen(PHONE_CONNECT_STATUS_EVENT, move |event| {
        seen.lock().unwrap().push(event.payload().to_owned());
    });

    connect_for_read(handle, &access);
    wait_for_events(&events, 1);
    let cached = connect_for_read(handle, &access);
    assert!(!cached.checking, "fresh for a minute");

    // This test app manages no chat host, so the restart itself is refused
    // after it has invalidated the cache.
    let _ = invoke(&app.main, "agent_chat_host_restart", Value::Null);
    let after = connect_for_read(handle, &access);
    assert!(after.checking, "a read after a restart checks again");
    assert_eq!(
        after.connect,
        Some(linked()),
        "the old result shows meanwhile"
    );
    let payload = wait_for_events(&events, 2);
    assert_eq!(payload["checking"], serde_json::json!(false));
    assert_eq!(payload["connect"]["linked"], serde_json::json!(true));
    assert_eq!(std::fs::read_to_string(&log).unwrap().lines().count(), 2);

    tauri::async_runtime::block_on(async move { supervisor.shutdown().await });
}

#[test]
fn phone_connect_cache_a_restart_mid_refresh_reports_nothing_read_before_it() {
    let root = tempfile::tempdir().unwrap();
    let (supervisor, log) = slow_t3(root.path());
    let access = supervisor.phone_access();
    let app = app_with_chat_child(
        |builder| builder.manage(PhoneConnectCache::default()),
        tauri::generate_handler![],
    );
    let handle = app.main.app_handle();
    let events = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen = events.clone();
    handle.listen(PHONE_CONNECT_STATUS_EVENT, move |event| {
        seen.lock().unwrap().push(event.payload().to_owned());
    });

    assert!(connect_for_read(handle, &access).checking);
    handle.state::<PhoneConnectCache>().invalidate();
    // The two-second refresh ends against the old sidecar; give it time to
    // be stored or run again, which it must not.
    std::thread::sleep(Duration::from_secs(4));
    assert_eq!(
        std::fs::read_to_string(&log).unwrap().lines().count(),
        1,
        "no rerun while the host restarts"
    );
    assert!(events.lock().unwrap().is_empty(), "nothing reported");

    let on_ready = connect_for_read(handle, &access);
    assert!(on_ready.checking, "the read on Ready checks again");
    let payload = wait_for_events(&events, 1);
    assert_eq!(payload["checking"], serde_json::json!(false));
    assert_eq!(std::fs::read_to_string(&log).unwrap().lines().count(), 2);

    tauri::async_runtime::block_on(async move { supervisor.shutdown().await });
}

#[test]
fn phone_connect_cache_a_slow_connect_status_does_not_delay_the_read() {
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("connect.log");
    let script = root.path().join("t3");
    std::fs::write(
        &script,
        SLOW_CONNECT_T3.replace("__LOG__", log.to_str().unwrap()),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    let data = root.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let config = ChatHostConfig::new(script, 47333, &data).unwrap();
    let supervisor = tauri::async_runtime::block_on(async { ChatHostSupervisor::start(config) });
    let access = supervisor.phone_access();

    let app = app_with_chat_child(
        |builder| builder.manage(PhoneConnectCache::default()),
        tauri::generate_handler![],
    );
    let handle = app.main.app_handle();
    let events = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen = events.clone();
    handle.listen(PHONE_CONNECT_STATUS_EVENT, move |event| {
        seen.lock().unwrap().push(event.payload().to_owned());
    });

    let began = Instant::now();
    let first = connect_for_read(handle, &access);
    let second = connect_for_read(handle, &access);
    assert!(
        began.elapsed() < Duration::from_secs(1),
        "{:?}",
        began.elapsed()
    );
    assert_eq!(
        first,
        ConnectView {
            checking: true,
            ..ConnectView::default()
        }
    );
    assert_eq!(second, first);

    let deadline = Instant::now() + Duration::from_secs(15);
    while events.lock().unwrap().is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    let payload: serde_json::Value =
        serde_json::from_str(&events.lock().unwrap().first().cloned().expect("one event")).unwrap();
    assert_eq!(payload["checking"], serde_json::json!(false));
    assert_eq!(payload["connect"]["linked"], serde_json::json!(true));
    assert_eq!(payload["connectError"], serde_json::Value::Null);

    let began = Instant::now();
    let cached = connect_for_read(handle, &access);
    assert!(began.elapsed() < Duration::from_secs(1));
    assert_eq!(cached.connect, Some(linked()));
    assert!(!cached.checking);
    assert_eq!(
        std::fs::read_to_string(&log).unwrap().lines().count(),
        1,
        "one refresh"
    );

    tauri::async_runtime::block_on(async move { supervisor.shutdown().await });
}
