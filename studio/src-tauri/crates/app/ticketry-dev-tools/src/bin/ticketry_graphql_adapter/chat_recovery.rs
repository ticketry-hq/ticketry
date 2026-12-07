//! Browser development: the supervised T3 chat host, its run host and its
//! watcher, started beside the other recovery runtimes when
//! `TICKETRY_T3_EXECUTABLE` is set, mirroring the desktop wiring.
//!
//! The watcher runs launch recovery on every Ready transition and tick, then
//! keeps chat runs in step with T3. Nothing here fails adapter startup: a
//! host that cannot be configured is logged and left off. The browser still
//! opens chats by link; no web view is involved.

use std::path::Path;
use std::sync::Arc;

use ticketry_chat_host::{ChatHostConfig, ChatHostSupervisor, ChatRunHost, ChatWatcherRuntime};
use ticketry_graphql_schema::ComposedCommandRuntime;

pub(super) struct ChatRuntimes {
    supervisor: Arc<ChatHostSupervisor>,
    watcher: ChatWatcherRuntime,
}

impl ChatRuntimes {
    /// Starts the chat host when the environment configures one.
    pub(super) fn start(composed: &ComposedCommandRuntime, data_directory: &Path) -> Option<Self> {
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
        let host = ChatRunHost::new(supervisor.clone(), database);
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
