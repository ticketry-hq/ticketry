#![deny(private_bounds, private_interfaces)]

//! The in-process MCP tool listener: how a coding agent talks to Ticketry.
//!
//! An agent running inside a terminal reaches the product through one Unix
//! socket in the data directory, `mcp.sock`, that this crate serves as
//! newline-delimited JSON-RPC. [`McpRuntime`] binds it under the data
//! directory's ownership lease, and every connection opens with a private
//! authentication envelope naming the run it speaks for. [`RunAuthority`] —
//! minted where the run itself lives — resolves that credential on every tool
//! call into a [`RunPrincipal`]: which run is calling, for which work item,
//! and how far its scope reaches.
//!
//! What the listener exposes is composition, not model code. Each capability
//! module declares its tools once — typed parameters, a handler and a
//! description — and the tool surface composes them into the one published
//! list that discovery, run grants and the provider-mutation registry all
//! read. Handlers turn one call into
//! work-management commands, graph runs, terminal launches or run
//! termination, and projection renders the answer back as the agent's own
//! vocabulary. Nothing here owns a table; it sits above the slices it
//! dispatches into, which is why the schema is assembled out of this crate
//! rather than underneath it.

mod attachment_tools;
mod codex_thread_rename;
mod connection_handshake;
mod connection_serving;
mod connectivity_tools;
mod dependency_tools;
mod edition_arguments;
mod launch_tools;
mod operation_registry;
mod pipeline_tools;
mod projection;
mod public_id;
mod read_tools;
mod run_termination;
mod scope;
mod service;
mod socket_path;
mod sprint_tools;
mod termination_eligibility;
#[cfg(any(test, feature = "test-support"))]
mod test_support;
mod tool_surface;
mod work_facts;
mod work_item_sprint_tools;
mod work_item_tools;
mod workflow_policy_tools;

use std::path::PathBuf;

use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use ticketry_data_directory::DataDirectoryGuard;
use ticketry_work_management::{open_for_commands, AttachmentStorage};

use service::WorktrackerMcpService;
pub use socket_path::{mcp_socket_path, MCP_SOCKET_FILE_NAME};
pub use ticketry_runs::{RunAuthority, RunPrincipal};
pub use tool_surface::allowed_provider_operations;

// `test_support` is intentionally not a public module. Its fixture helpers
// are part of the explicit test-support facade so integration consumers can
// opt into them without exposing the MCP implementation tree.
#[cfg(any(test, feature = "test-support"))]
pub use test_support::{SocketClient, PROJECT};

#[derive(Clone, Debug)]
pub struct McpConfiguration {
    pub database_path: PathBuf,
    pub media_root: PathBuf,
}

impl McpConfiguration {
    fn data_directory(&self) -> PathBuf {
        self.database_path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .to_path_buf()
    }
}

pub struct McpRuntime {
    socket_path: PathBuf,
    cancellation: CancellationToken,
    task: JoinHandle<()>,
    authority: RunAuthority,
}

#[derive(Debug, Eq, PartialEq)]
pub enum McpStartupError {
    /// Another process still answers on the socket path.
    SocketInUse {
        diagnostic: String,
    },
    Other {
        diagnostic: String,
    },
}

impl McpStartupError {
    fn other(diagnostic: impl Into<String>) -> Self {
        Self::Other {
            diagnostic: diagnostic.into(),
        }
    }

    pub fn is_socket_in_use(&self) -> bool {
        matches!(self, Self::SocketInUse { .. })
    }

    pub fn diagnostic(&self) -> &str {
        match self {
            Self::SocketInUse { diagnostic } | Self::Other { diagnostic } => diagnostic,
        }
    }
}

impl std::fmt::Display for McpStartupError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.diagnostic())
    }
}

impl std::error::Error for McpStartupError {}

impl McpRuntime {
    /// Bind the data-directory socket. The caller proves it owns the data
    /// directory by lending its lease; the socket path is never inspected,
    /// reclaimed, or bound without one.
    pub async fn start(
        configuration: McpConfiguration,
        ownership: &DataDirectoryGuard,
    ) -> Result<Self, McpStartupError> {
        Self::start_with_services(
            configuration,
            ownership,
            std::sync::Arc::new(ticketry_terminal::TmuxCleanupRuntime),
            None,
            None,
            Default::default(),
        )
        .await
    }

