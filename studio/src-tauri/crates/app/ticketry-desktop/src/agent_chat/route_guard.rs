//! The poll half of the route guard.
//!
//! `on_navigation` never sees T3's in-app route changes, so the page's route
//! lock holds the thread and publishes `window.__ticketryRoute`. While a chat is
//! selected this task reads that object every 250 ms with `eval_with_callback`,
//! asks [`ticketry_chat_host::route_verdict`] what it means and lets
//! [`ChatViews::decide`](super::views::ChatViews::decide) choose the step. Only a
//! Live sample for the current selection, with no overlay open, shows the view.
//! A sample taken for an older selection is dropped.

use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{
    AppHandle, Emitter, EventTarget, LogicalPosition, LogicalSize, Manager, Rect, Runtime, Webview,
};
use ticketry_chat_host::{fetch_thread_standing, mint_pairing_token, route_verdict, RouteReport};
use tokio::sync::oneshot;

use super::state::AgentChatState;
use super::view_builder::thread_url;
use super::views::{ChatTabState, GuardStep};
use crate::desktop::main_webview::MAIN_WEBVIEW_LABEL;

/// Event the main page listens to for each chat tab's state.
pub(crate) const AGENT_CHAT_STATE_EVENT: &str = "agent-chat-state";
const POLL_INTERVAL: Duration = Duration::from_millis(250);
const SAMPLE_TIMEOUT: Duration = Duration::from_secs(1);
const SAMPLE_SCRIPT: &str = "(() => { const r = window.__ticketryRoute; \
return { path: location.pathname, locked: r ? r.locked : null, hidden: r ? !!r.hidden : false, \
gaveUp: r ? r.gaveUp : null, lockRunning: !!r }; })()";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ChatStatePayload<'a> {
    run_id: &'a str,
    selection: u64,
    state: &'static str,
}

pub(crate) fn emit_state<R: Runtime>(
    app: &AppHandle<R>,
    run_id: &str,
    selection: u64,
    state: ChatTabState,
) {
    let _ = app.emit_to(
        EventTarget::webview(MAIN_WEBVIEW_LABEL),
        AGENT_CHAT_STATE_EVENT,
        ChatStatePayload {
            run_id,
            selection,
            state: state.as_str(),
        },
    );
}

/// Starts the guard on first use and asks it to sample now.
pub(crate) fn wake_guard<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AgentChatState>();
    if state.claim_guard_start() {
        let app = app.clone();
        tauri::async_runtime::spawn(async move { run_guard(app).await });
    }
    state.wake.notify_one();
}

async fn run_guard<R: Runtime>(app: AppHandle<R>) {
    let wake = app.state::<AgentChatState>().wake.clone();
    loop {
        let selected = app.state::<AgentChatState>().views().selected().is_some();
        if !selected {
            wake.notified().await;
            continue;
        }
        tick(&app).await;
        tokio::select! {
            _ = tokio::time::sleep(POLL_INTERVAL) => {}
            _ = wake.notified() => {}
        }
    }
}

struct Target {
    label: String,
    run_id: String,
    thread_id: String,
    counter: u64,
}

fn current_target(state: &AgentChatState) -> Option<Target> {
    let views = state.views();
    let counter = views.selected()?.counter;
    let view = views.selected_view()?;
    views.wants_sample(&view.label).then(|| Target {
        label: view.label.clone(),
        run_id: view.run_id.clone(),
        thread_id: view.thread_id.clone(),
        counter,
    })
}

async fn sample<R: Runtime>(webview: &Webview<R>) -> Option<RouteReport> {
    let (sender, receiver) = oneshot::channel();
    // The callback is `Fn`; it answers once.
    let sender = std::sync::Mutex::new(Some(sender));
    webview
        .eval_with_callback(SAMPLE_SCRIPT, move |answer| {
            if let Some(sender) = sender.lock().ok().and_then(|mut sender| sender.take()) {
                let _ = sender.send(answer);
            }
        })
        .ok()?;
    let answer = tokio::time::timeout(SAMPLE_TIMEOUT, receiver)
        .await
        .ok()?
        .ok()?;
    serde_json::from_str(&answer).ok()
}

async fn tick<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AgentChatState>();
    let (Some(target), Some(endpoint)) = (current_target(&state), state.endpoint()) else {
        return;
    };
    let Some(webview) = app.get_webview(&target.label) else {
        return;
    };
    let report = sample(&webview).await;
    let verdict = route_verdict(report.as_ref(), &endpoint.thread_path(&target.thread_id));
    let decision = {
        let mut views = state.views();
        if !views.is_current(&target.label, target.counter) {
            return;
        }
        views.decide(&target.label, verdict, Instant::now())
    };
    let Some((step, changed)) = decision else {
        return;
    };
    if let Some(new_state) = changed {
        emit_state(app, &target.run_id, target.counter, new_state);
    }
    if step == GuardStep::Show {
        show_if_current(app, &webview, &target.label, target.counter);
        return;
    }
    hide(&state, &webview, &target.label);
    match step {
        GuardStep::Show | GuardStep::Hide => {}
        GuardStep::Return => {
            if let Ok(url) = thread_url(&endpoint, &target.thread_id, None) {
                let _ = webview.navigate(url);
            }
        }
        GuardStep::SignIn => {
            let webview = webview.clone();
            tauri::async_runtime::spawn(async move {
                // A failed mint leaves the page on /pair; the next sample after
                // the wait tries again, then reports Sign-in failed.
                if let Ok(token) = mint_pairing_token(&endpoint).await {
                    if let Ok(url) = thread_url(&endpoint, &target.thread_id, Some(&token)) {
                        let _ = webview.navigate(url);
                    }
                }
            });
        }
        GuardStep::CheckStanding => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let standing = fetch_thread_standing(&endpoint, &target.thread_id).await;
                let state = app.state::<AgentChatState>();
                let settled = state.views().settle_from_standing(&target.label, standing);
                if let Some(settled) = settled {
                    let counter = state
                        .views()
                        .selected()
                        .filter(|selection| selection.run_id == target.run_id)
                        .map_or(target.counter, |selection| selection.counter);
                    emit_state(&app, &target.run_id, counter, settled);
                }
            });
        }
    }
}

fn hide<R: Runtime>(state: &AgentChatState, webview: &Webview<R>, label: &str) {
    let was_shown = state.views().view(label).is_some_and(|view| view.shown);
    if was_shown {
        let _ = webview.hide();
        state.views().mark_shown(label, false);
    }
}

/// Shows the view at its frame if it is still the selection and nothing covers it.
pub(crate) fn show_if_current<R: Runtime>(
    app: &AppHandle<R>,
    webview: &Webview<R>,
    label: &str,
    counter: u64,
) {
    let state = app.state::<AgentChatState>();
    let (frame, refocus) = {
        let mut views = state.views();
        if views.overlay_open || !views.is_current(label, counter) {
            return;
        }
        let Some(frame) = views.view(label).and_then(|view| view.frame) else {
            return;
        };
        if views.view(label).is_some_and(|view| view.shown) {
            return;
        }
        views.mark_shown(label, true);
        (frame, std::mem::take(&mut views.refocus_after_overlay))
    };
    let _ = webview.set_bounds(Rect {
        position: LogicalPosition::new(frame.x, frame.y).into(),
        size: LogicalSize::new(frame.width, frame.height).into(),
    });
    let _ = webview.show();
    if refocus {
        let _ = webview.set_focus();
    }
}
