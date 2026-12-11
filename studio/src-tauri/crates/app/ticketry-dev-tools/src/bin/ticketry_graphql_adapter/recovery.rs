use std::{future::Future, path::Path, sync::Arc, time::Duration};

use super::chat_recovery::ChatRuntimes;
use ticketry_agent_execution::{
    ExecutionReconciliationConfig, ExecutionReconciliationRuntime, ExecutionReconciliationService,
};
use ticketry_chat_host::TicketRunAuthority;
use ticketry_graphql_schema::ComposedCommandRuntime;
use ticketry_runs::{HookSpool, HookSpoolRuntime, RunsServices};
use ticketry_terminal::{
    ProductionTerminalLifecycleWork, TerminalLaunchService, TerminalLifecycleConfig,
    TerminalLifecycleRuntime, TerminalReconciliationService, TmuxCleanupRuntime,
};

pub(super) struct RecoveryRuntimes {
    execution: ExecutionReconciliationRuntime,
    hooks: HookSpoolRuntime,
    terminal: Arc<TerminalLifecycleRuntime>,
    chat: Option<ChatRuntimes>,
}

impl RecoveryRuntimes {
    /// Starts the recovery runtimes; the chat host only when `chat_host` is
    /// requested (see `chat_recovery`).
    pub(super) async fn start(
        composed: &ComposedCommandRuntime,
        data_directory: &Path,
        chat_host: bool,
        ticket_authority: Option<TicketRunAuthority>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::start_with(composed, data_directory, || async move {
            ChatRuntimes::start(composed, data_directory, chat_host, ticket_authority)
        })
        .await
    }

    /// [`Self::start`] with the chat step supplied. The chat host is
    /// installed before the execution reconciler starts, so its startup
    /// pass resolves recorded ticket decisions against the filled slot.
    async fn start_with<F, Fut>(
        composed: &ComposedCommandRuntime,
        data_directory: &Path,
        start_chat: F,
    ) -> Result<Self, Box<dyn std::error::Error>>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Option<ChatRuntimes>>,
    {
        let database = composed.commands().clone();
        let spool = HookSpool::new(
            ticketry_runs::ensure_hook_spool_directory(data_directory)?,
            RunsServices::new(database.clone()).lifecycle().clone(),
            ticketry_runs::DEFAULT_BATCH_SIZE,
        )?;
        let terminal = Arc::new(
            TerminalLifecycleRuntime::start(
                Arc::new(ProductionTerminalLifecycleWork::new(
                    database.clone(),
                    spool.clone(),
                    TerminalReconciliationService::new(
                        database.clone(),
                        Arc::new(composed.terminal_runtime().clone()),
                        Arc::new(TmuxCleanupRuntime::default()),
                    ),
                    composed.viewer_ownership().clone(),
                )),
                TerminalLifecycleConfig::default(),
            )
            .await?,
        );
        let chat = start_chat().await;
        let execution = match ExecutionReconciliationRuntime::start(
            ExecutionReconciliationService::new(
                database.clone(),
                ticketry_work_management::LaunchPolicyResolver::new(database.clone()),
                TerminalLaunchService::new(
                    database.clone(),
                    Arc::new(composed.terminal_runtime().clone()),
                )
                .with_authority(Arc::new(ticketry_launch::LaunchAuthorityService::new(
                    database,
                )))
                // Recorded ticket decisions resolve their host here too, so
                // the reconciler must see the chat host recovery installs.
                .with_chat_host(composed.chat_host_slot())
                // Pipeline success moves use the shared Board Workflow sender.
                .with_board_workflow(composed.board_workflow_slot()),
            ),
            Arc::clone(&terminal),
            ExecutionReconciliationConfig::default(),
        )
        .await
        {
            Ok(execution) => execution,
            Err(error) => {
                stop_chat(chat).await;
                stop_terminal(&terminal).await;
                return Err(error.into());
            }
        };
        let hooks = match spool.start(Duration::from_secs(1)).await {
            Ok((_, hooks)) => hooks,
            Err(error) => {
                stop_chat(chat).await;
                execution.shutdown().await;
                stop_terminal(&terminal).await;
                return Err(error.into());
            }
        };
        Ok(Self {
            execution,
            hooks,
            terminal,
            chat,
        })
    }

