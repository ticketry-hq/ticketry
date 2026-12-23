//! Sending a ticket run's launch under its lease: fence, save both payloads,
//! mint the run's grant, register its server, `thread.create` into the task
//! worktree, then the first message, each T3 step behind a fence.
//!
//! A lost lease sends nothing more and leaves the effect to recovery. An
//! ended run (seen by a fence, a grant refused for a run that has ended, or
//! a step whose row the end rejected meanwhile) has whatever was created
//! interrupted and the effect settled `run_ended_before_launch` under the
//! held lease. A grant that could not be issued for a live run stops the
//! launch pending. A step whose row is already accepted, resent after a
//! crash, goes on. Recovery (`launch_recovery_ticket.rs`) resumes from the
//! same steps with the saved ids. Conversations keep `send_launch` (Phase 2
//! D-13).

use serde_json::Value;
use ticketry_launch::{ChatStartRequest, RunHostError};

use crate::chat_endpoint::{ChatEndpoint, SupervisedEndpoint};
use crate::command_journal::{CommandJournal, LaunchSteps, PayloadSave};
use crate::launch_fence::{chat_lease_seconds, pass_fence, Fence};
use crate::launch_participant::{launch_inputs, TICKET_SCOPE};
use crate::launch_send::{pending, storage};
use crate::launch_service::ChatRunHost;
use crate::launch_settlement::settle_failed;
use crate::model_selection::model_selection;
use crate::provider_account::{account_for, AccountError};
use crate::rpc_connection::{RpcConnection, RpcError};
use crate::run_cleanup::stop_thread_work;
use crate::run_servers::server_for_run;
use crate::run_threads::has_ended;
use crate::t3_project::{ensure_project, ProjectError};
use crate::thread_projection::{read_projection, ProjectionRead};

pub(crate) const RUN_ENDED_CODE: &str = "run_ended_before_launch";

/// One leased ticket launch being sent or recovered.
pub(crate) struct TicketSend<'a> {
    pub(crate) host: &'a ChatRunHost,
    pub(crate) endpoint: &'a SupervisedEndpoint,
    pub(crate) connection: RpcConnection,
    pub(crate) effect_id: &'a str,
    pub(crate) lease_owner: &'a str,
    pub(crate) steps: &'a LaunchSteps,
    pub(crate) server: String,
    pub(crate) folder: String,
}

/// What one step did when it did not fail outright.
pub(crate) enum Step {
    Done,
    /// Stopped: the lease is lost, or the run ended and the launch settled.
    Stopped(RunHostError),
}

impl Step {
    /// `Ok` to go on to the next step; a stop becomes the launch's answer.
    pub(crate) fn proceed(self) -> Result<(), RunHostError> {
        match self {
            Step::Done => Ok(()),
            Step::Stopped(stopped) => Err(stopped),
        }
    }
}

impl<'a> TicketSend<'a> {
    pub(crate) fn agent_run_id(&self) -> &str {
        &self.steps.create.agent_run_id
    }

