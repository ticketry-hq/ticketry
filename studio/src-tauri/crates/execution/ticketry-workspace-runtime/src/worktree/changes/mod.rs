//! Cumulative file changes for one task worktree.
//!
//! This authored read is necessary because generated Seaography fields can
//! expose the recorded Worktree row but cannot compute live Git state. The
//! caller supplies only a Work Item identity. Ownership, checkout, recorded
//! base commit, and repository serialization come from trusted backend state.

mod command;
mod command_git;
mod command_result;
mod error;
mod file_diff;
mod git;
mod github;
mod graphql;
mod lifecycle;
mod merge;
mod merge_executor;
mod merge_git;
mod merge_identity;
mod merge_inspection;
mod merge_preparation;
mod merge_preview;
mod merge_probe;
mod merge_recovery;
mod merge_ref_probe;
mod merge_result;
mod message_generation;
mod module_baseline;
mod module_service;
pub(crate) mod module_view;
mod pull_request;
mod pull_request_state;
mod repository;
mod run_integration;
pub use run_integration::{
    RunWorktreeIntegrationResult, RunWorktreeIntegrationService, VerifiedRunWorktree,
};
mod service;
mod view;

pub use command_result::RepositoryCommandResult;
pub use error::WorktreeChangesError;
pub use file_diff::FileDiffView;
pub use merge_preparation::{
    LaunchedAgent, MergePreparationError, MergePreparationLauncher, MergePreparationResult,
    MergePreparationService,
};
pub use merge_result::{WorktreeMergePath, WorktreeMergeResult};
pub use pull_request_state::PullRequestStatusView;
pub use service::WorktreeChangesService;
pub use view::{
    ChangedFile, LocalMergeDestinationView, WorkItemClosureFailureView, WorktreeChangesView,
    WorktreeCleanupStatusView, WorktreeMergePreviewView,
};

pub(crate) use github::GithubPort;
use module_view::{CurrentWorktreeView, ModuleCheckoutChangesView, ModuleVersionControlView};
pub use pull_request::PullRequestCreationResult;

pub fn register_graphql(builder: seaography::Builder) -> seaography::Builder {
    graphql::register(builder)
}

pub(crate) fn assert_merge_preparation_operation_registered() {
    merge_preparation::assert_operation_registered();
}