    /// Whether the chat host and its watcher run in this adapter.
    pub(super) fn runs_chat(&self) -> bool {
        self.chat.is_some()
    }

    pub(super) async fn shutdown(self) {
        stop_chat(self.chat).await;
        self.execution.shutdown().await;
        self.hooks.shutdown().await;
        stop_terminal(&self.terminal).await;
    }
}

async fn stop_chat(chat: Option<ChatRuntimes>) {
    if let Some(chat) = chat {
        chat.shutdown().await;
    }
}

async fn stop_terminal(terminal: &TerminalLifecycleRuntime) {
    if let Err(error) = terminal.shutdown().await {
        eprintln!("Ticketry browser terminal recovery shutdown failed: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ticketry_agent_execution::{GraphAccess, GraphRunRequest, GraphRunService};

    #[tokio::test]
    async fn browser_recovery_opens_graph_run_mutations_and_closes_them_on_shutdown() {
        let directory = tempfile::tempdir().unwrap();
        let previous_socket = std::env::var_os("MUXED_TMUX_SOCKET");
        std::env::set_var(
            "MUXED_TMUX_SOCKET",
            format!("ticketry-recovery-test-{}", uuid::Uuid::new_v4().simple()),
        );
        ticketry_installation::provision(directory.path())
            .await
            .unwrap();
        let api = tauri_graphql::TransportApiImpl::new();
        let adopted = ticketry_graphql_schema::adopt_worktracker_and_install(
            &directory.path().join("rust-core.sqlite3"),
            directory.path(),
            &api,
            ticketry_graphql_schema::InstallationOwnership::Owned,
        )
        .await
        .unwrap();
        let database = adopted.runtime.commands().clone();
        let service = GraphRunService::production(
            database.clone(),
            ticketry_work_management::LaunchPolicyResolver::new(database.clone()),
            TerminalLaunchService::new(
                database,
                Arc::new(adopted.runtime.terminal_runtime().clone()),
            ),
        );
        let request = GraphRunRequest {
            root_id: "missing-root".into(),
            access: GraphAccess::project("missing-project"),
            mode: None,
            provider_override: None,
        };
        assert_eq!(
            service
                .create(request.clone())
                .await
                .unwrap_err()
                .code_str(),
            "execution_reconciliation_unavailable"
        );
        // The chat step runs while graph mutations are still closed: the
        // execution reconciler has not started, so its startup pass will see
        // whatever chat host this step installs.
        let at_chat_step = Arc::new(std::sync::Mutex::new(None));
        let recovery = RecoveryRuntimes::start_with(&adopted.runtime, directory.path(), || {
            let (service, request, seen) = (&service, request.clone(), at_chat_step.clone());
            let runtime = &adopted.runtime;
            let data_directory = directory.path();
            async move {
                let code = service
                    .create(request)
                    .await
                    .unwrap_err()
                    .code_str()
                    .to_owned();
                *seen.lock().unwrap() = Some(code);
                ChatRuntimes::start(runtime, data_directory, false, None)
            }
        })
        .await
        .unwrap();
        assert_eq!(
            at_chat_step.lock().unwrap().as_deref(),
            Some("execution_reconciliation_unavailable")
        );
        assert!(
            !recovery.runs_chat(),
            "no chat runtimes unless requested, whatever the environment holds"
        );
        assert!(adopted.runtime.chat_host_slot().host().is_none());
        assert_eq!(
            service
                .create(request.clone())
                .await
                .unwrap_err()
                .code_str(),
            "task_not_found"
        );
        recovery.shutdown().await;
        assert_eq!(
            service.create(request).await.unwrap_err().code_str(),
            "execution_reconciliation_unavailable"
        );
        match previous_socket {
            Some(socket) => std::env::set_var("MUXED_TMUX_SOCKET", socket),
            None => std::env::remove_var("MUXED_TMUX_SOCKET"),
        }
    }
}
