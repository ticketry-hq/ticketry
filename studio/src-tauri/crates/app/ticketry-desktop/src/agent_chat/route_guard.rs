//! The poll half of the route guard.
//!
//! `on_navigation` never sees T3's in-app route changes, so the page's route
//! lock holds the thread and publishes `window.__ticketryRoute`. While a chat is
//! selected this task reads that object every 250 ms with `eval_with_callback`,
//! asks [`ticketry_chat_host::route_verdict`] what it means and lets
//! [`ChatViews::decide`](super::views::ChatViews::decide) choose the step. Only a
//! Live sample for the current selection, with no overlay open and a frame
//! placed, shows the view, and Live is reported to the page only once the view
//! is shown. A sample taken for an older selection is dropped.

use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, EventTarget, Manager, Runtime, Webview};
use ticketry_chat_host::{fetch_thread_standing, mint_pairing_token, route_verdict, RouteReport};
use tokio::sync::oneshot;

use super::control::hide_returning_keyboard;
use super::state::AgentChatState;
use super::unused_view_sweep;
use super::view_builder::thread_url;
use super::view_placement::place_view;
use super::views::{BoundRoute, ChatTabState, GuardStep};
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
        tauri::async_runtime::spawn(run_guard(app.clone()));
        tauri::async_runtime::spawn(unused_view_sweep::sweep(app.clone()));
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
    route: BoundRoute,
    counter: u64,
}

impl Target {
    async fn still_authorized<R: Runtime>(&self, app: &AppHandle<R>) -> bool {
        if let Some(remote) = &self.route.remote {
            if !crate::desktop::board_chat::still_matches(
                app,
                &self.run_id,
                &remote.authority,
                &self.route.environment_id,
                &self.thread_id,
            )
            .await
            {
                if super::control::close_current(app, &self.label, &self.run_id, self.counter) {
                    emit_state(
                        app,
                        &self.run_id,
                        self.counter,
                        ChatTabState::HostUnreachable,
                    );
                }
                return false;
            }
        }
        true
    }

    async fn endpoint<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        state: &AgentChatState,
    ) -> Option<std::sync::Arc<dyn ticketry_chat_host::ChatEndpoint>> {
        if !self.still_authorized(app).await {
            return None;
        }
        let endpoint = state.endpoint_for_bound_route(&self.route).await?;
        state
            .views()
            .is_current(&self.label, self.counter)
            .then_some(endpoint)
    }
}

fn current_target(state: &AgentChatState) -> Option<Target> {
    let views = state.views();
    let counter = views.selected()?.counter;
    let view = views.selected_view()?;
    let route = view.route.as_ref()?.clone();
    views.wants_sample(&view.label).then(|| Target {
        label: view.label.clone(),
        run_id: view.run_id.clone(),
        thread_id: view.thread_id.clone(),
        route,
        counter,
    })
}

pub(crate) async fn sample<R: Runtime>(webview: &Webview<R>) -> Option<RouteReport> {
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
    let Some(target) = current_target(&state) else {
        return;
    };
    let check_remote =
        state
            .views()
            .claim_remote_check(&target.label, target.counter, Instant::now());
    if check_remote && !target.still_authorized(app).await {
        return;
    }
    let Some(webview) = app.get_webview(&target.label) else {
        return;
    };
    let report = sample(&webview).await;
    let verdict = route_verdict(report.as_ref(), &target.route.thread_path);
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
    hide_returning_keyboard(app, &webview).await;
    match step {
        GuardStep::Show | GuardStep::Hide => {}
        GuardStep::Return => {
            let Some(endpoint) = target.endpoint(app, &state).await else {
                return;
            };
            if let Ok(url) = thread_url(endpoint.as_ref(), &target.thread_id, None) {
                let _ = webview.navigate(url);
            }
        }
        GuardStep::SignIn => {
            let webview = webview.clone();
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let state = app.state::<AgentChatState>();
                let Some(endpoint) = target.endpoint(&app, &state).await else {
                    return;
                };
                // A failed mint leaves the page on /pair; the next sample after
                // the wait tries again, then reports Sign-in failed.
                if let Ok(token) = mint_pairing_token(endpoint.as_ref()).await {
                    if !state.views().is_current(&target.label, target.counter) {
                        return;
                    }
                    if let Ok(url) = thread_url(endpoint.as_ref(), &target.thread_id, Some(&token))
                    {
                        let _ = webview.navigate(url);
                    }
                }
            });
        }
        GuardStep::CheckStanding => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let state = app.state::<AgentChatState>();
                let standing = match target.endpoint(&app, &state).await {
                    Some(endpoint) => {
                        Some(fetch_thread_standing(endpoint.as_ref(), &target.thread_id).await)
                    }
                    None => None,
                };
                let settled =
                    state
                        .views()
                        .settle_from_standing(&target.label, target.counter, standing);
                if let Some(settled) = settled {
                    emit_state(&app, &target.run_id, target.counter, settled);
                }
            });
        }
    }
}

/// Shows the view at its frame if it is still the selection and nothing
/// covers it, then reports Live: the page draws nothing over a Live chat.
pub(crate) fn show_if_current<R: Runtime>(
    app: &AppHandle<R>,
    webview: &Webview<R>,
    label: &str,
    counter: u64,
) {
    let state = app.state::<AgentChatState>();
    let run_id = {
        // Shown under the lock, so a deselect or select cannot slip in
        // between the decision and the show.
        let mut views = state.views();
        let Some(showing) = views.begin_show(label, counter) else {
            return;
        };
        let _ = place_view(app, webview, showing.frame);
        let _ = webview.show();
        if showing.take_keyboard {
            let _ = webview.set_focus();
        }
        showing.run_id
    };
    emit_state(app, &run_id, counter, ChatTabState::Live);
}
