//! Prepare and verify the destination of one explicitly authorized Board Move.

use serde::{Deserialize, Serialize};
use ticketry_launch::CreateTerminalSession;
use ticketry_runs::{
    refuse_fresh_board_chat_move_before_launch, settle_fresh_board_chat_move, BoardChatMove,
    BoardChatMoveEndpoint, FreshBoardChatMoveState,
};
use ticketry_settings::RemoteLaunchRefusal;
use ticketry_workspace_runtime::MoveCodeError;
use uuid::Uuid;

mod launch;

use super::board_commands::{
    move_code::{
        ConfirmedBy, ConfirmedMoveCode, MoveCodePermitStore, MoveCodeReceiver,
        SourceMoveAcknowledgement,
    },
    BoardCommandRuntime,
};

pub(super) async fn prepare(
    runtime: BoardCommandRuntime<'_>,
    peer: &str,
    source_environment: &str,
    permit: &ConfirmedMoveCode,
) -> Result<(), MoveCodeError> {
    if peer != permit.source_mac
        || source_environment != permit.source_environment
        || runtime.local_mac != permit.destination_mac
        || runtime.environment != permit.destination_environment
    {
        return Err(MoveCodeError::InvalidRequest);
    }
    let worktrees = runtime
        .worktrees
        .ok_or(MoveCodeError::CheckoutUnavailable)?;
    let permits = MoveCodePermitStore::new(runtime.data_directory);
    let existing = permits.load(&permit.scope.operation_id).map_err(invalid)?;
    if existing.as_ref() != Some(permit) {
        if existing.is_some() || permit.confirmed_by != ConfirmedBy::Source {
            return Err(MoveCodeError::InvalidRequest);
        }
        ticketry_settings::require_remote_launch_consent(runtime.database)
            .await
            .map_err(|refusal| match refusal {
                RemoteLaunchRefusal::NotAccepted => MoveCodeError::RemoteLaunchNotAccepted,
                RemoteLaunchRefusal::PreferenceUnavailable => {
                    MoveCodeError::RemoteLaunchPreferenceUnavailable
                }
            })?;
        let requester = ticketry_settings::board_actor_for_mac(runtime.database, peer)
            .await
            .map_err(invalid)?
            .ok_or(MoveCodeError::InvalidRequest)?;
        if uuid::Uuid::parse_str(&requester.person_id).ok()
            != uuid::Uuid::parse_str(&permit.scope.requester_person_id).ok()
        {
            return Err(MoveCodeError::InvalidRequest);
        }
        let acknowledgement = SourceMoveAcknowledgement::from_authenticated_prepare(
            permit.clone(),
            peer,
            source_environment,
        )
        .map_err(invalid)?;
        permits
            .record_acknowledged_send_to(permit, &acknowledgement)
            .map_err(invalid)?;
    }
    let receiver = MoveCodeReceiver {
        permits: &permits,
        worktrees,
        source_environment,
        destination_environment: runtime.environment,
    };
    receiver
        .authorize(runtime.database, peer, &permit.scope)
        .await?;
    if permits.applied_transfer(permit).map_err(invalid)?.is_none() {
        receiver
            .require_live_source(runtime.database, permit)
            .await?;
        worktrees
            .move_repository_root(&permit.scope.task_id)
            .await?;
    }
    Ok(())
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct FinishMove {
    pub(super) permit: ConfirmedMoveCode,
    pub(super) source_thread_id: String,
    pub(super) workflow_chat: bool,
}

impl FinishMove {
    fn operation_id(&self) -> Result<Uuid, MoveCodeError> {
        Uuid::parse_str(&self.permit.scope.operation_id).map_err(invalid)
    }

    fn launch_key(&self) -> Result<String, MoveCodeError> {
        Ok(Uuid::new_v5(&self.operation_id()?, b"ticketry-board-fresh-chat").to_string())
    }

    pub(super) fn destination_run_id(&self) -> Result<String, MoveCodeError> {
        Ok(CreateTerminalSession::run_id_for_request(
            &self.launch_key()?,
        ))
    }

    fn movement(&self) -> Result<BoardChatMove, MoveCodeError> {
        let permit = &self.permit;
        let source_run_id = Uuid::parse_str(&permit.scope.source_run_id).map_err(invalid)?;
        if self.source_thread_id.trim().is_empty()
            || self.source_thread_id.len() > 128
            || self.source_thread_id.chars().any(char::is_control)
        {
            return Err(MoveCodeError::InvalidRequest);
        }
        Ok(BoardChatMove {
            operation_id: self.operation_id()?,
            issue_id: permit.scope.task_id.clone(),
            source: BoardChatMoveEndpoint {
                mac_id: permit.source_mac.clone(),
                run_id: source_run_id.simple().to_string(),
                environment_id: permit.source_environment.clone(),
                thread_id: self.source_thread_id.clone(),
            },
            destination: BoardChatMoveEndpoint {
                mac_id: permit.destination_mac.clone(),
                run_id: self.destination_run_id()?,
                environment_id: permit.destination_environment.clone(),
                thread_id: String::new(),
            },
            workflow_chat: self.workflow_chat,
        })
    }
}

/// A failure is definitive once the destination has durably fenced the
/// operation from launching or settled a launch that had already begun.
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", content = "message", rename_all = "snake_case")]
pub(super) enum FinishMoveFailure {
    Unconfirmed(String),
    LaunchFailed,
    BeforeLaunch(String),
}

impl From<String> for FinishMoveFailure {
    fn from(message: String) -> Self {
        Self::Unconfirmed(message)
    }
}

impl From<&str> for FinishMoveFailure {
    fn from(message: &str) -> Self {
        Self::Unconfirmed(message.to_owned())
    }
}

pub(super) async fn read_receipt(
    runtime: BoardCommandRuntime<'_>,
    peer: &str,
    source_environment: &str,
    request: FinishMove,
) -> Result<Option<BoardChatMove>, FinishMoveFailure> {
    let permits = MoveCodePermitStore::new(runtime.data_directory);
    authorize_finish(runtime, &permits, peer, source_environment, &request.permit).await?;
    let movement = request.movement().map_err(display)?;
    match settle_fresh_board_chat_move(runtime.database, &movement)
        .await
        .map_err(|_| "This Mac could not verify its destination receipt.")?
    {
        FreshBoardChatMoveState::Settled(receipt) => Ok(Some(receipt)),
        FreshBoardChatMoveState::Failed => Err(FinishMoveFailure::LaunchFailed),
        FreshBoardChatMoveState::FailedBeforeLaunch(reason) => {
            Err(FinishMoveFailure::BeforeLaunch(reason))
        }
        FreshBoardChatMoveState::Unreserved | FreshBoardChatMoveState::Pending => Ok(None),
    }
}

pub(super) async fn finish(
    runtime: BoardCommandRuntime<'_>,
    peer: &str,
    source_environment: &str,
    request: FinishMove,
) -> Result<BoardChatMove, FinishMoveFailure> {
    let permit = &request.permit;
    let unavailable = "This Mac could not verify the destination chat and checkout.";
    let pending = "The destination chat is awaiting launch confirmation.";
    let permits = MoveCodePermitStore::new(runtime.data_directory);
    let receiver = authorize_finish(runtime, &permits, peer, source_environment, permit).await?;
    let movement = request.movement().map_err(display)?;
    match settle_fresh_board_chat_move(runtime.database, &movement)
        .await
        .map_err(|_| unavailable)?
    {
        FreshBoardChatMoveState::Settled(receipt) => return Ok(receipt),
        FreshBoardChatMoveState::Failed => return Err(FinishMoveFailure::LaunchFailed),
        FreshBoardChatMoveState::FailedBeforeLaunch(reason) => {
            return Err(FinishMoveFailure::BeforeLaunch(reason))
        }
        FreshBoardChatMoveState::Pending => return Err(pending.into()),
        FreshBoardChatMoveState::Unreserved => {}
    }
    let start: Result<(), String> = async {
        receiver
            .require_live_source(runtime.database, permit)
            .await
            .map_err(display)?;
        let code = permits
            .applied_transfer(permit)
            .map_err(|_| unavailable)?
            .ok_or(unavailable)?;
        launch::start(runtime, receiver.worktrees, &code, &movement, &request).await
    }
    .await;
    let state = match start {
        Ok(()) => settle_fresh_board_chat_move(runtime.database, &movement).await,
        Err(reason) => {
            refuse_fresh_board_chat_move_before_launch(runtime.database, &movement, &reason).await
        }
    }
    .map_err(|_| unavailable)?;
    match state {
        FreshBoardChatMoveState::Settled(receipt) => Ok(receipt),
        FreshBoardChatMoveState::Failed => Err(FinishMoveFailure::LaunchFailed),
        FreshBoardChatMoveState::FailedBeforeLaunch(reason) => {
            Err(FinishMoveFailure::BeforeLaunch(reason))
        }
        FreshBoardChatMoveState::Unreserved | FreshBoardChatMoveState::Pending => {
            Err(pending.into())
        }
    }
}

async fn authorize_finish<'a>(
    runtime: BoardCommandRuntime<'a>,
    permits: &'a MoveCodePermitStore<'a>,
    peer: &str,
    source_environment: &'a str,
    permit: &ConfirmedMoveCode,
) -> Result<MoveCodeReceiver<'a>, String> {
    let unavailable = "This Mac could not verify the destination Move permit.";
    let receiver = MoveCodeReceiver {
        permits,
        worktrees: runtime.worktrees.ok_or(unavailable)?,
        source_environment,
        destination_environment: runtime.environment,
    };
    if receiver
        .authorize(runtime.database, peer, &permit.scope)
        .await
        .map_err(display)?
        != *permit
    {
        return Err(unavailable.into());
    }
    Ok(receiver)
}

fn invalid(_error: impl std::fmt::Display) -> MoveCodeError {
    MoveCodeError::InvalidRequest
}

fn display(error: MoveCodeError) -> String {
    error.to_string()
}

#[cfg(test)]
#[path = "board_move_routing/mod.rs"]
mod routing_tests;
