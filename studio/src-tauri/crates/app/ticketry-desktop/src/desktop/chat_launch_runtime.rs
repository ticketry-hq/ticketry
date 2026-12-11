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
    ChatHostConfig, ChatHostSupervisor, ChatRunHost, ChatWatcherRuntime, EnvironmentRouter,
    TicketRunAuthority,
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

/// Register the built-in host in the shared late-bound router and supervise
/// recovery independently of every attached environment.
pub(crate) fn install_chat_launches(
    supervisor: &Arc<ChatHostSupervisor>,
    slot: &ChatHostSlot,
    router: &Arc<EnvironmentRouter>,
    database: DatabaseConnection,
    ticket_authority: Option<TicketRunAuthority>,
) -> ChatWatcherRuntime {
    let host = ChatRunHost::new(supervisor.clone(), database, ticket_authority);
    router.install_built_in(host.clone());
    if slot.host().is_none() {
        slot.install(router.clone());
    }
    let runtime = tauri::async_runtime::handle();
    let _context = runtime.inner().enter();
    ChatWatcherRuntime::start(host, supervisor.subscribe_status())
}

#[cfg(test)]
#[path = "chat_launch_runtime_tests.rs"]
mod tests;
