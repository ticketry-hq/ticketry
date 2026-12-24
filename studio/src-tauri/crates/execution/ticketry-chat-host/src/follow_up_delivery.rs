//! Keyed follow-ups to a live chat run (D-18).
//!
//! The caller's key (its root Automation Attempt) is looked up before
//! anything else: a pending row answers `InFlight` at once, an accepted one
//! `Sent`, a rejected one `Rejected`, and nothing is sent again. With no row
//! the host waits for the run's thread to go idle (bounded by the handoff
//! readiness timeout), journals the dispatch under the key, and sends it.
//! Only the call that journaled the row sends it; a reply lost after
//! journaling answers `InFlight`, and recovery resends the row with its
//! saved ids. A person's own reply ([`crate::person_reply`]) shares all of
//! this but the wait.

use std::time::Duration;

use sea_orm::EntityTrait;
use serde_json::Value;
use ticketry_entities::agent_run;
use ticketry_launch::{Delivery, RunHostError};
use ticketry_runs::RunHostKind;

use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::command_journal::{CommandJournal, CommandKind, JournaledCommand, KeyedRecord, digest};
use crate::launch_participant::mint_id;
use crate::launch_send::{pending, storage};
use crate::launch_service::ChatRunHost;
use crate::orchestration_commands::{dispatch_message, OrchestrationCommand};
use crate::rpc_connection::RpcError;
use crate::run_cleanup::idle_bound;
use crate::thread_projection::{ProjectionRead, read_projection};

const IDLE_POLL: Duration = Duration::from_millis(250);

/// The answer a keyed row already gives.
fn recorded(command: &JournaledCommand) -> Delivery {
    match command.state.as_str() {
        "accepted" => Delivery::Sent,
        "rejected" => Delivery::Rejected,
        _ => Delivery::InFlight,
    }
}

pub(crate) fn refused(message: &str) -> RunHostError {
    RunHostError::Rejected {
        message: message.to_owned(),
    }
}

/// One message ready to journal and send, with the ids a resend reuses.
pub(crate) struct KeyedMessage {
    command_id: String,
    message_id: String,
    command: OrchestrationCommand,
}

impl KeyedMessage {
    /// Mints the ids and builds the command from them: command id, thread id,
    /// message id, text.
    pub(crate) fn new(
        thread_id: &str,
        text: &str,
        build: fn(&str, &str, &str, &str) -> OrchestrationCommand,
    ) -> Self {
        let command_id = mint_id("ticketry-message-command");
        let message_id = mint_id("ticketry-message");
        let command = build(&command_id, thread_id, &message_id, text);
        Self {
            command_id,
            message_id,
            command,
        }
    }
}

impl ChatRunHost {
    /// Delivers `text` to `agent_run_id`'s thread once per `key`.
    pub(crate) async fn deliver_keyed(
        &self,
        agent_run_id: &str,
        text: &str,
        key: &str,
    ) -> Result<Delivery, RunHostError> {
        if let Some(delivery) = self.recorded_delivery(agent_run_id, key).await? {
            return Ok(delivery);
        }
        let endpoint = self.checked_endpoint().await?;
        let thread_id = self.live_thread(agent_run_id).await?;
        wait_for_idle(&endpoint, &thread_id, idle_bound()).await?;
        let message = KeyedMessage::new(&thread_id, text, dispatch_message);
        self.send_keyed(&endpoint, agent_run_id, thread_id, message, key)
            .await
    }

    /// What `key` was already answered, if it has a row.
    pub(crate) async fn recorded_delivery(
        &self,
        agent_run_id: &str,
        key: &str,
    ) -> Result<Option<Delivery>, RunHostError> {
        Ok(
            CommandJournal::dispatch_for_key(&self.database, agent_run_id, key)
                .await
                .map_err(storage)?
                .map(|command| recorded(&command)),
        )
    }

    /// Journals `message` under `key`, sends it and settles the answer. A key
    /// another call journaled first answers from that row.
    pub(crate) async fn send_keyed(
        &self,
        endpoint: &SupervisedEndpoint,
        agent_run_id: &str,
        thread_id: String,
        message: KeyedMessage,
        key: &str,
    ) -> Result<Delivery, RunHostError> {
        let KeyedMessage {
            command_id,
            message_id,
            command,
        } = message;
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
        let Ok(connection) = self.access.open_connection(endpoint).await else {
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
    pub(crate) async fn live_thread(&self, agent_run_id: &str) -> Result<String, RunHostError> {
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
                return Ok(());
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
