//! The scenarios the chat acceptance run measures. Each returns the JSON the
//! harness asserts on; none of them decides pass or fail itself.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::{AppHandle, Listener, Manager, Runtime};

use super::acceptance_driver::{select, wait_live, DrivenChat, Selections};
use super::acceptance_probe::{
    is_hidden, page_path, press, Key, COMMAND_EQUALS, COMMAND_LEFT, COMMAND_RIGHT, COMMAND_W,
    PLAIN_A,
};
use super::control;
use super::key_monitor::holds_keyboard;
use crate::native_terminal::chords::NATIVE_CHORD_EVENT;
use crate::native_terminal::frames::NativeTerminalFrame;

const SAMPLE_EVERY: Duration = Duration::from_millis(16);
const SWITCH_WINDOW: Duration = Duration::from_millis(400);
const DRIFT_WINDOW: Duration = Duration::from_secs(3);
const SWITCH_CYCLES: usize = 6;
const MAX_LISTED: usize = 20;

/// One sample of every driven view; a violation is any unhidden view that is
/// not `expected`, or `expected` unhidden on a route other than its thread's.
async fn sample_views<R: Runtime>(
    app: &AppHandle<R>,
    chats: &[DrivenChat<R>],
    expected: &str,
    violations: &mut Vec<Value>,
    elapsed: Duration,
) -> bool {
    let mut expected_shown = false;
    let mut unhidden = 0;
    for chat in chats {
        if is_hidden(app, chat.address).await != Some(false) {
            continue;
        }
        unhidden += 1;
        let path = page_path(&chat.webview).await;
        let on_thread = path.as_deref() == Some(chat.thread_path.as_str());
        if chat.run_id != expected || !on_thread {
            violations.push(json!({
                "ms": elapsed.as_millis() as u64,
                "shownRun": chat.run_id,
                "selectedRun": expected,
                "onThread": on_thread,
            }));
        } else {
            expected_shown = true;
        }
    }
    if unhidden > 1 {
        violations.push(json!({ "ms": elapsed.as_millis() as u64, "unhiddenViews": unhidden }));
    }
    expected_shown
}

/// Alternates the two chats, sampling every 16 ms for 400 ms after each select.
pub(crate) async fn switching<R: Runtime>(
    app: &AppHandle<R>,
    chats: &[DrivenChat<R>],
    frame: NativeTerminalFrame,
    selections: &mut Selections,
) -> Value {
    let mut violations = Vec::new();
    let mut cycles = Vec::new();
    let mut samples = 0;
    for cycle in 0..SWITCH_CYCLES {
        let chat = &chats[(cycle + 1) % chats.len()];
        let started = Instant::now();
        if let Err(error) = select(app, &chat.run_id, frame, selections).await {
            return json!({ "failed": error });
        }
        let mut shown_after = None;
        while started.elapsed() < SWITCH_WINDOW {
            samples += 1;
            let shown =
                sample_views(app, chats, &chat.run_id, &mut violations, started.elapsed()).await;
            if shown && shown_after.is_none() {
                shown_after = Some(started.elapsed().as_millis() as u64);
            }
            tokio::time::sleep(SAMPLE_EVERY).await;
        }
        cycles.push(json!({ "run": chat.run_id, "shownAfterMs": shown_after }));
    }
    violations.truncate(MAX_LISTED);
    json!({ "samples": samples, "cycles": cycles, "violations": violations })
}

/// Opens and closes a Ticketry overlay over a focused, live chat.
pub(crate) async fn overlay<R: Runtime>(
    app: &AppHandle<R>,
    chat: &DrivenChat<R>,
    frame: NativeTerminalFrame,
    selections: &mut Selections,
) -> Value {
    if select(app, &chat.run_id, frame, selections).await.is_err()
        || !wait_live(app, &chat.run_id).await
    {
        return json!({ "failed": "the chat never became live" });
    }
    let held_before = focus(app, chat).await;
    let opened = control::set_overlay(app, true).await;
    let hidden_at_once = is_hidden(app, chat.address).await;
    let keyboard_left = !holds_keyboard(&chat.webview).await;
    let closed = control::set_overlay(app, false).await;
    let shown_again = wait_live(app, &chat.run_id).await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    json!({
        "heldKeyboardBefore": held_before,
        "commandsOk": opened.is_ok() && closed.is_ok(),
        "hiddenAtOnce": hidden_at_once,
        "keyboardLeftChat": keyboard_left,
        "shownAgain": shown_again,
        "keyboardRestored": holds_keyboard(&chat.webview).await,
    })
}

