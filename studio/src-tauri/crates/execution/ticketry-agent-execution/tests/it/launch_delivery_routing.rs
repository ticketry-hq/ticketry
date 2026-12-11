//! Ticket launch routing (D-9): the terminal side. A launch that resolves
//! Terminal stays a terminal launch even with a Ready chat host installed;
//! the chat side is `chat_delivery`.

use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use ticketry_launch::TerminalLaunchError;
use ticketry_terminal::{
    PersistedSessionName, TerminalLaunchCheckpoint, TerminalLaunchRuntime,
    TerminalRuntimeObservation, VerifiedTerminalRuntime,
};
use ticketry_work_management::{open_for_commands, record};

use super::launch_delivery::execution_legacy_fixture::{self, MODULE};
use super::launch_delivery::{count, decision, SettlingCleanupRuntime};

/// A terminal runtime whose sessions always start and then run.
#[derive(Default)]
pub(super) struct StartingRuntime {
    pub(super) running: AtomicBool,
}

#[async_trait]
impl TerminalLaunchRuntime for StartingRuntime {
    async fn observe(&self, agent_run_id: &str) -> TerminalRuntimeObservation {
        if !self.running.load(Ordering::SeqCst) {
            return TerminalRuntimeObservation::Missing;
        }
        TerminalRuntimeObservation::Running(VerifiedTerminalRuntime {
            tmux_session_name: PersistedSessionName::for_agent_run(agent_run_id)
                .unwrap()
                .into_string(),
            runtime_namespace: "routing-guard".to_owned(),
        })
    }

    async fn materialize_and_create(
        &self,
        _material: &ticketry_entities::launch_material::Model,
        _checkpoint: &dyn TerminalLaunchCheckpoint,
    ) -> Result<(), TerminalLaunchError> {
        self.running.store(true, Ordering::SeqCst);
        Ok(())
    }
}

/// A migrated store with the task's module linked to `directory`, as a
/// launch delivery needs it.
pub(super) async fn delivery_store(directory: &std::path::Path) -> sea_orm::DatabaseConnection {
    execution_legacy_fixture::provision_current(directory).await;
    ticketry_runs::adopt(directory).await.unwrap();
    ticketry_terminal::adopt_terminal_persistence(directory)
        .await
        .unwrap();
    let database = open_for_commands(&directory.join("state.db"))
        .await
        .unwrap();
    ticketry_work_management::install_workspace_tab_order_schema(&database)
        .await
        .unwrap();
    ticketry_work_management::install_module_presentation_schema(&database)
        .await
        .unwrap();
    ticketry_work_management::install_sprint_schema(&database)
        .await
        .unwrap();
    ticketry_work_management::install_sprint_rank_schema(&database)
        .await
        .unwrap();
    ticketry_workspace_runtime::install_pull_request_url_migration(&database)
        .await
        .unwrap();
    ticketry_work_management::install_module_links_schema(&database)
        .await
        .unwrap();
    ticketry_work_management::ModuleLinkStore::new(database.clone())
        .set(MODULE, directory.to_str().unwrap())
        .await
        .unwrap();
    database
}

/// The host a ticket launch resolves to: with a Ready chat host installed,
/// a stored Terminal default, or a person's Terminal choice over a Chat
/// default, opens a terminal session and never asks the chat host.
#[tokio::test]
async fn ticket_launch_routes_to_terminal_by_default_or_by_choice() {
    for (default_host, choice) in [(None, None), (Some("t3_thread"), Some("terminal"))] {
        let chat = super::chat_delivery::ChatDelivery::with(super::chat_host_fake::ready_slot()).await;
        if let Some(default_host) = default_host {
            chat.default_host(default_host).await;
        }
        assert!(chat.launch.chat_host().accepts_ticket_launches());
        let decision = ticketry_work_management::LaunchPolicyDecision {
            chat_environment_id: None,
            host: choice.map(str::to_owned),
            ..decision()
        };
        let decision = record(&chat.database, &decision).await.unwrap();

        let session = chat.deliver(&decision).await.unwrap();

        assert_eq!(session.host, ticketry_runs::RunHostKind::Terminal);
        assert_eq!(
            count(
                &chat.database,
                &format!(
                    "SELECT COUNT(*) AS count FROM agent_runs WHERE id = '{}' AND host = 'terminal'",
                    session.agent_run_id
                )
            )
            .await,
            1
        );
        assert!(chat.host.started().is_empty(), "the chat host must not be asked");
    }
}
