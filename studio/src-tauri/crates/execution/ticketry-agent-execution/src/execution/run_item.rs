//! Run item: a person's interactive launch of one Work Item's agent, from the
//! desktop command or the browser development adapter.
//!
//! Launch policy resolves the decision first. When the ticket already has a
//! running chat (CDN-3634, `run_item_chat_follow_up`), the state's prompt is
//! sent into that chat, or nothing is sent when that chat already had it
//! since the ticket's latest move; neither ends the chat. Otherwise the chat
//! host check Run Now uses refuses a Chat run the host cannot take, before
//! anything is recorded (D-10, D-33): no decision is spent on a refusal, so
//! the person can pick another host. Only then is the decision recorded and
//! delivered. A refusal is its stable code alone; the frontend maps it to
//! copy that names no provider (D-31).

use sea_orm::DatabaseConnection;

use ticketry_launch::{provider_contract, RunHostError};
use ticketry_runs::RunHostKind;
use ticketry_terminal::{TerminalCleanupService, TerminalLaunchService};
use ticketry_work_management::{record, CallerScope, LaunchPolicyRequest, LaunchPolicyResolver};

use super::chat_handoff::FOLLOW_UP_REJECTED;
use super::launch_delivery;
use super::launched_run::LaunchedRun;
use super::run_item_chat_follow_up::{self, ChatFollowUp};
use super::run_now::chat_preflight;

/// The code a Run press gets when the chat host cannot take its prompt now.
const CHAT_HOST_UNAVAILABLE: &str = "chat_host_unavailable";

/// What one Run press did.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RunItemDelivery {
    /// A new run started (any live run of the ticket was replaced).
    Started,
    /// The state's prompt went into the ticket's running chat; the host
    /// queues it behind a turn in progress.
    SentToChat,
    /// The running chat already had the state's prompt since the ticket's
    /// latest move, so nothing was sent.
    AlreadySent,
}

impl RunItemDelivery {
    /// The stable name the desktop command and browser adapter answer.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Started => "started",
            Self::SentToChat => "sent_to_chat",
            Self::AlreadySent => "already_sent",
        }
    }
}

/// The run one Run press reached and what it did there.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RunItemLaunch {
    pub run: LaunchedRun,
    pub delivery: RunItemDelivery,
}

/// Launches `issue_id`'s agent on `host`, or, with no choice, on the host Rust
/// resolves (D-9); with a running chat, sends it the state's prompt instead.
/// `terminal_launch` must be the service holding the runtime's chat host slot.
pub async fn launch_run_item(
    database: &DatabaseConnection,
    terminal_launch: &TerminalLaunchService,
    cleanup: &TerminalCleanupService,
    issue_id: String,
    host: Option<RunHostKind>,
) -> Result<RunItemLaunch, String> {
    let mut decision = LaunchPolicyResolver::new(database.clone())
        .resolve(LaunchPolicyRequest {
            task_id: issue_id.clone(),
            destination_state_id: None,
            provider_override: None,
            caller_scope: CallerScope::Interactive,
            idempotency_key: uuid::Uuid::new_v4().simple().to_string(),
            handoff: false,
            host: host.map(|kind| kind.as_str().to_owned()),
        })
        .await
        .map_err(|error| error.code().to_owned())?;
    match run_item_chat_follow_up::plan(database, terminal_launch.chat_host(), host, &decision)
        .await?
    {
        Some(ChatFollowUp::AlreadySent(live)) => {
            return Ok(RunItemLaunch {
                run: LaunchedRun {
                    provider: Some(provider_contract(live.provider).slug.to_owned()),
                    agent_run_id: live.agent_run_id,
                    host: RunHostKind::T3Thread,
                },
                delivery: RunItemDelivery::AlreadySent,
            });
        }
        Some(ChatFollowUp::Send(live)) => {
            // A chat host that cannot take the prompt now is refused before
            // anything is recorded, as the chat preflight refuses a launch.
            let ready = terminal_launch
                .chat_host()
                .host()
                .is_some_and(|host| host.is_ready());
            if !ready {
                return Err(CHAT_HOST_UNAVAILABLE.to_owned());
            }
            // Recorded as a handoff so a replay of an undelivered decision
            // continues the same chat under the same key instead of ending
            // it. No chat preflight: the chat keeps its own agent and model.
            decision.handoff = true;
            let decision = record(database, &decision)
                .await
                .map_err(|error| error.code().to_owned())?;
            let run = launch_delivery::execute(database, terminal_launch, cleanup, &decision)
                .await
                .map_err(follow_up_failure_code)?;
            let delivery = if run.agent_run_id == live.agent_run_id {
                RunItemDelivery::SentToChat
            } else {
                // The chat ended between the check and delivery, so delivery
                // started a new run instead.
                RunItemDelivery::Started
            };
            return Ok(RunItemLaunch { run, delivery });
        }
        None => {}
    }
    chat_preflight(database, terminal_launch.chat_host(), &issue_id, &decision)
        .await
        .map_err(|refusal| refusal.code)?;
    let decision = record(database, &decision)
        .await
        .map_err(|error| error.code().to_owned())?;
    let run = launch_delivery::execute(database, terminal_launch, cleanup, &decision).await?;
    Ok(RunItemLaunch {
        run,
        delivery: RunItemDelivery::Started,
    })
}

/// A follow-up the chat host could not take, as the stable code the page
/// maps: a host that went down, or a refusal of the message.
fn follow_up_failure_code(error: String) -> String {
    let refused = RunHostError::Rejected {
        message: String::new(),
    }
    .to_string();
    if error == RunHostError::Unavailable.to_string() {
        CHAT_HOST_UNAVAILABLE.to_owned()
    } else if error.starts_with(&refused) {
        FOLLOW_UP_REJECTED.to_owned()
    } else {
        error
    }
}
