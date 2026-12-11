//! Resolve the owning T3 device of a replicated Board chat.

use std::sync::{Arc, Weak};

use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_opener::OpenerExt;
use ticketry_board_link::EstablishedPair;
use ticketry_chat_host::{ChatEndpoint, LinkedPeerError, RemoteChatViewPreflight};
use ticketry_launch::RunHostError;
use ticketry_runs::BoardChatRoute;

use super::{
    board_readiness::selected_local_host, data_directory::DesktopDataDirectoryOwnership,
    launch_runtime::DesktopLaunchRuntime,
};

#[path = "board_chat_peer.rs"]
mod peer;
use peer::LinkedChatPeer;

#[cfg(test)]
#[path = "board_chat_fixture.rs"]
pub(crate) mod fixture;

pub(crate) struct BoardChatEndpoint {
    pub(crate) endpoint: Arc<dyn ChatEndpoint>,
    pub(crate) authority: BoardChatAuthority,
}

#[derive(Clone, Debug)]
pub(crate) struct BoardChatAuthority {
    pub(crate) source_environment_id: String,
    local_mac_id: String,
    host: Weak<dyn LinkedChatPeer>,
}

impl BoardChatAuthority {
    pub(crate) fn same_session(&self, other: &Self) -> bool {
        self.source_environment_id == other.source_environment_id
            && self.local_mac_id == other.local_mac_id
            && Weak::ptr_eq(&self.host, &other.host)
    }

    #[cfg(test)]
    pub(crate) fn fixture(source_environment_id: &str) -> Self {
        Self {
            source_environment_id: source_environment_id.into(),
            local_mac_id: "fixture-board-mac".into(),
            host: Weak::<ticketry_chat_host::AttachedHost>::new(),
        }
    }
}

pub(crate) enum BoardChatResolution {
    Missing,
    Unreachable,
    VersionMismatch { external: bool },
    Ready(BoardChatEndpoint),
}

/// What a credential-free re-check of a mismatched chat found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RemoteVersionCheck {
    /// The owning Mac now speaks the pinned protocol: resolve and mount.
    Compatible,
    /// Still another protocol; the verified thread address can be opened.
    Mismatch,
    /// Nothing verified this time. The tab keeps what it shows.
    Unknown,
}

/// The resolution for a linked peer that refused the view session. Only an
/// incompatible protocol is a version mismatch; every other refusal (no
/// answer, another identity, a failed exchange) means the owning Mac cannot
/// be reached from here.
pub(crate) fn refused_peer(error: LinkedPeerError, external: bool) -> BoardChatResolution {
    match error {
        LinkedPeerError::IncompatibleProtocol => BoardChatResolution::VersionMismatch { external },
        _ => BoardChatResolution::Unreachable,
    }
}

pub(crate) async fn resolve<R: Runtime>(
    app: &AppHandle<R>,
    run_id: &str,
) -> Result<BoardChatResolution, RunHostError> {
    use BoardChatResolution::{Missing, Ready, Unreachable};

    let linked = match linked_route(app, run_id).await {
        Ok(route) => route,
        Err(RouteFailure::Missing) => return Ok(Missing),
        Err(RouteFailure::Unreachable) => return Ok(Unreachable),
        Err(RouteFailure::Storage(error)) => return Err(error),
    };
    let endpoint = match linked
        .host
        .chat_endpoint(
            &linked.route.environment_id,
            run_id.to_owned(),
            linked.route.thread_id.clone(),
        )
        .await
    {
        Ok(endpoint) => endpoint,
        Err(error) => {
            let external = error == LinkedPeerError::IncompatibleProtocol
                && linked
                    .host
                    .chat_url(&linked.route.environment_id, &linked.route.thread_id)
                    .await
                    .is_ok()
                && linked.remains_current(app, run_id).await;
            return Ok(refused_peer(error, external));
        }
    };
    // The local default or the sign-in can change while T3 resolves the peer.
    if !linked.remains_current(app, run_id).await {
        return Ok(Unreachable);
    }
    Ok(Ready(BoardChatEndpoint {
        endpoint,
        authority: linked.authority(),
    }))
}

/// Re-checks a mismatched chat's owning Mac without pairing: this Mac's own
/// T3 Code lists the link's addresses (an RPC call on this Mac, with this
/// Mac's sign-in), then the destination's public descriptor reports its
/// protocol. Nothing is paired and no credential goes to the other Mac.
pub(crate) async fn check_version<R: Runtime>(
    app: &AppHandle<R>,
    run_id: &str,
) -> RemoteVersionCheck {
    let Ok(linked) = linked_route(app, run_id).await else {
        return RemoteVersionCheck::Unknown;
    };
    let preflight = linked
        .host
        .chat_preflight(&linked.route.environment_id, &linked.route.thread_id)
        .await;
    match preflight {
        Ok(_) if !linked.remains_current(app, run_id).await => RemoteVersionCheck::Unknown,
        Ok(RemoteChatViewPreflight::Compatible { .. }) => RemoteVersionCheck::Compatible,
        Ok(RemoteChatViewPreflight::VersionMismatch { .. }) => RemoteVersionCheck::Mismatch,
        Err(_) => RemoteVersionCheck::Unknown,
    }
}

