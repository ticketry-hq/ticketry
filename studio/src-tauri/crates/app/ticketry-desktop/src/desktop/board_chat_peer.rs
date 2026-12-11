//! The three linked T3 Code calls a Board chat makes, as one seam: this Mac's
//! attached host in the app, a fake linked peer in the desktop tests.

use std::sync::Arc;

use async_trait::async_trait;
use ticketry_chat_host::{AttachedHost, ChatEndpoint, LinkedPeerError, RemoteChatViewPreflight};

#[async_trait]
pub(crate) trait LinkedChatPeer: Send + Sync {
    /// Pairs a view session with the owning Mac (credentialed).
    async fn chat_endpoint(
        &self,
        environment_id: &str,
        run_id: String,
        thread_id: String,
    ) -> Result<Arc<dyn ChatEndpoint>, LinkedPeerError>;

    /// The verified, credential-free browser address of the thread.
    async fn chat_url(
        &self,
        environment_id: &str,
        thread_id: &str,
    ) -> Result<String, LinkedPeerError>;

    /// Reads the owning Mac's public descriptor. Sends no credential to it.
    async fn chat_preflight(
        &self,
        environment_id: &str,
        thread_id: &str,
    ) -> Result<RemoteChatViewPreflight, LinkedPeerError>;
}

#[async_trait]
impl LinkedChatPeer for AttachedHost {
    async fn chat_endpoint(
        &self,
        environment_id: &str,
        run_id: String,
        thread_id: String,
    ) -> Result<Arc<dyn ChatEndpoint>, LinkedPeerError> {
        self.linked_board_chat_endpoint(environment_id, run_id, thread_id)
            .await
    }

    async fn chat_url(
        &self,
        environment_id: &str,
        thread_id: &str,
    ) -> Result<String, LinkedPeerError> {
        self.linked_board_chat_url(environment_id, thread_id).await
    }

    async fn chat_preflight(
        &self,
        environment_id: &str,
        thread_id: &str,
    ) -> Result<RemoteChatViewPreflight, LinkedPeerError> {
        self.linked_board_chat_preflight(environment_id, thread_id)
            .await
    }
}
