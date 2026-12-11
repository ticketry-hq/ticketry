//! GET-first recovery for a ticket launch, under the effect lease recovery
//! claimed once the sender's lease expired.
//!
//! An ended run is settled `run_ended_before_launch` and left to its cleanup;
//! nothing is resent or adopted. A create with no saved payload was never
//! sent: the effect fails `chat_launch_interrupted` (retryable) and both rows
//! are rejected, so a sender that comes back finds its fence Lost. A missing
//! thread gets a new grant, the same server name re-registered and the saved
//! `thread.create` resent (a grant that cannot be issued for the live run
//! defers the launch; a refused registration fails it once, as the sender
//! does); a thread without its first message gets the saved
//! dispatch; a thread with both is adopted. A re-created thread keeps its id,
//! so no second agent appears in the worktree.

use ticketry_launch::RunHostError;
use ticketry_runs::{LaunchEffectRecord, LaunchOutcome};

use super::{log, ChatLaunchRecovery, RecoveryPass};
use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::command_journal::{CommandJournal, LaunchSteps};
use crate::launch_participant::launch_inputs;
use crate::run_threads::has_ended;
use crate::thread_projection::{read_projection, ProjectionRead};
use crate::ticket_launch::{saved_payload, ServerStep, TicketSend};

const INTERRUPTED_CODE: &str = "chat_launch_interrupted";

impl ChatLaunchRecovery {
    pub(super) async fn recover_ticket_launch(
        &self,
        endpoint: &SupervisedEndpoint,
        effect: &LaunchEffectRecord,
        steps: &LaunchSteps,
        pass: &mut RecoveryPass,
    ) {
        let folder = match launch_inputs(&self.host.database, &effect.agent_run_id).await {
            Ok(inputs) => inputs.folder,
            Err(error) => return log("ticket inputs", error),
        };
        let send = match TicketSend::open(
            &self.host,
            endpoint,
            &effect.effect_id,
            &self.lease_owner,
            steps,
            folder,
        )
        .await
        {
            Ok(send) => send,
            Err(error) => return log("ticket open", error),
        };
        match self.resume(&send, effect, pass).await {
            Ok(()) => {}
            Err(RunHostError::Rejected { .. }) => pass.failed += 1,
            Err(error) => log("ticket resume", error),
        }
    }

    async fn resume(
        &self,
        send: &TicketSend<'_>,
        effect: &LaunchEffectRecord,
        pass: &mut RecoveryPass,
    ) -> Result<(), RunHostError> {
        let database = &self.host.database;
        if has_ended(database, &effect.agent_run_id)
            .await
            .map_err(crate::launch_send::storage)?
        {
            send.ended(true).await?;
            pass.withdrawn += 1;
            return Ok(());
        }
        let steps = send.steps;
        let (Some(create), Some(first_message)) = (
            saved_payload(steps.create.payload.as_deref()),
            saved_payload(steps.first_message.payload.as_deref()),
        ) else {
            return self.interrupted(send, effect, pass).await;
        };
        let endpoint = send.endpoint;
        let thread_id = &steps.create.thread_id;
        match read_projection(endpoint.origin(), &endpoint.bearer_token(), thread_id).await {
            ProjectionRead::Unreachable => {
                self.defer(
                    &effect.effect_id,
                    "chat_host_unreachable",
                    "The thread could not be read.",
                    pass,
                )
                .await;
                Ok(())
            }
            ProjectionRead::Missing => {
                if !self.may_start_provider(effect, pass).await {
                    return Ok(());
                }
                let Some(authority) = self.host.ticket_authority.as_ref() else {
                    self.defer(
                        &effect.effect_id,
                        "chat_host_unavailable",
                        "The chat host cannot give runs Ticketry tools.",
                        pass,
                    )
                    .await;
                    return Ok(());
                };
                match send.register_server(authority).await? {
                    ServerStep::Registered => {}
                    ServerStep::RunEnded(_) => {
                        pass.withdrawn += 1;
                        return Ok(());
                    }
                    // Settled: the caller counts it failed once.
                    ServerStep::Refused(refused) => return Err(refused),
                    ServerStep::NoGrant(error) => {
                        let message = error.to_string();
                        self.defer(&effect.effect_id, "chat_grant_unavailable", &message, pass)
                            .await;
                        return Ok(());
                    }
                }
                send.fence(false).await?.proceed()?;
                send.send_create(create).await?.proceed()?;
                if !self.may_start_provider(effect, pass).await {
                    return Ok(());
                }
                send.fence(true).await?.proceed()?;
                send.send_first_message(first_message).await?.proceed()?;
                send.settle(false).await?;
                pass.resent += 1;
                Ok(())
            }
            ProjectionRead::Present(projection) => {
                let _ =
                    CommandJournal::mark_accepted(database, &steps.create.command_id, None).await;
                let held = steps
                    .first_message
                    .message_id
                    .as_deref()
                    .is_some_and(|id| projection.holds_message(id));
                if held {
                    let _ = CommandJournal::mark_accepted(
                        database,
                        &steps.first_message.command_id,
                        None,
                    )
                    .await;
                    send.settle(true).await?;
                    pass.adopted += 1;
                    return Ok(());
                }
                if !self.may_start_provider(effect, pass).await {
                    return Ok(());
                }
                send.fence(true).await?.proceed()?;
                send.send_first_message(first_message).await?.proceed()?;
                send.settle(false).await?;
                pass.resent += 1;
                Ok(())
            }
        }
    }

    /// Nothing was sent: the effect fails retryably and both rows close.
    async fn interrupted(
        &self,
        send: &TicketSend<'_>,
        effect: &LaunchEffectRecord,
        pass: &mut RecoveryPass,
    ) -> Result<(), RunHostError> {
        let message = "The launch stopped before anything was sent to T3.";
        for command in [&send.steps.create, &send.steps.first_message] {
            let _ =
                CommandJournal::mark_rejected(&self.host.database, &command.command_id, message)
                    .await;
        }
        self.host
            .runs
            .effects()
            .record_outcome(
                &effect.effect_id,
                &self.lease_owner,
                LaunchOutcome::Failed {
                    code: INTERRUPTED_CODE.to_owned(),
                    message: message.to_owned(),
                    retryable: true,
                    cleanup_confirmed: true,
                },
            )
            .await
            .map_err(crate::launch_send::storage)?;
        pass.failed += 1;
        Ok(())
    }
}

#[cfg(test)]
#[path = "launch_recovery_ticket_tests.rs"]
mod tests;
