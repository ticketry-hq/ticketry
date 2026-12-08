//! Chat launches in the desktop: the chat host as a run host, plus its watcher.
//!
//! Compiled only with the `agent-chat` build switch. Once the supervisor
//! exists its [`ChatRunHost`] is installed into the composed schema's chat
//! slot, so `agent_run_create` can launch through it, and a
//! [`ChatWatcherRuntime`] runs launch recovery on every Ready transition and
//! tick, then keeps each chat run's lifecycle in step with T3. Startup never
//! waits on either. The host takes ticket launches only with the ticket
//! authority the caller built from the MCP runtime.

use std::sync::Arc;

use sea_orm::DatabaseConnection;
use tauri::Manager;
use ticketry_chat_host::{
    ChatHostConfig, ChatHostSupervisor, ChatRunHost, ChatWatcherRuntime, TicketRunAuthority,
};
use ticketry_launch::ChatHostSlot;

use super::launch_runtime::DesktopLaunchRuntime;

/// The run store a chat endpoint resolves a run's thread through.
pub(crate) fn run_store(application: &tauri::AppHandle) -> Option<DatabaseConnection> {
    application
        .state::<DesktopLaunchRuntime>()
        .composed_runtime()
        .ok()
        .map(|composed| composed.commands().clone())
}

/// The supervised host's config with the run store, when there is one.
pub(crate) fn with_run_store(
    application: &tauri::AppHandle,
    config: ChatHostConfig,
) -> ChatHostConfig {
    match run_store(application) {
        Some(store) => config.with_run_store(store),
        None => config,
    }
}

/// Installs the chat run host into `slot` and starts its watcher, which owns
/// recovery. A slot that already holds a host is left alone, so a second call
/// never starts a second loop.
pub(crate) fn install_chat_launches(
    supervisor: &Arc<ChatHostSupervisor>,
    slot: &ChatHostSlot,
    database: DatabaseConnection,
    ticket_authority: Option<TicketRunAuthority>,
    switch: ticketry_chat_host::SwitchPending,
) -> Option<ChatWatcherRuntime> {
    if slot.host().is_some() {
        return None;
    }
    let host = ChatRunHost::new(supervisor.clone(), database, ticket_authority);
    host.follow_switch(switch);
    slot.install(host.clone());
    let runtime = tauri::async_runtime::handle();
    let _context = runtime.inner().enter();
    Some(ChatWatcherRuntime::start(
        host,
        supervisor.subscribe_status(),
    ))
}

#[cfg(test)]
#[path = "chat_launch_runtime_tests.rs"]
mod tests;
