//! Advance an approved Move to a fresh chat while retaining the original thread.

use ticketry_runs::{BoardChatMove, RunsPersistenceErrorCode};
use ticketry_workspace_runtime::MoveCodeError;
use uuid::Uuid;

use super::{
    board_commands::{
        move_code::{BoardMoveCodePeer, ConfirmedBy, ConfirmedMoveCode},
        BoardCommand, BoardCommandOutcome, BoardCommandRuntime,
    },
    board_move_command::MoveResult,
    board_move_destination::{FinishMove, FinishMoveFailure},
    board_move_source_journal::{SourceChat, SourceMoveJournal, SourceMovePlan},
};

pub(super) async fn execute(
    runtime: BoardCommandRuntime<'_>,
    requester_mac: &str,
    permit: ConfirmedMoveCode,
) -> MoveResult {
    if !authorized_request(runtime, requester_mac, &permit) {
        return MoveResult::refused("The author of this Move could not be verified.");
    }
    let Ok(operation_id) = Uuid::parse_str(&permit.scope.operation_id) else {
        return MoveResult::refused("This Move has an invalid request identity.");
    };
    if Uuid::parse_str(&permit.scope.source_run_id).is_err() {
        return MoveResult::refused("Ticketry could not verify the original chat.");
    }
    let journal = match SourceMoveJournal::lock(runtime.data_directory, &permit) {
        Ok(journal) => journal,
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => return MoveResult::Pending,
        Err(_) => return MoveResult::refused("This Mac could not reserve the ticket for Move."),
    };
    match ticketry_runs::board_chat_move_receipt(runtime.database, operation_id).await {
        Ok(Some(receipt)) => {
            if !matches_scope(&permit, &receipt) {
                return MoveResult::refused("This Move already belongs to a different chat.");
            }
            if matches!(journal.load(&permit), Ok(Some(_))) {
                let _ = journal.clear();
            }
            return moved(&receipt, true);
        }
        Ok(None) => {}
        Err(_) => return MoveResult::Pending,
    }
    match journal.load_unretired(&permit) {
        Ok(Some(plan)) => {
            let Some(receipt) = plan
                .receipt
                .as_ref()
                .filter(|receipt| accepts_receipt(&plan, receipt))
            else {
                return MoveResult::Pending;
            };
            if matches!(journal.load(&permit), Ok(Some(_))) {
                let _ = journal.clear();
            }
            return moved(receipt, false);
        }
        Ok(None) => {}
        Err(_) => return MoveResult::Pending,
    }
    let mut plan = match journal.load(&permit) {
        Ok(Some(plan)) => plan,
        Ok(None) => SourceMovePlan {
            permit,
            code: None,
            source: None,
            receipt: None,
        },
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
            return MoveResult::refused("A different Move is already pending for this ticket.");
        }
        Err(_) => return MoveResult::Pending,
    };
    let result = advance(runtime, &journal, &mut plan).await;
    if !matches!(result, MoveResult::Pending) {
        let _ = journal.clear();
    }
    result
}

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

fn authorized_request(
    runtime: BoardCommandRuntime<'_>,
    requester_mac: &str,
    permit: &ConfirmedMoveCode,
) -> bool {
    requester_mac == confirming_mac(permit)
        && runtime.local_mac == permit.source_mac
        && runtime.environment == permit.source_environment
}

fn confirming_mac(permit: &ConfirmedMoveCode) -> &str {
    match permit.confirmed_by {
        ConfirmedBy::Source => &permit.source_mac,
        ConfirmedBy::Destination => &permit.destination_mac,
    }
}

