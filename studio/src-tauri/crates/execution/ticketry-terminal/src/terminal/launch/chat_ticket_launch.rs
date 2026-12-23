//! The two-step entry for a chat-hosted ticket run: prepare, then start.
//!
//! `prepare_chat_ticket` admits the decision's material for the chat host and
//! refuses an outage before anything is written, prepares the run with the
//! chat host's participant in the Terminal Launch transaction, and claims the
//! effect for long enough to outlast the host's own waits. `start_chat_ticket`
//! hands the leased launch to the chat host, which fences each step. The two
//! are separate so replacement can run between them. The policy path never
//! goes back through interactive authority: the decision's material is used
//! as resolved. Nothing here speaks T3, opens tmux or writes a session row.

use sea_orm::EntityTrait;
use ticketry_entities::{agent_run, issue, project};
use ticketry_launch::{
    admit_chat_ticket, chat_ticket_checkout, ChatCheckout, ChatStartRequest, ChatTicket,
    CreateTerminalSession, RunHostError, TerminalLaunchError, TerminalLaunchErrorCode,
};
use ticketry_runs::{
    LaunchPreparationParticipant, ParticipantPair, RunHostKind, RunsPersistenceErrorCode,
    MAX_LEASE_SECONDS,
};
use ticketry_work_management::LaunchPolicyDecision;

use super::authority::authority_error;
use super::service::storage;
use super::TerminalLaunchService;

const HANDOFF_READINESS_TIMEOUT_SECONDS_ENV: &str = "TICKETRY_HANDOFF_READINESS_TIMEOUT_SECONDS";
const DEFAULT_READINESS_TIMEOUT_SECONDS: i64 = 120;
const LEASE_MARGIN_SECONDS: i64 = 120;

/// A ticket run prepared and leased for the chat host, not yet started.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreparedChatTicket {
    pub agent_run_id: String,
    pub start: ChatStartRequest,
    pub lease_seconds: i64,
}

/// A ticket run the chat host has taken.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LaunchedChatRun {
    pub agent_run_id: String,
    pub provider: String,
}

/// The lease a chat destination holds: the handoff readiness timeout plus a
/// margin, so it outlasts one capped idle wait and the host's RPCs, at most
/// [`MAX_LEASE_SECONDS`].
pub(crate) fn chat_lease_seconds() -> i64 {
    lease_for(
        std::env::var(HANDOFF_READINESS_TIMEOUT_SECONDS_ENV)
            .ok()
            .as_deref(),
    )
}

fn lease_for(readiness: Option<&str>) -> i64 {
    readiness
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|seconds| *seconds > 0)
        .unwrap_or(DEFAULT_READINESS_TIMEOUT_SECONDS)
        .saturating_add(LEASE_MARGIN_SECONDS)
        .min(MAX_LEASE_SECONDS)
}

impl TerminalLaunchService {
    /// Admits, prepares and leases a ticket run for the chat host. Every
    /// refusal (material the chat host cannot run, a host that cannot take a
    /// ticket now, a folder that is not a Git checkout on a branch) comes
    /// before anything is written. `claim` joins a caller's own row to the transaction.
    pub async fn prepare_chat_ticket(
        &self,
        request: CreateTerminalSession,
        decision: &LaunchPolicyDecision,
        claim: Option<&dyn LaunchPreparationParticipant>,
    ) -> Result<PreparedChatTicket, TerminalLaunchError> {
        self.prepare_chat_ticket_inner(request, decision, claim, None)
            .await
    }

    /// Prepare a ticket launch whose caller has verified a specific checkout
    /// and must refuse if ordinary launch resolution selects a different one.
    pub async fn prepare_chat_ticket_in_checkout(
        &self,
        request: CreateTerminalSession,
        decision: &LaunchPolicyDecision,
        claim: &dyn LaunchPreparationParticipant,
        expected: &ChatCheckout,
    ) -> Result<PreparedChatTicket, TerminalLaunchError> {
        self.prepare_chat_ticket_inner(request, decision, Some(claim), Some(expected))
            .await
    }

    async fn prepare_chat_ticket_inner(
        &self,
        mut request: CreateTerminalSession,
        decision: &LaunchPolicyDecision,
        claim: Option<&dyn LaunchPreparationParticipant>,
        expected: Option<&ChatCheckout>,
    ) -> Result<PreparedChatTicket, TerminalLaunchError> {
        admit_chat_ticket(
            &self.database,
            &decision.provider,
            decision.model.as_deref(),
            decision.reasoning.as_deref(),
            decision.profile.as_deref(),
            decision.picked,
        )
        .await
        .map_err(authority_error)?;
        let host = self
            .chat_host
            .ready_for_environment(request.chat_environment_id.as_deref(), true)
            .map_err(host_error)?;
        let participant = host.preparation_participant().map_err(host_error)?;
        request.host = Some(RunHostKind::T3Thread);
        let ticket = self.ticket_material(&request, decision, expected).await?;
        let state_name = decision.state_name.clone();
        // A caller's claim (a Graph Run child's campaign row) commits in the
        // same transaction as the chat journal, claim first.
        let paired;
        let participant: &dyn LaunchPreparationParticipant = match claim {
            Some(claim) => {
                paired = ParticipantPair(claim, participant);
                &paired
            }
            None => participant,
        };
        let accepted = self
            .prepare_inner(request, Some(participant), Some(state_name))
            .await?;
        let effect_id = accepted.effect_id().to_owned();
        let lease_seconds = chat_lease_seconds();
        let claimed = self
            .runs
            .effects()
            .claim(&effect_id, &self.lease_owner, lease_seconds)
            .await?;
        let run = agent_run::Entity::find_by_id(&accepted.agent_run_id)
            .one(&self.database)
            .await
            .map_err(storage)?
            .ok_or_else(|| invalid("The prepared chat run is missing."))?;
        Ok(PreparedChatTicket {
            agent_run_id: run.id.clone(),
            start: ChatStartRequest {
                agent_run_id: run.id,
                effect_id,
                lease_owner: claimed.lease_owner,
                project_id: decision.project_id.clone(),
                worktree_path: run.cwd.unwrap_or_default(),
                provider: decision.provider.clone(),
                model: decision.model.clone(),
                prompt: run.initial_prompt.unwrap_or_default(),
                ticket: Some(ticket),
            },
            lease_seconds,
        })
    }