    /// Opens the connection and reads the run's server name.
    pub(crate) async fn open(
        host: &'a ChatRunHost,
        endpoint: &'a SupervisedEndpoint,
        effect_id: &'a str,
        lease_owner: &'a str,
        steps: &'a LaunchSteps,
        folder: String,
    ) -> Result<TicketSend<'a>, RunHostError> {
        let server = server_for_run(&host.database, &steps.create.agent_run_id)
            .await
            .map_err(storage)?
            .ok_or_else(|| storage("The ticket launch has no run server."))?;
        let connection = host
            .access
            .open_connection(endpoint)
            .await
            .map_err(pending)?;
        Ok(Self {
            host,
            endpoint,
            connection,
            effect_id,
            lease_owner,
            steps,
            server,
            folder,
        })
    }

    /// Renews the lease and checks the run; `Stopped` once the launch is
    /// either left to recovery or settled for the run's end.
    pub(crate) async fn fence(&self, created: bool) -> Result<Step, RunHostError> {
        match pass_fence(
            &self.host.runs,
            &self.host.database,
            self.steps,
            self.effect_id,
            self.lease_owner,
            chat_lease_seconds(),
        )
        .await?
        {
            Fence::Held => Ok(Step::Done),
            Fence::Lost => Ok(Step::Stopped(pending("the launch lease is no longer held"))),
            Fence::RunEnded => self.ended(created).await.map(Step::Stopped),
        }
    }

    /// The run ended: interrupt what the thread runs, then settle the launch
    /// under the held lease without changing the run's outcome.
    pub(crate) async fn ended(&self, created: bool) -> Result<RunHostError, RunHostError> {
        let cleaned = if created {
            stop_thread_work(self.host, self.endpoint, self.agent_run_id()).await == Some(true)
        } else {
            true
        };
        let message = "The run ended before its launch was sent.".to_owned();
        if has_ended(&self.host.database, self.agent_run_id())
            .await
            .map_err(storage)?
        {
            ticketry_runs::end_chat_run(
                &self.host.database,
                self.agent_run_id(),
                ticketry_runs::EndOfLifeOrigin::Unattributed,
                Some(self.lease_owner),
            )
            .await
            .map_err(storage)?;
            return Ok(RunHostError::Rejected { message });
        }
        settle_failed(
            &self.host.runs,
            self.effect_id,
            self.lease_owner,
            RUN_ENDED_CODE,
            &message,
            cleaned,
        )
        .await?;
        Ok(RunHostError::Rejected { message })
    }

    /// T3 or the material refused: both rows rejected, the effect failed.
    pub(crate) async fn refuse(&self, code: &str, message: String) -> RunHostError {
        for command in [&self.steps.create, &self.steps.first_message] {
            let _ =
                CommandJournal::mark_rejected(&self.host.database, &command.command_id, &message)
                    .await;
        }
        match settle_failed(
            &self.host.runs,
            self.effect_id,
            self.lease_owner,
            code,
            &message,
            true,
        )
        .await
        {
            Ok(()) => RunHostError::Rejected { message },
            Err(error) => error,
        }
    }

    /// Sends one journaled step's payload and records the answer. `false`
    /// when the end rejected the row before the answer was recorded; a row
    /// already accepted (the step resent after a crash) is `true`.
    async fn send_step(
        &self,
        command_id: &str,
        payload: Value,
    ) -> Result<Result<bool, RunHostError>, RunHostError> {
        let tag = crate::orchestration_commands::DISPATCH_COMMAND;
        let reply = match self.connection.call(tag, payload).await {
            Ok(reply) => reply,
            Err(RpcError::Rejected { tag, message }) => {
                return Ok(Err(self
                    .refuse("chat_launch_rejected", format!("{tag}: {message}"))
                    .await))
            }
            Err(error) => return Err(pending(error)),
        };
        // A test may drop the reply here, as a crash after T3 accepted would.
        self.host.after_reply().await?;
        let sequence = reply.get("sequence").and_then(Value::as_i64);
        let database = &self.host.database;
        if CommandJournal::mark_accepted(database, command_id, sequence)
            .await
            .map_err(storage)?
        {
            return Ok(Ok(true));
        }
        CommandJournal::is_accepted(database, command_id)
            .await
            .map(Ok)
            .map_err(storage)
    }

    /// `thread.create` with the saved command; an end meanwhile stops here.
    pub(crate) async fn send_create(&self, payload: Value) -> Result<Step, RunHostError> {
        match self
            .send_step(&self.steps.create.command_id, payload)
            .await?
        {
            Ok(true) => Ok(Step::Done),
            Ok(false) => self.ended(true).await.map(Step::Stopped),
            Err(refused) => Ok(Step::Stopped(refused)),
        }
    }

    /// The first `message.dispatch` with the saved ids.
    pub(crate) async fn send_first_message(&self, payload: Value) -> Result<Step, RunHostError> {
        let effect = self
            .host
            .runs
            .effects()
            .effects()
            .find(self.effect_id)
            .await
            .map_err(storage)?
            .ok_or_else(|| storage("The launch effect is missing."))?;
        if ticketry_runs::board_launch_start_refusal(&self.host.database, &effect.request_id)
            .await
            .map_err(|_| pending("Board launch authority could not be checked"))?
            .is_some()
        {
            return Err(pending("the Board no longer authorizes the first message"));
        }
        match self
            .send_step(&self.steps.first_message.command_id, payload)
            .await?
        {
            Ok(true) => Ok(Step::Done),
            Ok(false) => self.ended(true).await.map(Step::Stopped),
            Err(refused) => Ok(Step::Stopped(refused)),
        }
    }

    /// Reads the thread back and settles: started in the worktree, else
    /// interrupted and failed `chat_folder_mismatch`.
    pub(crate) async fn settle(&self, adopted: bool) -> Result<(), RunHostError> {
        let thread_id = &self.steps.create.thread_id;
        let projection = match read_projection(
            self.endpoint.origin(),
            &self.endpoint.bearer_token(),
            thread_id,
        )
        .await
        {
            ProjectionRead::Present(projection) => projection,
            _ => return Err(pending("The launched thread could not be read back.")),
        };
        self.host
            .settle_present(
                &self.connection,
                self.effect_id,
                self.lease_owner,
                self.agent_run_id(),
                thread_id,
                &self.folder,
                &projection,
                adopted,
            )
            .await
    }
}

