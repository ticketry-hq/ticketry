//! Chat launches in the desktop: the chat host as a run host, plus recovery.
//!
//! Compiled only with the `agent-chat-dev` build switch. Once the supervisor
//! exists its [`ChatRunHost`] is installed into the composed schema's chat
//! slot, so `agent_run_create` can launch through it, and a
//! [`ChatLaunchRecovery`] settles unanswered launches and follow-ups on every
//! Ready transition and on its own tick while Ready. Startup never waits on
//! either.

use std::sync::Arc;

use sea_orm::DatabaseConnection;
use tauri::Manager;
use ticketry_chat_host::{ChatHostConfig, ChatHostSupervisor, ChatLaunchRecovery, ChatRunHost};
use ticketry_launch::ChatHostSlot;

use super::launch_runtime::DesktopLaunchRuntime;

/// The run store the supervised endpoint resolves a run's thread through.
pub(crate) fn with_run_store(
    application: &tauri::AppHandle,
    config: ChatHostConfig,
) -> ChatHostConfig {
    match application
        .state::<DesktopLaunchRuntime>()
        .composed_runtime()
    {
        Ok(composed) => config.with_run_store(composed.commands().clone()),
        Err(_) => config,
    }
}

/// Installs the chat run host into `slot` and starts its recovery. A slot that
/// already holds a host is left alone, so a second call never starts a
/// second recovery loop.
pub(crate) fn install_chat_launches(
    supervisor: &Arc<ChatHostSupervisor>,
    slot: &ChatHostSlot,
    database: DatabaseConnection,
) -> bool {
    if slot.host().is_some() {
        return false;
    }
    let host = ChatRunHost::new(supervisor.clone(), database);
    slot.install(host.clone());
    let recovery = ChatLaunchRecovery::new(host);
    let status = supervisor.subscribe_status();
    tauri::async_runtime::spawn(async move {
        let _ = recovery.spawn(status).await;
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_slot_gets_one_host_and_reports_unready_until_the_sidecar_is() {
        let data = tempfile::tempdir().unwrap();
        let config = ChatHostConfig::new("/usr/bin/false".into(), 47397, data.path()).unwrap();
        let supervisor = ChatHostSupervisor::start(config);
        let database = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
        let slot = ChatHostSlot::new();
        assert!(install_chat_launches(&supervisor, &slot, database.clone()));
        assert!(slot.host().is_some());
        assert!(!slot.is_ready());
        assert!(!install_chat_launches(&supervisor, &slot, database));
        supervisor.shutdown().await;
    }
}
