//! Closes chat views nobody has selected for a while. T3's page takes about
//! 300 MB for each chat, however short, so while chats are in use the hidden
//! ones would cost more than everything else Ticketry runs.
//! [`ChatViews::take_unused`](super::views::ChatViews::take_unused) decides.

use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, Runtime};

use super::control::close_view;
use super::state::AgentChatState;

/// How long a chat view may stay unselected. Going back and forth between
/// chats stays instant; past this, a chat reloads like one beyond the view cap.
pub(super) const UNUSED_LIMIT: Duration = Duration::from_secs(60);
const SWEEP_INTERVAL: Duration = Duration::from_secs(15);

/// Runs for the rest of the launch; started with the first chat view.
pub(super) async fn sweep<R: Runtime>(app: AppHandle<R>) {
    loop {
        tokio::time::sleep(SWEEP_INTERVAL).await;
        close_unused(&app, Instant::now());
    }
}

/// Closes the views that are past the limit at `now`.
pub(super) fn close_unused<R: Runtime>(app: &AppHandle<R>, now: Instant) {
    let state = app.state::<AgentChatState>();
    let unused = state.views().take_unused(now, UNUSED_LIMIT);
    for label in &unused {
        close_view(app, &state, label);
    }
}
