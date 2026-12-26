//! Run item: a person's interactive launch of one Work Item's agent, from the
//! desktop command, the browser development adapter or the phone link.
//!
//! Launch policy resolves the decision, then the chat host check Run Now uses
//! refuses a Chat run the host cannot take, before anything is recorded
//! (D-10, D-33): no decision is spent on a refusal, so the person can pick
//! another host. Only then is the decision recorded and delivered. A refusal
//! is its stable code alone; the frontend maps it to copy that names no
//! provider (D-31).
//!
//! A caller that may ask twice (a phone retrying over a lost connection)
//! names its request. The identity is the decision's idempotency key, so the
//! second ask finds the first one's run and starts nothing. When that launch
//! failed, the second ask hears so again; another try needs another name.

use sea_orm::DatabaseConnection;

use ticketry_runs::RunHostKind;
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::{
    load_by_identity, record, CallerScope, LaunchPick, LaunchPolicyDecision, LaunchPolicyRequest,
    LaunchPolicyResolver,
};

use super::launch_delivery;
use super::launched_run::LaunchedRun;
use super::recorded_launch::{another_call_holds_the_launch, recorded_launch};
use super::run_now::{chat_preflight, valid_request_identity};

/// One Run item. Everything but the Work Item is optional.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RunItemRequest {
    pub issue_id: String,
    /// The host a person chose; absent, Rust resolves it (D-9).
    pub host: Option<RunHostKind>,
    pub chat_environment_id: Option<String>,
    /// The provider a person chose over the stage's configured agent.
    pub provider: Option<String>,
    /// The caller's own name for this ask. The same one again answers with
    /// the same run; absent, every call is a new launch.
    pub request_identity: Option<String>,
    /// What the person picked in the start box for this run.
    pub pick: LaunchPick,
}

/// Launches `request`'s agent. The person asked this Mac, so a Mac the ticket
/// saved does not apply. `terminal_launch` must be the service holding the
/// runtime's chat host slot.
pub async fn launch_run_item(
    database: &DatabaseConnection,
    terminal_launch: &TerminalLaunchService,
    cleanup: &TerminalCleanupService,
    request: RunItemRequest,
) -> Result<LaunchedRun, String> {
    let identity = match request.request_identity.clone() {
        Some(identity) if !valid_request_identity(&identity) => {
            return Err("request_identity_invalid".to_owned());
        }
        Some(identity) => identity,
        None => uuid::Uuid::new_v4().simple().to_string(),
    };
    let recorded = load_by_identity(database, CallerScope::Interactive.as_str(), &identity)
        .await
        .map_err(|error| error.code().to_owned())?;
    if let Some(decision) = &recorded {
        require_same_request(decision, &request)?;
        if let Some(run) = recorded_launch(database, &identity).await? {
            return Ok(run);
        }
    }
    let decision = match recorded {
        // Recorded, but its launch never reached a run: deliver it now.
        Some(decision) => decision,
        None => LaunchPolicyResolver::new(database.clone())
            .resolve(LaunchPolicyRequest {
                chat_environment_id: request.chat_environment_id.clone(),
                task_id: request.issue_id.clone(),
                destination_state_id: None,
                provider_override: request.provider.clone(),
                caller_scope: CallerScope::Interactive,
                idempotency_key: identity.clone(),
                handoff: false,
                host: request.host.map(|kind| kind.as_str().to_owned()),
                pick: LaunchPick {
                    here: true,
                    ..request.pick.clone()
                },
            })
            .await
            .map_err(|error| error.code().to_owned())?,
    };
    chat_preflight(
        database,
        terminal_launch.chat_host(),
        &request.issue_id,
        &decision,
    )
    .await
    .map_err(|refusal| refusal.code)?;
    let decision = record(database, &decision)
        .await
        .map_err(|error| error.code().to_owned())?;
    // Two first asks at once: only one decision was stored.
    require_same_request(&decision, &request)?;
    match launch_delivery::execute(database, terminal_launch, cleanup, &decision).await {
        Err(code) if another_call_holds_the_launch(&code) => {
            recorded_launch(database, &identity).await?.ok_or(code)
        }
        outcome => outcome,
    }
}

/// One identity names one ask: it never answers for another Work Item, host
/// or provider.
fn require_same_request(
    decision: &LaunchPolicyDecision,
    request: &RunItemRequest,
) -> Result<(), String> {
    let same = compact(&decision.task_id) == compact(&request.issue_id)
        && decision.chat_environment_id == request.chat_environment_id
        // Left open, the host is what the ticket or stage saved.
        && request
            .host
            .is_none_or(|host| decision.host.as_deref() == Some(host.as_str()))
        && request
            .provider
            .as_ref()
            .is_none_or(|provider| *provider == decision.provider);
    if same {
        Ok(())
    } else {
        Err("request_identity_conflict".to_owned())
    }
}

fn compact(value: &str) -> String {
    value.replace('-', "").to_lowercase()
}
