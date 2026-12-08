//! The routing guard: until routing arrives no product route reaches the
//! chat host, so a task launch stays a terminal launch even with a Ready
//! chat host installed.

use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use ticketry_agent_execution::execute_launch_delivery as execute;
use ticketry_launch::TerminalLaunchError;
use ticketry_terminal::{
    PersistedSessionName, TerminalCleanupService, TerminalLaunchCheckpoint, TerminalLaunchRuntime,
    TerminalLaunchService, TerminalRuntimeObservation, VerifiedTerminalRuntime,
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

/// Until routing arrives no product route reaches the chat host: a task
/// launch opens a terminal session even with a Ready chat host in the slot.
#[tokio::test]
async fn ticket_launch_stays_terminal_until_routing() {
    let directory = tempfile::tempdir().unwrap();
    let database = delivery_store(directory.path()).await;
    let decision = decision();
    record(&database, &decision).await.unwrap();
    let (slot, host) = super::chat_host_fake::ready_slot();
    assert!(slot.accepts_ticket_launches());
    let launch = TerminalLaunchService::new(
        database.clone(),
        std::sync::Arc::new(StartingRuntime::default()),
    )
    .with_chat_host(slot);
    let cleanup = TerminalCleanupService::new(
        database.clone(),
        std::sync::Arc::new(SettlingCleanupRuntime),
    );

    let session = execute(&database, &launch, &cleanup, &decision)
        .await
        .unwrap();

    assert_eq!(session.host, ticketry_runs::RunHostKind::Terminal);
    assert_eq!(
        count(
            &database,
            &format!(
                "SELECT COUNT(*) AS count FROM agent_runs WHERE id = '{}' AND host = 'terminal'",
                session.agent_run_id
            )
        )
        .await,
        1
    );
    assert!(host.started().is_empty(), "the chat host must not be asked");
}
