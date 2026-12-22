//! Keyed follow-ups to a live chat run (D-18).
//!
//! The caller's key (its root Automation Attempt) is looked up before
//! anything else: a pending row answers `InFlight` at once, an accepted one
//! `Sent`, a rejected one `Rejected`, and nothing is sent again. With no row
//! the host waits for the run's thread to go idle (bounded by the handoff
//! readiness timeout), journals the dispatch under the key, and sends it.
//! Only the call that journaled the row sends it; a reply lost after
//! journaling answers `InFlight`, and recovery resends the row with its
//! saved ids.
//!
//! A person's Run press (CDN-3634) does not wait for idle: T3 queues a
//! dispatch behind the thread's active run and starts it at once when there
//! is none (pinned T3 0.1.14 treats `start_immediately` and
//! `queue_after_active` alike for a busy thread), so the press returns as
//! soon as T3 answers and the row is journaled before it does.

use std::time::Duration;

use sea_orm::EntityTrait;
use serde_json::Value;
use ticketry_entities::agent_run;
use ticketry_launch::{Delivery, RunHostError};
use ticketry_runs::RunHostKind;

use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::command_journal::{digest, CommandJournal, CommandKind, JournaledCommand, KeyedRecord};
use crate::launch_participant::mint_id;
use crate::launch_send::{pending, storage};
use crate::launch_service::ChatRunHost;
use crate::orchestration_commands::dispatch_message;
use crate::rpc_connection::RpcError;
use crate::run_cleanup::idle_bound;
use crate::thread_projection::{read_projection, ProjectionRead};

const IDLE_POLL: Duration = Duration::from_millis(250);

/// Whether a follow-up waits for the thread to go idle before it is sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IdleWait {
    /// A handoff move: wait for the turn in progress, up to the idle bound.
    UntilIdle,
    /// A Run press: send now; T3 queues it behind a turn in progress.
    Queue,
}

/// The answer a keyed row already gives.
fn recorded(command: &JournaledCommand) -> Delivery {
    match command.state.as_str() {
        "accepted" => Delivery::Sent,
        "rejected" => Delivery::Rejected,
        _ => Delivery::InFlight,
    }
}

fn refused(message: &str) -> RunHostError {
    RunHostError::Rejected {
        message: message.to_owned(),
    }
}

impl ChatRunHost {
    /// Delivers `text` to `agent_run_id`'s thread once per `key`.
    pub(crate) async fn deliver_keyed(
        &self,
        agent_run_id: &str,
        text: &str,
        key: &str,
        wait: IdleWait,
    ) -> Result<Delivery, RunHostError> {
        if let Some(command) = CommandJournal::dispatch_for_key(&self.database, agent_run_id, key)
            .await
            .map_err(storage)?
        {
            return Ok(recorded(&command));
        }
        let endpoint = self.ready_endpoint()?;
        let thread_id = self.live_thread(agent_run_id).await?;
        if wait == IdleWait::UntilIdle {
            wait_for_idle(&endpoint, &thread_id, idle_bound()).await?;
        }
        let command_id = mint_id("ticketry-message-command");
        let message_id = mint_id("ticketry-message");
        let command = dispatch_message(&command_id, &thread_id, &message_id, text);
        let payload = command.payload.to_string();
        let journaled = JournaledCommand {
            command_id: command_id.clone(),
            agent_run_id: agent_run_id.to_owned(),
            kind: CommandKind::DispatchMessage,
            thread_id,
            message_id: Some(message_id),
            payload_digest: digest(&[&payload]),
            payload: Some(payload),
            state: "pending".to_owned(),
            launch_step: 0,
        };
        match CommandJournal::record_keyed_dispatch_in(&self.database, &journaled, key)
            .await
            .map_err(storage)?
        {
            KeyedRecord::Existing(command) => return Ok(recorded(&command)),
            KeyedRecord::Journaled => {}
        }
        let Ok(connection) = self.access.open_connection(&endpoint).await else {
            return Ok(Delivery::InFlight);
        };
        // The row is journaled: from here an error is not "nothing was
        // journaled", so a failed settle leaves it pending for recovery.
        let settled = match connection.call(command.tag, command.payload).await {
            Ok(reply) => {
                let sequence = reply.get("sequence").and_then(Value::as_i64);
                CommandJournal::mark_accepted(&self.database, &command_id, sequence)
                    .await
                    .map(|_| Delivery::Sent)
            }
            Err(RpcError::Rejected { message, .. }) => {
                CommandJournal::mark_rejected(&self.database, &command_id, &message)
                    .await
                    .map(|_| Delivery::Rejected)
            }
            Err(_) => Ok(Delivery::InFlight),
        };
        Ok(settled.unwrap_or_else(|error| {
            eprintln!("Ticketry follow-up {command_id}: settle deferred to recovery: {error}");
            Delivery::InFlight
        }))
    }

    /// The thread of a chat run that has not ended.
    async fn live_thread(&self, agent_run_id: &str) -> Result<String, RunHostError> {
        let run = agent_run::Entity::find_by_id(agent_run_id)
            .one(&self.database)
            .await
            .map_err(storage)?
            .filter(|run| run.host == RunHostKind::T3Thread.as_str())
            .ok_or(RunHostError::Unsupported)?;
        if run.ended_at.is_some() {
            return Err(refused("The chat run ended."));
        }
        run.t3_thread_id.ok_or(RunHostError::Unsupported)
    }
}

/// Waits until the thread has no active T3 run, up to `bound`. A thread T3
/// no longer has is refused; one still busy at the bound is `Pending`.
async fn wait_for_idle(
    endpoint: &SupervisedEndpoint,
    thread_id: &str,
    bound: Duration,
) -> Result<(), RunHostError> {
    let deadline = tokio::time::Instant::now() + bound;
    let bearer = endpoint.bearer_token();
    loop {
        match read_projection(endpoint.origin(), &bearer, thread_id).await {
            ProjectionRead::Present(projection) if projection.active_runs().next().is_none() => {
                return Ok(())
            }
            ProjectionRead::Missing => return Err(refused("The run's thread is gone.")),
            ProjectionRead::Present(_) | ProjectionRead::Unreachable => {}
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(pending("the thread did not go idle"));
        }
        tokio::time::sleep(IDLE_POLL).await;
    }
}

#[cfg(test)]
#[path = "follow_up_delivery_tests.rs"]
mod tests;