/// The saved payload of a step, if the sender saved one.
pub(crate) fn saved_payload(payload: Option<&str>) -> Option<Value> {
    payload.and_then(|payload| serde_json::from_str(payload).ok())
}

/// Sends a prepared, leased ticket launch.
pub(crate) async fn send_ticket_launch(
    host: &ChatRunHost,
    endpoint: &SupervisedEndpoint,
    request: &ChatStartRequest,
    steps: &LaunchSteps,
) -> Result<(), RunHostError> {
    let authority = host
        .ticket_authority
        .as_ref()
        .ok_or(RunHostError::Unavailable)?;
    let ticket = request
        .ticket
        .as_ref()
        .ok_or_else(|| storage("A ticket launch needs its ticket material."))?;
    let send = TicketSend::open(
        host,
        endpoint,
        &request.effect_id,
        &request.lease_owner,
        steps,
        request.worktree_path.clone(),
    )
    .await?;
    send.fence(false).await?.proceed()?;
    let inputs = launch_inputs(&host.database, &request.agent_run_id)
        .await
        .map_err(storage)?;
    if steps.create.payload_digest != inputs.ticket_digest(TICKET_SCOPE, &send.server) {
        let message = "The launch no longer matches what was journaled.".to_owned();
        return Err(send.refuse("chat_launch_changed", message).await);
    }
    let mut selection = match model_selection(
        &inputs.provider,
        inputs.model.as_deref(),
        ticket.reasoning.as_deref(),
    ) {
        Ok(selection) => selection,
        Err(error) => {
            let message = format!("The chat host cannot run {}.", error.provider);
            return Err(send.refuse("chat_provider_unsupported", message).await);
        }
    };
    // The project is the owner checkout's, so the create payload carries it.
    let project = match ensure_project(
        endpoint.origin(),
        &endpoint.bearer_token(),
        endpoint.environment_id(),
        &ticket.repository_root,
    )
    .await
    {
        Ok(project) => project,
        Err(ProjectError::Transport(message)) => return Err(pending(message)),
        Err(ProjectError::Rejected(message)) => {
            return Err(send.refuse("chat_project_rejected", message).await)
        }
    };
    selection.instance_id = match account_for(
        &send.connection,
        &project,
        selection.provider,
        ticket.account.as_ref(),
    )
    .await
    {
        Ok(account) => account,
        Err(AccountError::Transport(error)) => return Err(pending(error)),
        Err(AccountError::AllOff(message)) => {
            return Err(send.refuse("chat_provider_disabled", message).await)
        }
        Err(AccountError::ChosenUnavailable(message)) => {
            return Err(send.refuse("chat_account_unavailable", message).await)
        }
    };
    let (create, first_message) = payloads(&send, ticket, &project, &selection, &inputs.prompt);
    match save_payloads(&send, &create, &first_message).await? {
        PayloadSave::Conflict => {
            let message = "The launch no longer matches what was journaled.".to_owned();
            return Err(send.refuse("chat_launch_changed", message).await);
        }
        PayloadSave::NotPending => return Err(send.ended(false).await?),
        PayloadSave::Saved | PayloadSave::Unchanged => {}
    }
    match send.register_server(authority).await? {
        ServerStep::Registered => {}
        ServerStep::RunEnded(stopped)
        | ServerStep::Refused(stopped)
        | ServerStep::NoGrant(stopped) => return Err(stopped),
    }
    send.fence(false).await?.proceed()?;
    send.send_create(create).await?.proceed()?;
    send.fence(true).await?.proceed()?;
    send.send_first_message(first_message).await?.proceed()?;
    send.settle(false).await
}

#[path = "ticket_launch_payloads.rs"]
mod payloads;
use payloads::{payloads, save_payloads};

#[path = "ticket_launch_server.rs"]
mod server;
pub(crate) use server::ServerStep;

#[cfg(test)]
#[path = "ticket_launch_tests.rs"]
mod tests;