async fn advance(
    runtime: BoardCommandRuntime<'_>,
    journal: &SourceMoveJournal,
    plan: &mut SourceMovePlan,
) -> MoveResult {
    if let Some(receipt) = &plan.receipt {
        return settle_source(runtime, journal, plan, receipt).await;
    }
    let Some(worktrees) = runtime.worktrees else {
        return MoveResult::Pending;
    };
    let permit = &plan.permit;
    let peer = BoardMoveCodePeer {
        permit,
        database: runtime.database,
        data_directory: runtime.data_directory,
        host: runtime.host,
        environment: runtime.environment,
        journal: Some(journal),
    };

    if plan.code.is_none() && plan.source.is_none() {
        if let Err(error) = peer.authorize(&permit.scope.task_id).await {
            return before_code_error(runtime, journal, permit, error).await;
        }
        match peer
            .request(BoardCommand::PrepareMoveDestination(permit.clone()))
            .await
        {
            Ok(BoardCommandOutcome::MoveDestinationPrepared(Ok(()))) => {}
            Ok(BoardCommandOutcome::MoveDestinationPrepared(Err(error))) => {
                return before_code_error(runtime, journal, permit, error).await;
            }
            _ => return MoveResult::Pending,
        }
        if journal.save(plan).is_err() {
            return MoveResult::Pending;
        }
        match peer.transfer(worktrees).await {
            Ok(code) => plan.code = Some(code),
            Err(error) => return before_code_error(runtime, journal, permit, error).await,
        }
        if journal.save(plan).is_err() {
            return MoveResult::Pending;
        }
    }

    // A dropped reply can leave a settled destination even if the checkout
    // later changes. Read the receipt without giving permission to launch.
    if let Some(source) = &plan.source {
        match peer
            .request(BoardCommand::ReadMoveDestinationReceipt(finish_request(
                permit, source,
            )))
            .await
        {
            Ok(BoardCommandOutcome::MoveDestinationReceipt(Ok(Some(receipt)))) => {
                return settle_source(runtime, journal, plan, &receipt).await;
            }
            Ok(BoardCommandOutcome::MoveDestinationReceipt(Ok(None))) => {}
            Ok(BoardCommandOutcome::MoveDestinationReceipt(Err(
                FinishMoveFailure::LaunchFailed,
            ))) => {
                return destination_launch_failed();
            }
            Ok(BoardCommandOutcome::MoveDestinationReceipt(Err(
                FinishMoveFailure::BeforeLaunch(reason),
            ))) => {
                return destination_refused(reason);
            }
            _ => return MoveResult::Pending,
        }
    }

    // A retry may still be the first request the destination sees. Check the
    // exact source and its checkout again before sending one that can launch.
    let Some(code) = &plan.code else {
        return MoveResult::Pending;
    };
    if let Err(error) = worktrees.verified_move_checkout(code).await {
        return if plan.source.is_some() {
            MoveResult::Pending
        } else {
            code_error(runtime, permit, error, true).await
        };
    }
    let run = match peer.authorize(&permit.scope.task_id).await {
        Ok(run) => run,
        Err(_) if plan.source.is_some() => return MoveResult::Pending,
        Err(error) => return code_error(runtime, permit, error, true).await,
    };
    let Some(thread_id) = run.t3_thread_id else {
        return MoveResult::Pending;
    };
    let source = SourceChat {
        thread_id,
        workflow_chat: run.workflow_chat,
    };
    match &plan.source {
        Some(expected) if expected != &source => return MoveResult::Pending,
        Some(_) => {}
        None => {
            plan.source = Some(source.clone());
            if journal.save(plan).is_err() {
                return MoveResult::Pending;
            }
        }
    }
    let finish = finish_request(permit, &source);
    match peer
        .request(BoardCommand::FinishMoveDestination(finish))
        .await
    {
        Ok(BoardCommandOutcome::MoveDestinationFinished(Ok(receipt))) => {
            settle_source(runtime, journal, plan, &receipt).await
        }
        Ok(BoardCommandOutcome::MoveDestinationFinished(Err(FinishMoveFailure::LaunchFailed))) => {
            destination_launch_failed()
        }
        Ok(BoardCommandOutcome::MoveDestinationFinished(Err(FinishMoveFailure::BeforeLaunch(
            reason,
        )))) => destination_refused(reason),
        _ => MoveResult::Pending,
    }
}

fn destination_launch_failed() -> MoveResult {
    destination_refused(
        "The new chat failed to start. Check the provider on the destination Mac before starting another Move.".into(),
    )
}

fn destination_refused(reason: String) -> MoveResult {
    MoveResult::Refused {
        reason,
        code_copied: true,
        retry_same_operation: false,
    }
}