    /// Renews the prepared lease while incumbents end and before start. A
    /// lease that expired or was taken is `EffectBusy`; it is never revived.
    pub async fn renew_chat_ticket(
        &self,
        prepared: &PreparedChatTicket,
    ) -> Result<(), TerminalLaunchError> {
        self.runs
            .effects()
            .renew(
                &prepared.start.effect_id,
                &prepared.start.lease_owner,
                prepared.lease_seconds,
            )
            .await
            .map(|_| ())
            .map_err(|error| match error.code() {
                RunsPersistenceErrorCode::LaunchLeaseNotHeld => TerminalLaunchError::new(
                    TerminalLaunchErrorCode::EffectBusy,
                    "The chat launch lease is no longer held.",
                ),
                _ => error.into(),
            })
    }

    /// Hands a prepared ticket run to the chat host. The lease is held and
    /// the launch journaled, so recovery sends or settles whatever the start
    /// leaves: only a refusal is an error. Any other outcome (pending, no
    /// host, an unavailable host, a storage failure) is a launching run, as
    /// in `launch_chat`.
    pub async fn start_chat_ticket(
        &self,
        prepared: PreparedChatTicket,
    ) -> Result<LaunchedChatRun, TerminalLaunchError> {
        let launched = LaunchedChatRun {
            agent_run_id: prepared.agent_run_id,
            provider: prepared.start.provider.clone(),
        };
        let Some(host) = self.chat_host.host() else {
            return Ok(launched);
        };
        match host.start(prepared.start).await {
            Err(error @ RunHostError::Rejected { .. }) => Err(host_error(error)),
            Ok(()) | Err(_) => Ok(launched),
        }
    }

    /// The ticket's key, branch and repository root, read before anything
    /// is written. The thread is created on the branch checked out in the
    /// ticket's folder: its task worktree, or the module checkout when the
    /// ticket has none (D-33). A folder that is not a Git checkout on a
    /// branch is refused rather than run elsewhere.
    async fn ticket_material(
        &self,
        request: &CreateTerminalSession,
        decision: &LaunchPolicyDecision,
        expected: Option<&ChatCheckout>,
    ) -> Result<ChatTicket, TerminalLaunchError> {
        let task = issue::Entity::find_by_id(compact(&request.issue_id))
            .one(&self.database)
            .await
            .map_err(storage)?
            .ok_or_else(|| invalid("The ticket's Work Item does not exist."))?;
        let slug = project::Entity::find_by_id(&task.project_id)
            .one(&self.database)
            .await
            .map_err(storage)?
            .map(|row| row.slug)
            .ok_or_else(|| invalid("The ticket's project does not exist."))?;
        let checkout = chat_ticket_checkout(
            &self.database,
            &request.project_id,
            &request.module_id,
            &request.issue_id,
        )
        .await?;
        if expected.is_some_and(|expected| expected != &checkout) {
            return Err(invalid(
                "The verified ticket checkout changed before launch.",
            ));
        }
        Ok(ChatTicket {
            key: format!("{slug}-{}", task.sequence_id),
            state_name: decision.state_name.clone().unwrap_or_default(),
            branch: checkout.branch,
            reasoning: decision.reasoning.clone(),
            account: decision.account.clone(),
            repository_root: checkout.repository_root,
        })
    }
}

fn unavailable() -> TerminalLaunchError {
    TerminalLaunchError::from(RunHostError::Unavailable)
}

fn host_error(error: RunHostError) -> TerminalLaunchError {
    TerminalLaunchError::from(error)
}

fn invalid(message: &'static str) -> TerminalLaunchError {
    TerminalLaunchError::new(TerminalLaunchErrorCode::InvalidRequest, message)
}

fn compact(value: &str) -> String {
    value.trim().replace('-', "").to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chat_lease_is_the_readiness_timeout_plus_a_margin_capped() {
        assert_eq!(lease_for(None), 240);
        assert_eq!(lease_for(Some("30")), 150);
        assert_eq!(lease_for(Some("0")), 240, "a zero timeout is ignored");
        assert_eq!(lease_for(Some("5000")), MAX_LEASE_SECONDS);
    }
}