async fn focus<R: Runtime>(app: &AppHandle<R>, chat: &DrivenChat<R>) -> bool {
    let _ = control::focus(app, &chat.run_id);
    tokio::time::sleep(Duration::from_millis(150)).await;
    holds_keyboard(&chat.webview).await
}

/// Presses real keys inside a focused chat and records the chords reported.
pub(crate) async fn chords<R: Runtime>(
    app: &AppHandle<R>,
    chats: &[DrivenChat<R>],
    frame: NativeTerminalFrame,
    selections: &mut Selections,
) -> Value {
    let received: Arc<Mutex<Vec<Value>>> = Arc::default();
    let sink = received.clone();
    let listener = app.listen_any(NATIVE_CHORD_EVENT, move |event| {
        if let Ok(payload) = serde_json::from_str::<Value>(event.payload()) {
            sink.lock().expect("chord list").push(payload);
        }
    });
    let chat = &chats[0];
    let keys: [Key; 5] = [COMMAND_RIGHT, COMMAND_LEFT, COMMAND_W, COMMAND_EQUALS, PLAIN_A];
    let mut presses = Vec::new();
    for key in keys {
        let live = select(app, &chat.run_id, frame, selections).await.is_ok()
            && wait_live(app, &chat.run_id).await;
        // A ⌘W the monitor did not take would reach the window's own menu.
        if !live || !focus(app, chat).await {
            presses.push(json!({ "key": key.name, "skipped": "the chat did not hold the keyboard" }));
            continue;
        }
        received.lock().expect("chord list").clear();
        let posted = press(app, chat.address, key).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        let chords: Vec<Value> = received.lock().expect("chord list").drain(..).collect();
        presses.push(json!({
            "key": key.name,
            "posted": posted,
            "chords": chords,
            "chatKeptKeyboard": holds_keyboard(&chat.webview).await,
        }));
    }
    app.unlisten(listener);
    json!({ "chatLabel": chat.webview.label(), "presses": presses })
}

/// Pushes a live chat off its thread two ways and watches what is shown.
pub(crate) async fn drift<R: Runtime>(
    app: &AppHandle<R>,
    chat: &DrivenChat<R>,
    frame: NativeTerminalFrame,
    selections: &mut Selections,
) -> Value {
    let pushes = [
        ("in-app route", "history.pushState({}, '', '/'); dispatchEvent(new PopStateEvent('popstate', { state: {} }));"),
        ("full load", "location.assign(location.origin + '/');"),
    ];
    let mut results = Vec::new();
    for (name, script) in pushes {
        if select(app, &chat.run_id, frame, selections).await.is_err()
            || !wait_live(app, &chat.run_id).await
        {
            results.push(json!({ "push": name, "failed": "the chat was not live first" }));
            continue;
        }
        let pushed = chat.webview.eval(script).is_ok();
        let started = Instant::now();
        let mut violations = Vec::new();
        let chats = std::slice::from_ref(chat);
        while started.elapsed() < DRIFT_WINDOW {
            sample_views(app, chats, &chat.run_id, &mut violations, started.elapsed()).await;
            tokio::time::sleep(SAMPLE_EVERY).await;
        }
        violations.retain(|violation| violation["onThread"] == json!(false));
        violations.truncate(MAX_LISTED);
        let returned = wait_live(app, &chat.run_id).await;
        let state = app
            .state::<super::state::AgentChatState>()
            .views()
            .view_for_run(&chat.run_id)
            .map(|view| view.state.as_str());
        results.push(json!({
            "push": name,
            "pushed": pushed,
            "driftedPageShown": violations,
            "returnedLive": returned,
            "state": state,
        }));
    }
    json!(results)
}

/// Asks a chat page to open a window; no new web view may appear.
pub(crate) async fn new_window<R: Runtime>(
    app: &AppHandle<R>,
    chat: &DrivenChat<R>,
    webviews_before: usize,
) -> Value {
    let windows_before = app.webview_windows().len();
    let asked = chat.webview.eval("window.open('about:blank', '_blank');").is_ok();
    tokio::time::sleep(Duration::from_millis(500)).await;
    json!({
        "asked": asked,
        "webviewsBefore": webviews_before,
        "webviewsAfter": app.webviews().len(),
        "windowsBefore": windows_before,
        "windowsAfter": app.webview_windows().len(),
    })
}
