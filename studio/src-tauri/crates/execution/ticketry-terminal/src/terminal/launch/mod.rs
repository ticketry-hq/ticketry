//! Restricted creation of one Terminal Session.
//!
//! A client request identity predetermines the Agent Run and Launch Effect.
//! Preparation commits those rows, the initial Runs fact, and normalized
//! launch material before the runtime port can be called. Execution probes
//! first, creates only after proved absence, verifies again, then commits the
//! authoritative Terminal Session with the effect and running fact.

mod acknowledgement;
mod action_compatibility;
mod authority;
mod chat_preparation;
mod chat_ticket_launch;
mod checkpoint;
mod execution;
mod graphql;
mod launch_trace;
mod login_shell;
mod material;
mod run_host;
mod runtime;
mod scope_validation;
mod service;
mod service_composition;
mod settlement;
mod shell_sessions;
mod stage_skills;
mod undelivered_policy;
mod working_directory;

pub use action_compatibility::{
    ActionCompatibilityStage as LaunchActionCompatibilityStage, STAGES as LAUNCH_ACTION_STAGES,
    VERDICT as LAUNCH_ACTION_VERDICT,
};
pub use chat_ticket_launch::{LaunchedChatRun, PreparedChatTicket};
pub use checkpoint::{TerminalLaunchBoundary, TerminalLaunchCheckpoint};
pub use execution::TerminalLaunchRecoveryReport;
pub use login_shell::approved_login_shell;
pub use run_host::TerminalRunHost;
pub use runtime::{TerminalLaunchRuntime, TerminalRuntimeObservation, VerifiedTerminalRuntime};
pub use service::TerminalLaunchService;

pub fn register_graphql(builder: seaography::Builder) -> seaography::Builder {
    graphql::register(builder)
}
