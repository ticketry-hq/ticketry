mod auto_start;
mod catalog;
mod compatibility;
mod context;
mod decisions;
mod launch_surface;
mod pick;
mod picked_launches;
mod rejections;
mod resolver;
mod retry;
mod rows;
mod skills;
mod types;

#[cfg(test)]
mod rejection_tests;

pub use auto_start::prepare_pending_auto_starts;
pub use decisions::{load_by_identity, mark_delivered, pending, record};
pub use pick::LaunchPick;
pub use picked_launches::{
    NotStartedOnMac, PickUnavailable, PickedLaunchSlot, PickedLaunches, StartedOnMac,
};
pub use rejections::{for_work_item as rejections_for_work_item, LaunchPolicyRejection};
pub use resolver::LaunchPolicyResolver;
pub use retry::prepare_pending_retries;
pub(crate) use rows::snapshot_binding;
pub use types::{
    CallerScope, LaunchPolicyDecision, LaunchPolicyError, LaunchPolicyRequest, ModuleLinkInput,
};

/// Create both halves of the durable launch ledger: the decisions the resolver
/// committed and the rejections explaining the occurrences it could not.
pub(crate) async fn ensure_schema(
    database: &impl sea_orm::ConnectionTrait,
) -> Result<(), sea_orm::DbErr> {
    decisions::ensure_schema(database).await?;
    rejections::ensure_schema(database).await
}

mod pipeline;

pub use pipeline::append_run_worktree_merge;
