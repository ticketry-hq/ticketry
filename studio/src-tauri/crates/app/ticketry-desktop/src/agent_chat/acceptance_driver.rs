//! The in-app acceptance run for chat tabs (desktop-acceptance plus
//! agent-chat-dev builds only).
//!
//! WebDriver cannot reach a window that holds a second web view, so the desktop
//! harness launches the acceptance build with `TICKETRY_AGENT_CHAT_ACCEPTANCE`
//! set to a report path. Once the main page has loaded, this module drives two
//! chats through the same functions the commands call, measures what AppKit
//! really shows, writes one JSON report and quits. The harness
//! (`studio/scripts/desktop-agent-chat-acceptance.mjs`) asserts on the report.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::{AppHandle, Manager, Runtime, Webview};

use super::acceptance_probe::view_address;
use super::acceptance_scenarios as scenarios;
use super::control;
use super::state::AgentChatState;
use super::views::ChatTabState;
use crate::desktop::main_webview::MAIN_WEBVIEW_LABEL;
use crate::native_terminal::frames::NativeTerminalFrame;

const REPORT_VARIABLE: &str = "TICKETRY_AGENT_CHAT_ACCEPTANCE";
const LIVE_LIMIT: Duration = Duration::from_secs(20);
/// Room above the chat for Ticketry's own header and tab strip.
const TOP_INSET: f64 = 80.0;

static STARTED: AtomicBool = AtomicBool::new(false);

/// One chat the run drives: its run id, view label, native address and thread path.
pub(crate) struct DrivenChat<R: Runtime> {
    pub(crate) run_id: String,
    pub(crate) webview: Webview<R>,
    pub(crate) address: usize,
    pub(crate) thread_path: String,
}

/// The selection counter the run owns, as the page would.
#[derive(Default)]
pub(crate) struct Selections(u64);

impl Selections {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 += 1;
        self.0
    }
}

/// Starts the run once if the harness asked for it; ordinary launches return at once.
pub(crate) fn run_agent_chat_acceptance_if_requested<R: Runtime>(app: &AppHandle<R>) {
    let Some(report_path) = std::env::var_os(REPORT_VARIABLE).map(PathBuf::from) else {
        return;
    };
    if !report_path.is_absolute() || STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let report = drive(&app).await;
        let text = serde_json::to_string_pretty(&report).unwrap_or_default();
        if let Err(error) = std::fs::write(&report_path, text) {
            eprintln!("[agent-chat] acceptance report not written: {error}");
        }
        app.exit(0);
    });
}

async fn drive<R: Runtime>(app: &AppHandle<R>) -> Value {
    // The supervised host has no development run map; its runs come from the
    // database once runs carry their T3 thread (a later slice).
    if app.state::<AgentChatState>().uses_supervised_host() {
        return json!({ "skipped": "the Phase 1 driver runs on the development endpoint only" });
    }
    let Some(endpoint) = app.state::<AgentChatState>().endpoint() else {
        return json!({ "skipped": "no development endpoint (TICKETRY_AGENT_CHAT_DEV)" });
    };
    let runs: Vec<String> = endpoint.public_view().threads.into_keys().take(2).collect();
    if runs.len() < 2 {
        return json!({ "skipped": "the development endpoint names fewer than two runs" });
    }
    let Some(frame) = chat_frame(app) else {
        return json!({ "skipped": "the main window has no usable size" });
    };
    let mut selections = Selections::default();
    let mut chats = Vec::new();
    let mut first_live = serde_json::Map::new();
    for run_id in &runs {
        let started = Instant::now();
        match open_chat(app, run_id, frame, &mut selections).await {
            Ok(chat) => {
                let live = wait_live(app, run_id).await;
                first_live.insert(
                    run_id.clone(),
                    json!({ "live": live, "ms": started.elapsed().as_millis() as u64 }),
                );
                chats.push(chat);
            }
            Err(error) => return json!({ "failed": format!("opening {run_id}: {error}") }),
        }
    }
    let webviews_before = app.webviews().len();
    let report = json!({
        "runs": runs,
        "firstLive": first_live,
        "switching": scenarios::switching(app, &chats, frame, &mut selections).await,
        "overlay": scenarios::overlay(app, &chats[0], frame, &mut selections).await,
        "chords": scenarios::chords(app, &chats, frame, &mut selections).await,
        "drift": scenarios::drift(app, &chats[0], frame, &mut selections).await,
        "newWindow": scenarios::new_window(app, &chats[0], webviews_before).await,
    });
    for chat in &chats {
        control::close(app, &chat.run_id);
    }
    report
}

/// The rectangle the chat tab body would have: the main page below a header.
fn chat_frame<R: Runtime>(app: &AppHandle<R>) -> Option<NativeTerminalFrame> {
    let main = app.get_webview(MAIN_WEBVIEW_LABEL)?;
    let scale = main.window().scale_factor().ok()?;
    let size = main.size().ok()?.to_logical::<f64>(scale);
    (size.height > TOP_INSET + 100.0).then_some(NativeTerminalFrame {
        x: 0.0,
        y: TOP_INSET,
        width: size.width,
        height: size.height - TOP_INSET,
        viewport_width: size.width,
        viewport_height: size.height,
    })
}

async fn open_chat<R: Runtime>(
    app: &AppHandle<R>,
    run_id: &str,
    frame: NativeTerminalFrame,
    selections: &mut Selections,
) -> Result<DrivenChat<R>, String> {
    select(app, run_id, frame, selections).await?;
    let state = app.state::<AgentChatState>();
    let (label, thread_id) = state
        .views()
        .view_for_run(run_id)
        .map(|view| (view.label.clone(), view.thread_id.clone()))
        .ok_or("no view after select")?;
    let webview = app.get_webview(&label).ok_or("view not in the window")?;
    let address = view_address(&webview).await.ok_or("no native view")?;
    let thread_path = state
        .endpoint()
        .map(|endpoint| endpoint.thread_path(&thread_id))
        .ok_or("no endpoint")?;
    Ok(DrivenChat {
        run_id: run_id.to_owned(),
        webview,
        address,
        thread_path,
    })
}

/// Selects a run and places its view, as the page does on a tab switch.
pub(crate) async fn select<R: Runtime>(
    app: &AppHandle<R>,
    run_id: &str,
    frame: NativeTerminalFrame,
    selections: &mut Selections,
) -> Result<u64, String> {
    let selection = selections.next();
    control::select(app, run_id, selection).await?;
    control::place(app, run_id, frame)?;
    Ok(selection)
}

/// Waits until the run's view is Live and shown; `false` on timeout.
pub(crate) async fn wait_live<R: Runtime>(app: &AppHandle<R>, run_id: &str) -> bool {
    let deadline = Instant::now() + LIVE_LIMIT;
    while Instant::now() < deadline {
        let live = app
            .state::<AgentChatState>()
            .views()
            .view_for_run(run_id)
            .is_some_and(|view| view.state == ChatTabState::Live && view.shown);
        if live {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}
