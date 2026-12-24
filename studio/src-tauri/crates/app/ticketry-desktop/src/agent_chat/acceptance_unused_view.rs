//! The acceptance run's last scenario: a chat left for the whole unused limit
//! is closed by the real sweep, and comes back when it is selected again with
//! what its page had saved, at the place it was left at. Unsent drafts are saved
//! in the page's store.

use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::{AppHandle, Manager, Runtime, Webview};
use tokio::sync::oneshot;

use super::acceptance_driver::{open_chat, select, wait_live, DrivenChat, Selections};
use super::acceptance_probe::{page_process, process_runs};
use super::acceptance_reading_position as reading_position;
use super::unused_view_sweep::{close_unused, UNUSED_LIMIT};
use crate::native_terminal::frames::NativeTerminalFrame;

const SAVE: &str = "localStorage.setItem('ticketry:acceptance', 'kept'); 'saved'";
const READ: &str = "localStorage.getItem('ticketry:acceptance')";
const FORGET: &str = "localStorage.removeItem('ticketry:acceptance'); 'forgotten'";
const ANSWER_LIMIT: Duration = Duration::from_secs(2);
/// Closing a native view finishes on the main thread.
const CLOSE_LIMIT: Duration = Duration::from_secs(3);
/// The page is given time to save, then its process exits.
const PAGE_END_LIMIT: Duration = Duration::from_secs(10);

/// Leaves `left` for `kept`, lets the limit pass on the sweep's clock, and
/// returns to `left`.
pub(crate) async fn unused_view<R: Runtime>(
    app: &AppHandle<R>,
    left: &DrivenChat<R>,
    kept: &DrivenChat<R>,
    frame: NativeTerminalFrame,
    selections: &mut Selections,
) -> Value {
    let saved = answer(&left.webview, SAVE).await;
    let left_at = reading_position::scroll_up(&left.webview).await;
    if let Err(error) = select(app, &kept.run_id, frame, selections).await {
        return json!({ "failed": error });
    }
    let label = left.webview.label().to_owned();
    let page = page_process(app, left.address).await;
    let unselected_at = Instant::now();
    close_unused(app, unselected_at);
    let kept_before_limit = app.get_webview(&label).is_some();
    close_unused(app, unselected_at + UNUSED_LIMIT);
    let closed = wait_closed(app, &label).await;
    let page_ended = wait_page_ended(page).await;
    let selected_stayed = app.get_webview(kept.webview.label()).is_some();

    let started = Instant::now();
    let returned = match open_chat(app, &left.run_id, frame, selections).await {
        Ok(chat) => chat,
        Err(error) => return json!({ "failed": format!("returning: {error}") }),
    };
    let live = wait_live(app, &left.run_id).await;
    let live_after_ms = started.elapsed().as_millis() as u64;
    let read = answer(&returned.webview, READ).await;
    let _ = answer(&returned.webview, FORGET).await;
    let position = reading_position::outcome(&returned.webview, left_at).await;
    json!({
        "keptBeforeLimit": kept_before_limit,
        "closed": closed,
        "pageEnded": page_ended,
        "selectedStayed": selected_stayed,
        "newView": returned.webview.label() != label,
        "sameThread": returned.thread_path == left.thread_path,
        "returnedLive": live,
        "liveAfterMs": live_after_ms,
        "readingPosition": position,
        "savedDataKept": saved.as_deref() == Some("saved") && read.as_deref() == Some("kept"),
    })
}

async fn wait_closed<R: Runtime>(app: &AppHandle<R>, label: &str) -> bool {
    let deadline = Instant::now() + CLOSE_LIMIT;
    while app.get_webview(label).is_some() {
        if Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    true
}

/// Whether the process of a closed chat's page exited. `false` when it could
/// not be named, so a page that lives on is never missed.
async fn wait_page_ended(page: Option<i32>) -> bool {
    let Some(page) = page else {
        return false;
    };
    let deadline = Instant::now() + PAGE_END_LIMIT;
    while process_runs(page) {
        if Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    true
}

/// A script's string result, or `None` when the page does not answer.
pub(super) async fn answer<R: Runtime>(webview: &Webview<R>, script: &str) -> Option<String> {
    let (sender, receiver) = oneshot::channel();
    // The callback is `Fn`; it answers once.
    let sender = std::sync::Mutex::new(Some(sender));
    webview
        .eval_with_callback(script, move |answer| {
            if let Some(sender) = sender.lock().ok().and_then(|mut sender| sender.take()) {
                let _ = sender.send(answer);
            }
        })
        .ok()?;
    let answer = tokio::time::timeout(ANSWER_LIMIT, receiver)
        .await
        .ok()?
        .ok()?;
    serde_json::from_str(&answer).ok()
}
