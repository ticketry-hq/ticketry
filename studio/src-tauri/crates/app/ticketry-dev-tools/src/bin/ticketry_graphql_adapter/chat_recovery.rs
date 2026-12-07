//! Browser development: the supervised T3 chat host, its run host and its
//! watcher, started beside the other recovery runtimes, mirroring the desktop
//! wiring. A real sidecar is started only on request: `TICKETRY_ADAPTER_CHAT_HOST=1`
//! as well as `TICKETRY_T3_EXECUTABLE`. The executable alone, often inherited
//! from a desktop shell, leaves the adapter without a chat host.
//!
//! The watcher runs launch recovery on every Ready transition and tick, then
//! keeps chat runs in step with T3. Nothing here fails adapter startup: a
//! host that cannot be configured is logged and left off. The browser still
//! opens chats by link; no web view is involved.

use std::ffi::OsStr;
use std::path::Path;
use std::sync::Arc;

use ticketry_chat_host::{
    ChatHostConfig, ChatHostSupervisor, ChatRunHost, ChatWatcherRuntime, TicketRunAuthority,
};
use ticketry_graphql_schema::ComposedCommandRuntime;

/// The adapter's own opt-in for the chat host.
pub(super) const ADAPTER_CHAT_HOST: &str = "TICKETRY_ADAPTER_CHAT_HOST";

/// Whether the adapter was asked to run the chat host: the opt-in is `1`.
pub(super) fn chat_host_requested(opt_in: Option<&OsStr>) -> bool {
    opt_in == Some(OsStr::new("1"))
}

/// Reads [`ADAPTER_CHAT_HOST`] from the adapter's environment.
pub(super) fn chat_host_requested_by_environment() -> bool {
    chat_host_requested(std::env::var_os(ADAPTER_CHAT_HOST).as_deref())
}

pub(super) struct ChatRuntimes {
    supervisor: Arc<ChatHostSupervisor>,
    watcher: ChatWatcherRuntime,
}

impl ChatRuntimes {
    /// Starts the chat host when `requested` and the environment configures
    /// one. Without `ticket_authority` the host serves Conversations only and
    /// refuses ticket chats as unavailable.
    pub(super) fn start(
        composed: &ComposedCommandRuntime,
        data_directory: &Path,
        requested: bool,
        ticket_authority: Option<TicketRunAuthority>,
    ) -> Option<Self> {
        if !requested {
            if std::env::var_os("TICKETRY_T3_EXECUTABLE").is_some() {
                eprintln!("[chat-host] not started: set {ADAPTER_CHAT_HOST}=1 to run it here");
            }
            return None;
        }
        let config = match ChatHostConfig::from_environment(data_directory) {
            Ok(Some(config)) => config,
            Ok(None) => return None,
            Err(error) => {
                eprintln!("[chat-host] not started: {error}");
                return None;
            }
        };
        let slot = composed.chat_host_slot();
        if slot.host().is_some() {
            return None;
        }
        let database = composed.commands().clone();
        let supervisor = ChatHostSupervisor::start(config.with_run_store(database.clone()));
        let host = ChatRunHost::new(supervisor.clone(), database, ticket_authority);
        slot.install(host.clone());
        let watcher = ChatWatcherRuntime::start(host, supervisor.subscribe_status());
        eprintln!("[chat-host] supervisor and watcher started");
        Some(Self {
            supervisor,
            watcher,
        })
    }

    /// Stops the watcher, then supervision; the sidecar is left running.
    pub(super) async fn shutdown(self) {
        self.watcher.shutdown().await;
        self.supervisor.shutdown().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_explicit_opt_in_starts_the_chat_host() {
        assert!(chat_host_requested(Some(OsStr::new("1"))));
        for refused in [None, Some(""), Some("0"), Some("true"), Some("yes")] {
            assert!(!chat_host_requested(refused.map(OsStr::new)), "{refused:?}");
        }
    }
}
