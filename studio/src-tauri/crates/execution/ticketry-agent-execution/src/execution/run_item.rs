//! Run item: a person's interactive launch of one Work Item's agent, from the
//! desktop command or the browser development adapter.
//!
//! Launch policy resolves the decision, then the chat host check Run Now uses
//! refuses a Chat run the host cannot take, before anything is recorded
//! (D-10, D-33): no decision is spent on a refusal, so the person can pick
//! another host. Only then is the decision recorded and delivered. A refusal
//! is its stable code alone; the frontend maps it to copy that names no
//! provider (D-31).

use sea_orm::DatabaseConnection;

use ticketry_runs::RunHostKind;
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::{
    record, CallerScope, LaunchPick, LaunchPolicyRequest, LaunchPolicyResolver,
};

use super::launch_delivery;
use super::launched_run::LaunchedRun;
use super::run_now::chat_preflight;

/// Launches `issue_id`'s agent on `host`, or, with no choice, on the host Rust
/// resolves (D-9), with what the person picked for this run. The person asked
/// this Mac, so a Mac the ticket saved does not apply. `terminal_launch` must be the service holding the
/// runtime's chat host slot.
pub async fn launch_run_item(
    database: &DatabaseConnection,
    terminal_launch: &TerminalLaunchService,
    cleanup: &TerminalCleanupService,
    issue_id: String,
    host: Option<RunHostKind>,
    chat_environment_id: Option<String>,
    pick: LaunchPick,
) -> Result<LaunchedRun, String> {
    let decision = LaunchPolicyResolver::new(database.clone())
        .resolve(LaunchPolicyRequest {
            chat_environment_id,
            task_id: issue_id.clone(),
            destination_state_id: None,
            provider_override: None,
            caller_scope: CallerScope::Interactive,
            idempotency_key: uuid::Uuid::new_v4().simple().to_string(),
            handoff: false,
            host: host.map(|kind| kind.as_str().to_owned()),
            pick: LaunchPick { here: true, ..pick },
        })
        .await
        .map_err(|error| error.code().to_owned())?;
    chat_preflight(database, terminal_launch.chat_host(), &issue_id, &decision)
        .await
        .map_err(|refusal| refusal.code)?;
    let decision = record(database, &decision)
        .await
        .map_err(|error| error.code().to_owned())?;
    launch_delivery::execute(database, terminal_launch, cleanup, &decision).await
}