async fn settle_source(
    runtime: BoardCommandRuntime<'_>,
    journal: &SourceMoveJournal,
    plan: &SourceMovePlan,
    receipt: &BoardChatMove,
) -> MoveResult {
    if !accepts_receipt(plan, receipt) {
        return MoveResult::Pending;
    }
    if plan.receipt.is_none() {
        let saved = SourceMovePlan {
            receipt: Some(receipt.clone()),
            ..plan.clone()
        };
        if journal.save(&saved).is_err() {
            return MoveResult::Pending;
        }
    }
    // Only a still-live source needs a current idle observation. The
    // transaction also handles an independent End or Close during the request.
    let source_idle = matches!(
        runtime
            .host
            .board_thread_is_idle(runtime.environment, &receipt.source.thread_id)
            .await,
        Ok(true)
    );
    let requester = (
        confirming_mac(&plan.permit),
        plan.permit.scope.requester_person_id.as_str(),
    );
    match ticketry_runs::finish_source_board_chat_move(
        runtime.database,
        receipt,
        requester,
        source_idle,
    )
    .await
    {
        Ok(()) => moved(receipt, true),
        Err(error) if error.code() == RunsPersistenceErrorCode::Unauthorized => {
            let saved = SourceMovePlan {
                receipt: Some(receipt.clone()),
                ..plan.clone()
            };
            if journal.save_unretired(&saved).is_err() {
                return MoveResult::Pending;
            }
            moved(receipt, false)
        }
        Err(_) => MoveResult::Pending,
    }
}

fn moved(receipt: &BoardChatMove, source_retired: bool) -> MoveResult {
    MoveResult::Moved {
        destination_run_id: receipt.destination.run_id.clone(),
        destination_mac_id: receipt.destination.mac_id.clone(),
        source_retired,
    }
}

fn matches_scope(permit: &ConfirmedMoveCode, receipt: &BoardChatMove) -> bool {
    Uuid::parse_str(&permit.scope.operation_id).ok() == Some(receipt.operation_id)
        && same_id(&receipt.issue_id, &permit.scope.task_id)
        && receipt.source.mac_id == permit.source_mac
        && same_id(&receipt.source.run_id, &permit.scope.source_run_id)
        && receipt.source.environment_id == permit.source_environment
        && receipt.destination.mac_id == permit.destination_mac
        && receipt.destination.environment_id == permit.destination_environment
}

fn accepts_receipt(plan: &SourceMovePlan, receipt: &BoardChatMove) -> bool {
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

fn finish_request(permit: &ConfirmedMoveCode, source: &SourceChat) -> FinishMove {
    FinishMove {
        permit: permit.clone(),
        source_thread_id: source.thread_id.clone(),
        workflow_chat: source.workflow_chat,
    }
}

async fn before_code_error(
    runtime: BoardCommandRuntime<'_>,
    journal: &SourceMoveJournal,
    permit: &ConfirmedMoveCode,
    error: MoveCodeError,
) -> MoveResult {
    // A bound transfer may already have changed one side.
    match journal.bound_transfer(permit) {
        Ok(None) => code_error(runtime, permit, error, false).await,
        _ => MoveResult::Pending,
    }
}

async fn code_error(
    runtime: BoardCommandRuntime<'_>,
    permit: &ConfirmedMoveCode,
    error: MoveCodeError,
    code_copied: bool,
) -> MoveResult {
    if matches!(error, MoveCodeError::DestinationConflict(_)) {
        let name = async |id: &str, fallback: &str| {
            ticketry_settings::board_actor_for_mac(runtime.database, id)
                .await
                .ok()
                .flatten()
                .map(|actor| actor.mac_name)
                .unwrap_or_else(|| fallback.to_owned())
        };
        return MoveResult::Conflict {
            source_mac_name: name(&permit.source_mac, "the source Mac").await,
            destination_mac_name: name(&permit.destination_mac, "the destination Mac").await,
        };
    }
    MoveResult::Refused {
        reason: error.to_string(),
        code_copied,
        retry_same_operation: true,
    }
}

fn same_id(left: &str, right: &str) -> bool {
    Uuid::parse_str(left).is_ok_and(|left| Uuid::parse_str(right).ok() == Some(left))
}

#[cfg(test)]
#[path = "board_move_source_tests.rs"]
mod tests;
