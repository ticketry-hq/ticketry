#![deny(private_bounds, private_interfaces)]

//! Database entity mappings and the small set of generated-GraphQL seams.
//!
//! The implementation groups stay private. Generated SeaORM modules are the
//! one deliberate exception to a flat type-only facade: SeaORM callers and
//! Seaography registration need the `Entity`, `Model`, `Column`, and
//! `ActiveModel` namespaces together, so those modules are explicitly
//! re-exported at this crate root. No group such as
//! `ticketry_entities::work_management` is part of the public API. The child
//! declarations remain public inside each private group because generated
//! relation code refers to those module namespaces; the private ancestors
//! keep the group paths unreachable from outside this crate.

mod board;
mod documents;
mod execution;
mod foundation;
mod graphql_scalars;
mod runs;
mod settings;
mod sqlite_connection_memory;
mod terminals;
mod ticket_number;
mod work_management;
mod workspace_runtime;
mod worktrees;

pub type BoardChatMoveReceiptActiveModel = runs::board_chat_move_receipt::ActiveModel;
pub type BoardChatMoveReceiptColumn = runs::board_chat_move_receipt::Column;
pub type BoardChatMoveReceiptEntity = runs::board_chat_move_receipt::Entity;

pub type BoardModuleFolderPresenceColumn = board::board_module_folder_presence::Column;
pub type BoardModuleFolderPresenceEntity = board::board_module_folder_presence::Entity;
pub type BoardModuleFolderPresenceModel = board::board_module_folder_presence::Model;
pub type BoardWorktreePresenceColumn = board::board_worktree_presence::Column;
pub type BoardWorktreePresenceEntity = board::board_worktree_presence::Entity;
pub type BoardWorktreePresenceModel = board::board_worktree_presence::Model;

pub type BoardMacActiveModel = board::board_mac::ActiveModel;
pub type BoardMacColumn = board::board_mac::Column;
pub type BoardMacEntity = board::board_mac::Entity;
pub type PersonActiveModel = board::person::ActiveModel;
pub type PersonEntity = board::person::Entity;
pub type PersonModel = board::person::Model;
pub use documents::{
    design_document, register_entity_modules as register_document_entities, DESIGN_DOCUMENT_OBJECT,
};
pub type BoardDesignFileActiveModel = documents::board_design_file::ActiveModel;
pub type BoardDesignFileColumn = documents::board_design_file::Column;
pub type BoardDesignFileEntity = documents::board_design_file::Entity;
pub use execution::{
    agent_execution, graph_run, launch_claim,
    register_entity_modules as register_execution_entities,
};
pub use foundation::{migration_probes, register_entity_modules as register_foundation_entities};
pub use graphql_scalars::StringList;
pub use runs::{
    agent_run, automation_attempt, launch_effect, merge_turn, project_compaction_watermark,
    stage_pipeline_run, stage_pipeline_step_attempt, status_event,
};
pub use settings::{app_settings, module_link, MODULE_LINK_OBJECT};
pub use sqlite_connection_memory::bound_sqlite_connection_memory;
pub use terminals::{cleanup_effect, launch_material, session, viewer_lease};
pub use ticket_number::{TicketNumber, TICKET_NUMBER_OVERFLOW};
pub type TicketHistoryActiveModel = work_management::ticket_history::ActiveModel;
pub type TicketHistoryColumn = work_management::ticket_history::Column;
pub type TicketHistoryEntity = work_management::ticket_history::Entity;
pub type TicketHistoryEntry = work_management::ticket_history::Model;
pub use work_management::{
    agent_model, agent_model_reasoning_level, attachment, issue, issue_blocker, issue_label,
    issue_type, issue_type_transition, label, launch_binding, launch_policy_decision,
    launch_policy_rejection, module_presentation, project, provider, reasoning_level,
    register_entity_modules as register_work_management_entities, sprint, sprint_goal,
    sprint_suggestion, state, transition_occurrence,
};
pub use workspace_runtime::{
    operation, register_entity_modules as register_workspace_runtime_entities, ship_record,
};
pub use worktrees::{register_entity_modules as register_worktree_entities, worktree};

pub use work_management::sprint_status::{
    SPRINT_ACTIVE, SPRINT_COMPLETED, SPRINT_PLANNED, SPRINT_SUGGESTION_ACCEPTED,
    SPRINT_SUGGESTION_DISMISSED, SPRINT_SUGGESTION_WAITING,
};
pub use workspace_runtime::ship_receipt::{
    append as append_ship_receipt, AppendReceipt, ReceiptError,
};
