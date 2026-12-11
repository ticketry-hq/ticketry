//! The command-side handles composition builds once and callers reuse.
//!
//! Opening `work_management::open_for_commands` again hands back a second
//! SeaORM pool and re-runs the transition-occurrence and launch-policy DDL,
//! each statement taking an exclusive write lock on `state.db`. Composition
//! therefore publishes what it built instead of letting later callers rebuild
//! it.

use sea_orm::DatabaseConnection;

use ticketry_documents::DocumentWatchSupervisor;
use ticketry_documents::DocumentsService;

/// The handles a completed one-writer handoff leaves for the desktop shell.
pub struct AdoptedWorktracker {
    pub runtime: ComposedCommandRuntime,
}

/// What composing the WorktTracker schema produced, beyond the endpoint it
/// installed. The Documents boundary and its watcher supervisor are handed back
/// rather than rebuilt, because a second Documents service would publish facts
/// through a second outbox handle and a second supervisor would run a second
/// watcher for every active run.
pub struct ComposedWorktracker {
    pub commands: DatabaseConnection,
    pub documents: DocumentsService,
    /// Absent when the Documents capability could not be composed at all; a
    /// registry refresh still works, only live discovery is missing.
    pub document_watch: Option<DocumentWatchSupervisor>,
    pub(crate) worktree_operations: Option<ticketry_workspace_runtime::WorktreeOperations>,
    /// Whether every startup Workspace Operation reconciliation pass finished.
    /// Deliberately not "the backlog is empty": an ambiguous document or
    /// repository is meant to stay deferred without disabling unrelated ones.
    pub workspace_reconciled: bool,
    pub viewer_ownership: ticketry_terminal::ViewerOwnershipService,
    pub terminal_runtime: ticketry_terminal::InteractiveTerminalLaunchRuntime,
    pub output_activity: ticketry_terminal::TerminalOutputActivityService,
    /// The one resident Codex app-server allocation. Codex discovery is
    /// delayed, so the handle exists from startup and only reports the
    /// capability unavailable until Codex is found.
    pub instant_run_ticket_titles: ticketry_terminal::InstantRunTicketTitleService,
    /// The chat host slot the schema's `agent_run_create` launches through.
    /// Empty until the desktop or the development adapter installs a host.
    pub chat_host_slot: ticketry_launch::ChatHostSlot,
    pub(crate) board_workflow: ticketry_work_management::BoardWorkflowSlot,
}

impl ComposedWorktracker {
    /// The same slot the schema reads; installing a host here makes it live.
    pub fn chat_host_slot(&self) -> ticketry_launch::ChatHostSlot {
        self.chat_host_slot.clone()
    }
}

/// The live command connection and workspace services held by the installed
/// GraphQL schema.
#[derive(Clone)]
pub struct ComposedCommandRuntime {
    commands: DatabaseConnection,
    documents: DocumentsService,
    document_watch: Option<DocumentWatchSupervisor>,
    worktree_operations: Option<ticketry_workspace_runtime::WorktreeOperations>,
    workspace_reconciled: bool,
    viewer_ownership: ticketry_terminal::ViewerOwnershipService,
    terminal_runtime: ticketry_terminal::InteractiveTerminalLaunchRuntime,
    output_activity: ticketry_terminal::TerminalOutputActivityService,
    instant_run_ticket_titles: ticketry_terminal::InstantRunTicketTitleService,
    chat_host_slot: ticketry_launch::ChatHostSlot,
    board_workflow: ticketry_work_management::BoardWorkflowSlot,
}

impl ComposedCommandRuntime {
    pub fn new(composed: ComposedWorktracker) -> Self {
        Self {
            commands: composed.commands,
            documents: composed.documents,
            document_watch: composed.document_watch,
            worktree_operations: composed.worktree_operations,
            workspace_reconciled: composed.workspace_reconciled,
            viewer_ownership: composed.viewer_ownership,
            terminal_runtime: composed.terminal_runtime,
            output_activity: composed.output_activity,
            instant_run_ticket_titles: composed.instant_run_ticket_titles,
            chat_host_slot: composed.chat_host_slot,
            board_workflow: composed.board_workflow,
        }
    }

    /// Whether the initial bounded Workspace Operation reconciliation pass ran
    /// to completion for saves, creations, discards, and integrations.
    pub fn workspace_reconciled(&self) -> bool {
        self.workspace_reconciled
    }

    /// The same Documents boundary GraphQL reads and writes the registry
    /// through, including its durable publisher.
    pub fn documents(&self) -> &DocumentsService {
        &self.documents
    }

    /// The live document watchers, where the capability composed them.
    pub fn document_watch(&self) -> Option<&DocumentWatchSupervisor> {
        self.document_watch.as_ref()
    }

    /// Share the workspace journals and repository locks with Board commands.
    pub fn worktree_operations(&self) -> Option<&ticketry_workspace_runtime::WorktreeOperations> {
        self.worktree_operations.as_ref()
    }

    /// The same pool the authored GraphQL commands write through.
    pub fn commands(&self) -> &DatabaseConnection {
        &self.commands
    }

    pub fn viewer_ownership(&self) -> &ticketry_terminal::ViewerOwnershipService {
        &self.viewer_ownership
    }

    pub fn terminal_runtime(&self) -> &ticketry_terminal::InteractiveTerminalLaunchRuntime {
        &self.terminal_runtime
    }

    pub fn output_activity(&self) -> &ticketry_terminal::TerminalOutputActivityService {
        &self.output_activity
    }

    /// The same Codex thread capability the GraphQL title resolver reads
    /// through, so a caller renaming a thread reuses the one resident
    /// app-server rather than starting a second one.
    pub fn instant_run_ticket_titles(&self) -> &ticketry_terminal::InstantRunTicketTitleService {
        &self.instant_run_ticket_titles
    }

    /// The chat host slot `agent_run_create` launches through.
    pub fn chat_host_slot(&self) -> ticketry_launch::ChatHostSlot {
        self.chat_host_slot.clone()
    }

    /// The sender shared by authored GraphQL and MCP Workflow moves and by
    /// Stage Pipeline success moves.
    pub fn board_workflow_slot(&self) -> ticketry_work_management::BoardWorkflowSlot {
        self.board_workflow.clone()
    }

    /// A launch service for a surface outside the schema (MCP): the command
    /// pool, the shared terminal runtime, launch authority, and this
    /// runtime's chat host slot. Sharing the slot is what lets
    /// `terminate_current_run` reach a chat host installed after startup.
    pub fn terminal_launch_service(&self) -> ticketry_terminal::TerminalLaunchService {
        ticketry_terminal::TerminalLaunchService::new(
            self.commands.clone(),
            std::sync::Arc::new(self.terminal_runtime.clone()),
        )
        .with_authority(std::sync::Arc::new(
            ticketry_launch::LaunchAuthorityService::new(self.commands.clone()),
        ))
        .with_chat_host(self.chat_host_slot())
        .with_board_workflow(self.board_workflow_slot())
    }
}
