//! The calls a Move makes through this Mac's T3 Code: whether a chat is idle,
//! the link to the original chat, the local provider sign-in, and one Board
//! command to the other Mac. Everything else a Move does is local.

use std::path::Path;

use ticketry_chat_host::AttachedHost;
use ticketry_workspace_runtime::MoveCodeError;

use crate::desktop::{
    board_commands::{BoardCommand, BoardCommandOutcome},
    board_transport::dial_command,
};

/// Who sends one Board command, and to which enrolled Mac.
#[derive(Clone, Copy)]
pub(in crate::desktop) struct MoveRoute<'a> {
    pub(in crate::desktop) local_environment: &'a str,
    pub(in crate::desktop) data_directory: &'a Path,
    pub(in crate::desktop) local_mac: &'a str,
    pub(in crate::desktop) peer_mac: &'a str,
}

#[async_trait::async_trait]
pub(in crate::desktop) trait MoveLinks: Send + Sync {
    async fn thread_is_idle(&self, environment: &str, thread: &str) -> Result<bool, ()>;
    async fn original_chat_url(&self, environment: &str, thread: &str) -> Result<String, ()>;
    async fn provider_signed_in(&self, provider: &str) -> bool;
    async fn request(
        &self,
        route: MoveRoute<'_>,
        command: &BoardCommand,
    ) -> Result<BoardCommandOutcome, MoveCodeError>;
}

#[async_trait::async_trait]
impl MoveLinks for AttachedHost {
    async fn thread_is_idle(&self, environment: &str, thread: &str) -> Result<bool, ()> {
        self.board_thread_is_idle(environment, thread)
            .await
            .map_err(drop)
    }

    async fn original_chat_url(&self, environment: &str, thread: &str) -> Result<String, ()> {
        self.linked_board_chat_url(environment, thread)
            .await
            .map_err(drop)
    }

    async fn provider_signed_in(&self, provider: &str) -> bool {
        self.local_provider_signed_in(provider)
            .await
            .unwrap_or(false)
    }

    async fn request(
        &self,
        route: MoveRoute<'_>,
        command: &BoardCommand,
    ) -> Result<BoardCommandOutcome, MoveCodeError> {
        dial_command(
            self,
            route.local_environment,
            route.data_directory,
            route.local_mac,
            route.peer_mac,
        )
        .await
        .map_err(|_| MoveCodeError::DestinationUnreachable)?
        .request(command)
        .await
        .map_err(|_| MoveCodeError::DestinationUnreachable)
    }
}

#[cfg(test)]
tokio::task_local! {
    /// Fake T3 Code for the Move routing tests, scoped to one test task.
    pub(in crate::desktop) static FAKE_LINKS: std::sync::Arc<dyn MoveLinks>;
}

/// The links a Move uses on this Mac: its attached T3 Code, or the fake
/// installed for the current test task.
pub(in crate::desktop) enum HostLinks<'a> {
    Attached(&'a AttachedHost),
    #[cfg(test)]
    Fake(std::sync::Arc<dyn MoveLinks>),
}

pub(in crate::desktop) fn links(host: &AttachedHost) -> HostLinks<'_> {
    #[cfg(test)]
    if let Ok(fake) = FAKE_LINKS.try_with(std::sync::Arc::clone) {
        return HostLinks::Fake(fake);
    }
    HostLinks::Attached(host)
}

impl std::ops::Deref for HostLinks<'_> {
    type Target = dyn MoveLinks;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Attached(host) => *host,
            #[cfg(test)]
            Self::Fake(fake) => &**fake,
        }
    }
}
