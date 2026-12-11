//! Match a destination's Move receipt against the exact source request.

use ticketry_runs::BoardChatMove;
use uuid::Uuid;

use super::{
    board_commands::move_code::ConfirmedMoveCode,
    board_move_command::MoveResult,
    board_move_destination::FinishMove,
    board_move_source_journal::{SourceChat, SourceMovePlan},
};

pub(super) fn moved(receipt: &BoardChatMove, source_retired: bool) -> MoveResult {
    MoveResult::Moved {
        destination_run_id: receipt.destination.run_id.clone(),
        destination_mac_id: receipt.destination.mac_id.clone(),
        source_retired,
    }
}

pub(super) fn matches_scope(permit: &ConfirmedMoveCode, receipt: &BoardChatMove) -> bool {
    Uuid::parse_str(&permit.scope.operation_id).ok() == Some(receipt.operation_id)
        && same_id(&receipt.issue_id, &permit.scope.task_id)
        && receipt.source.mac_id == permit.source_mac
        && same_id(&receipt.source.run_id, &permit.scope.source_run_id)
        && receipt.source.environment_id == permit.source_environment
        && receipt.destination.mac_id == permit.destination_mac
        && receipt.destination.environment_id == permit.destination_environment
}

pub(super) fn accepts_receipt(plan: &SourceMovePlan, receipt: &BoardChatMove) -> bool {
    let Some(source) = &plan.source else {
        return false;
    };
    let expected = finish_request(&plan.permit, source);
    matches_scope(&plan.permit, receipt)
        && expected.destination_run_id().as_deref() == Ok(receipt.destination.run_id.as_str())
        && receipt.source.thread_id == source.thread_id
        && receipt.workflow_chat == source.workflow_chat
        && receipt.destination.thread_id != receipt.source.thread_id
        && !receipt.destination.thread_id.trim().is_empty()
        && receipt.destination.thread_id.len() <= 128
        && !receipt.destination.thread_id.chars().any(char::is_control)
}

pub(super) fn finish_request(permit: &ConfirmedMoveCode, source: &SourceChat) -> FinishMove {
    FinishMove {
        permit: permit.clone(),
        source_thread_id: source.thread_id.clone(),
        workflow_chat: source.workflow_chat,
    }
}

fn same_id(left: &str, right: &str) -> bool {
    Uuid::parse_str(left).is_ok_and(|left| Uuid::parse_str(right).ok() == Some(left))
}
