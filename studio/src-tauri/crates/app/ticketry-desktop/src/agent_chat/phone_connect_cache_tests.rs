//! A slow `connect status` never delays a Phone read, and one refresh runs at
//! a time. The `t3` here is a shell script that answers only `connect status`,
//! after two seconds; the supervisor it is handed never becomes Ready.
//! Restart chat host invalidates the cache, so the next read refreshes.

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
    let done = cache.finish(0, Ok(linked()), start).unwrap();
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
    let failed = cache
        .finish(0, Err("timedOut".to_owned()), start + FRESH_FOR)
        .unwrap();
    assert_eq!(failed.connect, None);
    assert_eq!(failed.connect_error.as_deref(), Some("timedOut"));
}

#[test]
fn phone_connect_cache_invalidation_refreshes_a_fresh_result_and_reruns_one_in_flight() {
    let cache = PhoneConnectCache::default();
    let start = Instant::now();
    let (_, generation) = cache.begin_read(start);
    let done = cache
        .finish(generation.unwrap(), Ok(linked()), start)
        .unwrap();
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

    // A restart while that refresh runs: its result predates the restart.
    cache.invalidate();
    assert_eq!(cache.finish(1, Ok(linked()), start), Err(2));
    assert!(cache.begin_read(start).0.checking, "still checking");
    assert!(cache.finish(2, Ok(linked()), start).is_ok());
    assert_eq!(cache.begin_read(start).1, None);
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