    /// Starts the listener with the services desktop startup already owns: the
    /// terminal launch service and the one resident Codex thread capability the
    /// GraphQL title resolver reads through. MCP never starts a second
    /// app-server, so the capability is lent, never built here.
    pub async fn start_with_terminal_launch(
        configuration: McpConfiguration,
        ownership: &DataDirectoryGuard,
        terminal_launch: ticketry_terminal::TerminalLaunchService,
        codex_titles: Option<ticketry_terminal::InstantRunTicketTitleService>,
    ) -> Result<Self, McpStartupError> {
        Self::start_with_board_workflow(
            configuration,
            ownership,
            terminal_launch,
            codex_titles,
            Default::default(),
        )
        .await
    }

    /// Start MCP with the same Board Workflow sender as the authored schema.
    pub async fn start_with_board_workflow(
        configuration: McpConfiguration,
        ownership: &DataDirectoryGuard,
        terminal_launch: ticketry_terminal::TerminalLaunchService,
        codex_titles: Option<ticketry_terminal::InstantRunTicketTitleService>,
        board_workflow: ticketry_work_management::BoardWorkflowSlot,
    ) -> Result<Self, McpStartupError> {
        Self::start_with_services(
            configuration,
            ownership,
            std::sync::Arc::new(ticketry_terminal::TmuxCleanupRuntime),
            Some(terminal_launch),
            codex_titles,
            board_workflow,
        )
        .await
    }

    /// Starts the listener with both a caller-supplied terminal launch service
    /// and a caller-supplied cleanup runtime. `mcp_acceptance` needs the
    /// runtime seam; the kill-failure acceptance test needs both at once.
    #[cfg(any(test, feature = "test-support"))]
    pub async fn start_for_test_with_terminal_launch(
        configuration: McpConfiguration,
        ownership: &DataDirectoryGuard,
        cleanup_runtime: std::sync::Arc<dyn ticketry_terminal::TerminalCleanupRuntime>,
        terminal_launch: ticketry_terminal::TerminalLaunchService,
    ) -> Result<Self, McpStartupError> {
        Self::start_with_services(
            configuration,
            ownership,
            cleanup_runtime,
            Some(terminal_launch),
            None,
            Default::default(),
        )
        .await
    }

    /// Starts the listener against a caller-supplied terminal cleanup runtime.
    /// The root package's `mcp_acceptance` integration binary needs this seam,
    /// so it ships behind `test-support` as well as this crate's own tests.
    #[cfg(any(test, feature = "test-support"))]
    pub async fn start_for_test(
        configuration: McpConfiguration,
        ownership: &DataDirectoryGuard,
        cleanup_runtime: std::sync::Arc<dyn ticketry_terminal::TerminalCleanupRuntime>,
    ) -> Result<Self, McpStartupError> {
        Self::start_with_services(
            configuration,
            ownership,
            cleanup_runtime,
            None,
            None,
            Default::default(),
        )
        .await
    }

    /// Starts the listener against a scripted Codex thread capability, so the
    /// rename acceptance test exercises the real tool surface, handshake,
    /// authorization, and dispatch without a live Codex.
    #[cfg(any(test, feature = "test-support"))]
    pub async fn start_for_test_with_codex_titles(
        configuration: McpConfiguration,
        ownership: &DataDirectoryGuard,
        cleanup_runtime: std::sync::Arc<dyn ticketry_terminal::TerminalCleanupRuntime>,
        codex_titles: ticketry_terminal::InstantRunTicketTitleService,
    ) -> Result<Self, McpStartupError> {
        Self::start_with_services(
            configuration,
            ownership,
            cleanup_runtime,
            None,
            Some(codex_titles),
            Default::default(),
        )
        .await
    }