pub(crate) async fn open_external<R: Runtime>(
    app: &AppHandle<R>,
    run_id: &str,
) -> Result<(), String> {
    let linked = linked_route(app, run_id)
        .await
        .map_err(|failure| match failure {
            RouteFailure::Missing => "This run has no linked Board chat.".to_owned(),
            RouteFailure::Unreachable => {
                "Ticketry couldn’t verify the linked Board Mac.".to_owned()
            }
            RouteFailure::Storage(error) => error.to_string(),
        })?;
    let url = linked
        .host
        .chat_url(&linked.route.environment_id, &linked.route.thread_id)
        .await
        .map_err(|error| error.to_string())?;
    if !linked.remains_current(app, run_id).await {
        return Err("The linked Board chat changed. Check the chat again.".to_owned());
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|error| error.to_string())
}

pub(crate) async fn still_matches<R: Runtime>(
    app: &AppHandle<R>,
    run_id: &str,
    authority: &BoardChatAuthority,
    destination_environment: &str,
    thread_id: &str,
) -> bool {
    linked_route(app, run_id).await.ok().is_some_and(|linked| {
        linked.authority().same_session(authority)
            && linked.route.environment_id == destination_environment
            && linked.route.thread_id == thread_id
    })
}

enum RouteFailure {
    Missing,
    Unreachable,
    Storage(RunHostError),
}

struct LinkedRoute {
    host: Arc<dyn LinkedChatPeer>,
    source_environment_id: String,
    local_mac_id: String,
    route: BoardChatRoute,
}

impl LinkedRoute {
    fn authority(&self) -> BoardChatAuthority {
        BoardChatAuthority {
            source_environment_id: self.source_environment_id.clone(),
            local_mac_id: self.local_mac_id.clone(),
            host: Arc::downgrade(&self.host),
        }
    }

    async fn remains_current<R: Runtime>(&self, app: &AppHandle<R>, run_id: &str) -> bool {
        linked_route(app, run_id).await.ok().is_some_and(|current| {
            current.route == self.route && current.authority().same_session(&self.authority())
        })
    }
}

async fn linked_route<R: Runtime>(
    app: &AppHandle<R>,
    run_id: &str,
) -> Result<LinkedRoute, RouteFailure> {
    use RouteFailure::{Missing, Unreachable};
    // Tests stand in for the Board database, pair file and attached host.
    #[cfg(test)]
    if let Some(fixture) = app.try_state::<fixture::LinkedRouteFixture>() {
        return fixture.linked_route();
    }
    let launch = app.try_state::<DesktopLaunchRuntime>().ok_or(Missing)?;
    let database = launch.commands().map_err(|_| Missing)?;
    let local = ticketry_settings::local_board_actor(database)
        .await
        .map_err(storage_error)?
        .ok_or(Missing)?;
    let route = ticketry_runs::board_chat_route(database, &local.mac_id, run_id)
        .await
        .map_err(storage_error)?
        .ok_or(Missing)?;
    if ticketry_settings::has_departed(database, &local.mac_id)
        .await
        .map_err(storage_error)?
    {
        return Err(Unreachable);
    }
    let ownership = app
        .try_state::<DesktopDataDirectoryOwnership>()
        .ok_or(Unreachable)?;
    if ownership
        .guard
        .lock()
        .expect("data-directory lock poisoned")
        .is_none()
    {
        return Err(Unreachable);
    }
    let paired_environment = EstablishedPair::peer_environment(
        &ownership.data_directory,
        &local.mac_id,
        &route.owner_mac_id,
    )
    .ok()
    .flatten();
    if !matches_enrolled_environment(paired_environment.as_deref(), &route.environment_id) {
        return Err(Unreachable);
    }
    let (host, source_environment_id) = selected_local_host(app).map_err(|_| Unreachable)?;
    Ok(LinkedRoute {
        host,
        source_environment_id,
        local_mac_id: local.mac_id,
        route,
    })
}

fn matches_enrolled_environment(enrolled: Option<&str>, recorded: &str) -> bool {
    enrolled == Some(recorded)
}

fn storage_error(error: sea_orm::DbErr) -> RouteFailure {
    RouteFailure::Storage(RunHostError::Storage {
        message: error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::{matches_enrolled_environment, refused_peer, BoardChatResolution};
    use ticketry_chat_host::LinkedPeerError;

    #[test]
    fn a_failed_or_unreachable_peer_is_unreachable_and_only_a_protocol_is_a_mismatch() {
        use LinkedPeerError::{
            AttachedHostUnavailable, AttachedSignInExpired, EnvironmentMismatch, ExchangeFailed,
            FullAccessRequired, IncompatibleProtocol, NoBoardListener, PairingRefused,
            PreviewDisabled, RpcFailed, TicketFailed, TunnelFailed, TunnelPortRefused,
            TunnelTimedOut, Unreachable, Unreadable,
        };
        for error in [
            AttachedHostUnavailable,
            AttachedSignInExpired,
            RpcFailed,
            Unreadable,
            FullAccessRequired,
            PairingRefused,
            Unreachable,
            EnvironmentMismatch,
            ExchangeFailed,
            TicketFailed,
            PreviewDisabled,
            NoBoardListener,
            TunnelPortRefused,
            TunnelFailed,
            TunnelTimedOut,
        ] {
            assert!(
                matches!(refused_peer(error, true), BoardChatResolution::Unreachable),
                "{error:?}"
            );
        }
        for external in [true, false] {
            assert!(matches!(
                refused_peer(IncompatibleProtocol, external),
                BoardChatResolution::VersionMismatch { external: e } if e == external
            ));
        }
    }

    #[test]
    fn remote_chat_requires_the_recorded_device_to_match_its_board_pair() {
        assert!(matches_enrolled_environment(Some("office"), "office"));
        assert!(!matches_enrolled_environment(Some("other"), "office"));
        assert!(!matches_enrolled_environment(None, "office"));
    }
}
