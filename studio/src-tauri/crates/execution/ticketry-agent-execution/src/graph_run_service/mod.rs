//! Serialized create, manual press, and reset for one dependency-graph campaign.

mod campaign_host;
mod child_launch;
mod claim;
mod edition_mode;
mod error;
mod graphql_scope;
mod legacy_stage_skills;
mod pipeline;
mod placement;
mod run_standings;
mod service;
mod taken_child;
mod types;

pub use error::{GraphRunServiceError, GraphRunServiceErrorCode};
pub(crate) use service::set_production_mutations_open;
pub use service::GraphRunService;
pub use types::{
    DeletedGraphRunResult, GraphRunAdvanceResult, GraphRunRequest, GraphRunResult, LaunchedChild,
    ResetGraphRunResult,
};

pub use graphql_scope::GraphRunCaller;
/// Public because the assembled schema in the root crate installs this read
/// scope on the GraphQL context (`query_root::context`).
pub use graphql_scope::GraphRunReadScope;
