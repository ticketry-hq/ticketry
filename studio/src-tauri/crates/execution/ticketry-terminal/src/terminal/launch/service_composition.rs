//! Compose a launch service with its shared slots, authority, and test stops.

use std::sync::{Arc, LazyLock};

use ticketry_launch::{ChatHostSlot, InteractiveLaunchAuthority};
use ticketry_work_management::BoardWorkflowSlot;

use super::checkpoint::LaunchCheckpoints;
use super::service::TerminalLaunchService;
use super::TerminalLaunchBoundary;

/// Graph Run mutations serialize per process, not per launch service. Desktop
/// and the GraphQL adapter compose separate launch services for the GraphQL
/// press, MCP, and the reconciler; a per-instance lock let the reconciler's
/// `advance()` claim a child the press was about to launch (CODING-2916).
static GRAPH_RUN_MUTATION_LOCK: LazyLock<Arc<tokio::sync::Mutex<()>>> =
    LazyLock::new(|| Arc::new(tokio::sync::Mutex::new(())));

impl TerminalLaunchService {
    /// Shares the chat host slot, so every holder of this service reaches it.
    pub fn with_chat_host(mut self, slot: ChatHostSlot) -> Self {
        self.chat_host = slot;
        self
    }

    /// The chat host slot this service launches chat runs through.
    pub fn chat_host(&self) -> &ChatHostSlot {
        &self.chat_host
    }

    /// Shares the Board Workflow sender, so automated moves reach a Workflow
    /// chat on another Mac the same way authored moves do.
    pub fn with_board_workflow(mut self, slot: BoardWorkflowSlot) -> Self {
        self.board_workflow = slot;
        self
    }

    /// The Board Workflow sender automated state moves use.
    pub fn board_workflow(&self) -> &BoardWorkflowSlot {
        &self.board_workflow
    }

    /// Select the provider-visible user roots for a disposable launch environment.
    pub fn with_skill_search_environment(
        mut self,
        environment: ticketry_provider::SkillSearchEnvironment,
    ) -> Self {
        self.skill_search_environment = environment;
        self
    }

    /// The one process-wide Graph Run mutation lock, whichever launch service
    /// a Graph Run service was composed with.
    pub fn graph_run_mutation_lock(&self) -> Arc<tokio::sync::Mutex<()>> {
        Arc::clone(&GRAPH_RUN_MUTATION_LOCK)
    }

    /// Compose the interactive launch authority. Without it the service still
    /// serves policy-resolved launches, recovery, and module shells, but
    /// refuses every interactive agent launch.
    pub fn with_authority(mut self, authority: Arc<dyn InteractiveLaunchAuthority>) -> Self {
        self.authority = Some(authority);
        self
    }

    #[doc(hidden)]
    pub fn stopping_once_at(mut self, boundary: TerminalLaunchBoundary) -> Self {
        self.checkpoints = LaunchCheckpoints::stopping_at(boundary);
        self
    }
}
