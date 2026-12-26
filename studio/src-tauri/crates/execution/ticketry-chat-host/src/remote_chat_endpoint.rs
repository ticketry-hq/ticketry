//! A short-lived native chat view credential bound to one linked environment.

use std::sync::Arc;

use async_trait::async_trait;
use reqwest::Url;

use crate::{
    AttachedHost, ChatEndpoint, LinkedPeerError, LinkedPeerSession, PairingError, PairingToken,
    PublicChatEndpoint, RunThread, ThreadLookupError, ThreadStanding,
    attached_auth_http::mint_bound_pairing_token,
    chat_endpoint::{CHAT_VIEW_SCOPES, sealed::EndpointBearer},
    linked_peer::verify_origin,
    remote_chat_view::{
        RemoteChatViewPreflight, preflight_remote_chat_view, valid_environment_id, valid_thread_id,
    },
    secret::BearerToken,
    snapshot_request::standing_with_bearer,
};

const LINKED_VIEW_SCOPES: [&str; 3] = [CHAT_VIEW_SCOPES[0], CHAT_VIEW_SCOPES[1], "access:write"];

impl AttachedHost {
    /// Resolve a plain browser address from this Mac’s link catalog. The
    /// destination must report the expected identity even on another version.
    pub async fn linked_board_chat_url(
        &self,
        environment_id: &str,
        thread_id: &str,
    ) -> Result<String, LinkedPeerError> {
        Ok(
            match self
                .linked_board_chat_preflight(environment_id, thread_id)
                .await?
            {
                RemoteChatViewPreflight::Compatible { thread_url, .. }
                | RemoteChatViewPreflight::VersionMismatch { thread_url } => thread_url,
            },
        )
    }

    /// The check of a linked chat that sends the destination no credential:
    /// the first address this Mac's T3 Code returned (`peerLinks.list`, an
    /// RPC call on this Mac with its own sign-in) whose public descriptor
    /// names the expected environment, and whether its protocol matches the
    /// pin. Nothing is paired with the destination, so a waiting tab may
    /// repeat it.
    pub async fn linked_board_chat_preflight(
        &self,
        environment_id: &str,
        thread_id: &str,
    ) -> Result<RemoteChatViewPreflight, LinkedPeerError> {
        for origin in self.linked_peer_origins(environment_id).await? {
            if let Ok(route) = preflight_remote_chat_view(&origin, environment_id, thread_id).await
            {
                return Ok(route);
            }
        }
        Err(LinkedPeerError::Unreachable)
    }

    /// Resolve the chat of one replicated run on an already enrolled T3 link.
    /// The native endpoint keeps its scoped bearer and mints a separate token for WebKit.
    pub async fn linked_board_chat_endpoint(
        &self,
        environment_id: &str,
        run_id: String,
        thread_id: String,
    ) -> Result<Arc<dyn ChatEndpoint>, LinkedPeerError> {
        if !valid_environment_id(environment_id) || !valid_thread_id(&thread_id) {
            return Err(LinkedPeerError::Unreadable);
        }
        let session = self
            .pair_linked_peer_scoped(environment_id, &LINKED_VIEW_SCOPES)
            .await?;
        let path = encode_chat_path(&session.origin, &session.environment_id, &thread_id)?;
        Ok(Arc::new(LinkedBoardChatEndpoint {
            session,
            run_id,
            thread_id,
            path,
        }))
    }
}

struct LinkedBoardChatEndpoint {
    session: LinkedPeerSession,
    run_id: String,
    thread_id: String,
    path: String,
}

impl std::fmt::Debug for LinkedBoardChatEndpoint {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LinkedBoardChatEndpoint")
            .finish_non_exhaustive()
    }
}

impl EndpointBearer for LinkedBoardChatEndpoint {
    fn bearer(&self) -> Option<BearerToken> {
        Some(self.session.bearer.clone())
    }
}

#[async_trait]
impl ChatEndpoint for LinkedBoardChatEndpoint {
    fn origin(&self) -> &str {
        &self.session.origin
    }

    fn environment_id(&self) -> &str {
        &self.session.environment_id
    }

    fn public_view(&self) -> PublicChatEndpoint {
        PublicChatEndpoint {
            origin: self.session.origin.clone(),
            environment_id: self.session.environment_id.clone(),
            threads: Default::default(),
        }
    }

    fn thread_path(&self, thread_id: &str) -> String {
        if thread_id == self.thread_id {
            self.path.clone()
        } else {
            "/".into()
        }
    }

    async fn thread_for_run(&self, run_id: &str) -> Result<RunThread, ThreadLookupError> {
        Ok(if run_id == self.run_id {
            RunThread::Thread(self.thread_id.clone())
        } else {
            RunThread::NoThread
        })
    }

    async fn mint_pairing_token(&self) -> Result<PairingToken, PairingError> {
        verify_origin(self.origin(), self.environment_id())
            .await
            .map_err(|_| PairingError::CouldNotStart)?;
        mint_bound_pairing_token(
            self.origin(),
            &self.session.bearer,
            "ticketry-board-chat",
            &CHAT_VIEW_SCOPES,
        )
        .await
        .map_err(|_| PairingError::CouldNotStart)
    }

    async fn thread_standing(&self, thread_id: &str) -> ThreadStanding {
        if thread_id != self.thread_id
            || verify_origin(self.origin(), self.environment_id())
                .await
                .is_err()
        {
            return ThreadStanding::Unreachable;
        }
        standing_with_bearer(
            self.origin(),
            self.session.bearer.expose_for_header(),
            thread_id,
        )
        .await
    }
}

fn encode_chat_path(
    origin: &str,
    environment_id: &str,
    thread_id: &str,
) -> Result<String, LinkedPeerError> {
    let mut url = Url::parse(origin).map_err(|_| LinkedPeerError::Unreadable)?;
    url.path_segments_mut()
        .map_err(|_| LinkedPeerError::Unreadable)?
        .clear()
        .push(environment_id)
        .push(thread_id);
    Ok(url.path().into())
}

#[cfg(test)]
#[path = "remote_chat_endpoint_tests.rs"]
mod tests;