    async fn start_with_services(
        configuration: McpConfiguration,
        ownership: &DataDirectoryGuard,
        cleanup_runtime: std::sync::Arc<dyn ticketry_terminal::TerminalCleanupRuntime>,
        terminal_launch: Option<ticketry_terminal::TerminalLaunchService>,
        codex_titles: Option<ticketry_terminal::InstantRunTicketTitleService>,
        board_workflow: ticketry_work_management::BoardWorkflowSlot,
    ) -> Result<Self, McpStartupError> {
        let data_directory = configuration.data_directory();
        let owned_directory = ownership
            .lock_path()
            .parent()
            .ok_or_else(|| McpStartupError::other("data-directory ownership has no directory"))?;
        let canonical = |path: &std::path::Path| {
            path.canonicalize().map_err(|error| {
                McpStartupError::other(format!(
                    "could not verify MCP data-directory ownership for {}: {error}",
                    path.display()
                ))
            })
        };
        if canonical(&data_directory)? != canonical(owned_directory)? {
            return Err(McpStartupError::other(
                "MCP startup requires ownership of the selected data directory",
            ));
        }
        let surface = verify_surface().map_err(McpStartupError::other)?;
        let database = open_for_commands(&configuration.database_path)
            .await
            .map_err(|error| {
                McpStartupError::other(format!(
                    "could not open WorkTracker commands for MCP: {error}"
                ))
            })?;
        let authority = RunAuthority::persistent(database.clone(), &data_directory)
            .map_err(McpStartupError::other)?;
        let socket_path = mcp_socket_path(&data_directory);
        let (listener, bound) = socket_path::bind(&socket_path).await?;
        let launch_policy = ticketry_work_management::LaunchPolicyResolver::new(database.clone());
        let graph_runs = terminal_launch.clone().map(|terminal_launch| {
            ticketry_agent_execution::GraphRunService::production(
                database.clone(),
                launch_policy.clone(),
                terminal_launch,
            )
        });
        let service = WorktrackerMcpService::new(
            database.clone(),
            AttachmentStorage::new(configuration.media_root),
            authority.clone(),
            launch_policy,
            graph_runs,
            ticketry_terminal::TerminalCleanupService::new(database.clone(), cleanup_runtime),
            terminal_launch,
            codex_titles,
            board_workflow,
            data_directory,
            surface,
        );
        let cancellation = CancellationToken::new();
        let task = tokio::spawn(connection_serving::serve(
            listener,
            socket_path.clone(),
            bound,
            service,
            authority.clone(),
            database,
            cancellation.clone(),
        ));
        Ok(Self {
            socket_path,
            cancellation,
            task,
            authority,
        })
    }

    pub fn socket_path(&self) -> &std::path::Path {
        &self.socket_path
    }

    pub fn is_running(&self) -> bool {
        !self.task.is_finished()
    }

    pub fn authority(&self) -> RunAuthority {
        self.authority.clone()
    }

    /// Mints a run credential without a live authorizer. Needed by the root
    /// package's `mcp_acceptance` integration binary as well as this crate's
    /// own tests, so it ships behind `test-support`.
    #[cfg(any(test, feature = "test-support"))]
    pub async fn grant_for_test(
        &self,
        agent_run_id: &str,
        token: &str,
        allowed_tools: impl IntoIterator<Item = String>,
        expired: bool,
    ) -> Result<String, ticketry_runs::AuthorizationFailure> {
        self.authority
            .grant_for_test(agent_run_id, token, allowed_tools, expired)
            .await
    }

    /// Stop accepting, end every connection, and remove the socket this
    /// runtime created. Returns once the listener task has settled, so the
    /// caller may release data-directory ownership afterwards.
    pub async fn shutdown(mut self) {
        self.cancellation.cancel();
        let _ = (&mut self.task).await;
    }
}

/// Compose the one tool surface; duplicate names or an unrecorded provider
/// mutation fail startup before the socket binds.
fn verify_surface() -> Result<tool_surface::ToolSurface, String> {
    let surface = tool_surface::ToolSurface::build()?;
    operation_registry::assert_complete(surface.tools())?;
    Ok(surface)
}

impl Drop for McpRuntime {
    fn drop(&mut self) {
        self.cancellation.cancel();
        self.task.abort();
    }
}

#[cfg(test)]
mod edition_tests;
#[cfg(test)]
mod tests;
