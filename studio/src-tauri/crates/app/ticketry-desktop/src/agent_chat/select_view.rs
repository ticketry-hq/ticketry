//! Selecting a run's chat: its endpoint (this Mac's chat router, else the
//! Board chat's owning Mac), the view registry's selection, and building the
//! view. A Board chat that cannot be shown reports its tab state instead.

use tauri::{AppHandle, Manager, Runtime};
use ticketry_chat_host::{RunThread, ThreadLookupError};

use super::control::close_view;
use super::key_monitor;
use super::remote_chat_unavailable::{has_remote_view, show_unavailable, unavailable_state};
use super::route_guard::{emit_state, wake_guard};
use super::state::AgentChatState;
use super::view_builder::build_chat_view;
use super::view_ending::close_with_page;
use super::view_placement::main_native_view;
use super::views::{BoundRoute, ChatTabState, RemoteRoute};
use crate::desktop::board_chat::{self, BoardChatResolution};

/// Selects a run's chat: hides every other chat view, creates this one if
/// needed and asks the guard for a sample now. A stale selection does nothing.
pub(crate) async fn select<R: Runtime>(
    app: &AppHandle<R>,
    run_id: &str,
    selection: u64,
) -> Result<(), String> {
    select_for(app, run_id, selection, None).await
}

/// [`select`], or with `recovery` the version-mismatch recovery's own mount
/// of the same selection: it mounts nothing once the person left the tab.
pub(super) async fn select_for<R: Runtime>(
    app: &AppHandle<R>,
    run_id: &str,
    selection: u64,
    recovery: Option<u64>,
) -> Result<(), String> {
    let state = app.state::<AgentChatState>();
    if !state.supports_chat_views() {
        return Err("Chat views are not available on this Mac.".to_owned());
    }
    use ticketry_launch::RunHostError::{Unavailable, Unsupported};
    let (endpoint, remote) = match state.endpoint_for_run(run_id).await {
        Ok(endpoint) => (endpoint, None),
        Err(error @ (Unavailable | Unsupported)) => {
            let resolved = board_chat::resolve(app, run_id)
                .await
                .map_err(|error| error.to_string())?;
            match resolved {
                BoardChatResolution::Ready(remote) => (
                    remote.endpoint.clone(),
                    Some(RemoteRoute {
                        authority: remote.authority,
                        endpoint: remote.endpoint,
                    }),
                ),
                BoardChatResolution::Missing
                    if error == Unsupported && !has_remote_view(&state, run_id) =>
                {
                    return Err(error.to_string());
                }
                other => {
                    let status = unavailable_state(&other);
                    show_unavailable(app, &state, run_id, selection, status, recovery);
                    return Ok(());
                }
            }
        }
        Err(error) => return Err(error.to_string()),
    };
    let thread_id = thread_or_refusal(endpoint.thread_for_run(run_id).await)?;
    // Frames map into the main page's view: know it before a chat view exists.
    main_native_view(app).await;
    let outcome = {
        let mut views = state.views();
        if recovery.is_some_and(|generation| !views.recovery_matches(run_id, selection, generation))
        {
            return Ok(());
        }
        let Some(outcome) = views.select_bound(
            run_id,
            &thread_id,
            selection,
            BoundRoute {
                environment_id: endpoint.environment_id().to_owned(),
                origin: endpoint.origin().to_owned(),
                thread_path: endpoint.thread_path(&thread_id),
                remote,
            },
        ) else {
            return Ok(());
        };
        for label in &outcome.hide {
            if let Some(view) = app.get_webview(label) {
                let _ = view.hide();
            }
        }
        outcome
    };
    for label in &outcome.evict {
        close_view(app, &state, label);
    }
    if let Some(label) = &outcome.create {
        let store = state.data_store_identifier(endpoint.environment_id());
        match build_chat_view(app, label, endpoint.clone(), &thread_id, store).await {
            // Closed or evicted while it was being built: nothing owns it now.
            Ok(view) if state.views().view(label).is_none() => {
                let _ = close_with_page(&view);
                return Ok(());
            }
            Ok(view) => key_monitor::register_chat_view(app, &view).await,
            Err(error) => {
                state.views().remove_label(label);
                return Err(error);
            }
        }
    }
    let current = state
        .views()
        .view_for_run(run_id)
        .map_or(ChatTabState::Loading, |view| view.state);
    emit_state(app, run_id, selection, current);
    wake_guard(app);
    Ok(())
}

/// The refusal the page reads as "this chat is on the other chat server".
pub(crate) const OTHER_SERVER_REFUSAL: &str = "otherServer";

/// The run's thread, or the select refusal: a run of the other chat server is
/// refused `otherServer` (the page shows its own state); a run row that could
/// not be read is never reported as "no chat thread".
fn thread_or_refusal(answer: Result<RunThread, ThreadLookupError>) -> Result<String, String> {
    match answer {
        Ok(RunThread::Thread(thread_id)) => Ok(thread_id),
        Ok(RunThread::NoThread) => Err("this run has no chat thread".to_owned()),
        Ok(RunThread::OtherEnvironment) => Err(OTHER_SERVER_REFUSAL.to_owned()),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_a_run_of_the_other_chat_server_is_refused_other_server() {
        assert_eq!(
            thread_or_refusal(Ok(RunThread::OtherEnvironment)),
            Err("otherServer".to_owned())
        );
        assert_eq!(
            thread_or_refusal(Ok(RunThread::Thread("t-1".to_owned()))),
            Ok("t-1".to_owned())
        );
        assert_eq!(
            thread_or_refusal(Ok(RunThread::NoThread)),
            Err("this run has no chat thread".to_owned())
        );
        assert_eq!(
            thread_or_refusal(Err(ThreadLookupError)),
            Err("the run could not be read".to_owned())
        );
    }
}
