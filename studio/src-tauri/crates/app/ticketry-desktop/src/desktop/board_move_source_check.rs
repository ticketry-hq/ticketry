//! Verify a Move request's author and the source checkout before any Move.

use ticketry_workspace_runtime::MoveCodeError;

use super::board_commands::{
    move_code::{BoardMoveCodePeer, ConfirmedBy, ConfirmedMoveCode},
    BoardCommandRuntime,
};

pub(super) async fn check_source(
    runtime: BoardCommandRuntime<'_>,
    requester_mac: &str,
    permit: &ConfirmedMoveCode,
) -> Result<(), MoveCodeError> {
    if !authorized_request(runtime, requester_mac, permit) {
        return Err(MoveCodeError::InvalidRequest);
    }
    let peer = BoardMoveCodePeer {
        permit,
        database: runtime.database,
        data_directory: runtime.data_directory,
        host: runtime.host,
        environment: runtime.environment,
        journal: None,
    };
    peer.authorize(&permit.scope.task_id).await?;
    let worktrees = runtime
        .worktrees
        .ok_or(MoveCodeError::CheckoutUnavailable)?;
    let checkout = worktrees
        .observe_move_worktree_code(&permit.scope.task_id)
        .await?;
    if !checkout.worktree_present || checkout.head.is_none() || checkout.branch.is_none() {
        return Err(MoveCodeError::CheckoutUnavailable);
    }
    if checkout.repository.is_none() {
        return Err(MoveCodeError::MissingRemote);
    }
    // Presence of a remote is not enough: a push failure would otherwise
    // surface only after the person confirms the Move.
    worktrees.check_move_push(&permit.scope.task_id).await
}

pub(super) fn authorized_request(
    runtime: BoardCommandRuntime<'_>,
    requester_mac: &str,
    permit: &ConfirmedMoveCode,
) -> bool {
    requester_mac == confirming_mac(permit)
        && runtime.local_mac == permit.source_mac
        && runtime.environment == permit.source_environment
}

pub(super) fn confirming_mac(permit: &ConfirmedMoveCode) -> &str {
    match permit.confirmed_by {
        ConfirmedBy::Source => &permit.source_mac,
        ConfirmedBy::Destination => &permit.destination_mac,
    }
}
