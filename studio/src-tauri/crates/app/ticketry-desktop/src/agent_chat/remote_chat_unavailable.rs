//! A remote chat that cannot be shown: which tab state the page draws for an
//! unresolved Board chat, and the selection step that hides whatever was shown
//! and, for a version mismatch, leaves the recovery task waiting on it.

use tauri::{AppHandle, Manager, Runtime};

use super::control::close_view;
use super::remote_version_recovery;
use super::route_guard::emit_state;
use super::state::AgentChatState;
use super::views::ChatTabState;
use crate::desktop::board_chat::BoardChatResolution;

/// The tab state for a Board chat that did not resolve to a view. A peer that
/// failed or could not be reached, or a route that is gone, is unreachable.
pub(super) fn unavailable_state(resolution: &BoardChatResolution) -> ChatTabState {
    match resolution {
        BoardChatResolution::VersionMismatch { external: true } => {
            ChatTabState::RemoteVersionMismatch
        }
        BoardChatResolution::VersionMismatch { external: false } => {
            ChatTabState::RemoteVersionMismatchNoExternal
        }
        BoardChatResolution::Missing
        | BoardChatResolution::Unreachable
        | BoardChatResolution::Ready(_) => ChatTabState::HostUnreachable,
    }
}

pub(super) fn has_remote_view(state: &AgentChatState, run_id: &str) -> bool {
    state
        .views()
        .view_for_run(run_id)
        .and_then(|view| view.route.as_ref())
        .is_some_and(|route| route.remote.is_some())
}

/// Reports `status` for the selection. With `recovery`, only while that
/// recovery still owns the selection. A version mismatch starts a recovery
/// that mounts this same selection once the owning Mac is compatible.
pub(super) fn show_unavailable<R: Runtime>(
    app: &AppHandle<R>,
    state: &AgentChatState,
    run_id: &str,
    selection: u64,
    status: ChatTabState,
    recovery: Option<u64>,
) {
    let mut views = state.views();
    if !views.accepts_selection(selection)
        || recovery.is_some_and(|generation| !views.recovery_matches(run_id, selection, generation))
    {
        return;
    }
    if let Some(view) = views
        .select_unavailable(selection)
        .and_then(|label| app.get_webview(&label))
    {
        let _ = view.hide();
    }
    let stale_remote = views
        .view_for_run(run_id)
        .and_then(|view| view.route.as_ref())
        .is_some_and(|route| route.remote.is_some());
    let removed = stale_remote.then(|| views.remove(run_id)).flatten();
    let generation = views.arm_recovery(run_id, selection, status);
    drop(views);
    if let Some(label) = removed {
        close_view(app, state, &label);
    }
    emit_state(app, run_id, selection, status);
    if let Some(generation) = generation {
        remote_version_recovery::start(app, run_id, selection, generation, status);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::board_chat::refused_peer;
    use ticketry_chat_host::LinkedPeerError;

    #[test]
    fn an_unreachable_or_failed_linked_peer_shows_host_unreachable() {
        for error in [
            LinkedPeerError::Unreachable,
            LinkedPeerError::EnvironmentMismatch,
            LinkedPeerError::ExchangeFailed,
            LinkedPeerError::RpcFailed,
            LinkedPeerError::AttachedHostUnavailable,
            LinkedPeerError::PairingRefused,
        ] {
            assert_eq!(
                unavailable_state(&refused_peer(error, true)),
                ChatTabState::HostUnreachable,
                "{error:?}"
            );
        }
        assert_eq!(
            unavailable_state(&BoardChatResolution::Unreachable),
            ChatTabState::HostUnreachable
        );
        assert_eq!(
            unavailable_state(&BoardChatResolution::Missing),
            ChatTabState::HostUnreachable
        );
        assert_eq!(
            unavailable_state(&refused_peer(LinkedPeerError::IncompatibleProtocol, true)),
            ChatTabState::RemoteVersionMismatch
        );
        assert_eq!(
            unavailable_state(&refused_peer(LinkedPeerError::IncompatibleProtocol, false)),
            ChatTabState::RemoteVersionMismatchNoExternal
        );
    }
}
