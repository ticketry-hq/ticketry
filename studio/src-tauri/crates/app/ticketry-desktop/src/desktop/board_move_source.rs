//! Advance an approved Move to a fresh chat while retaining the original thread.

use ticketry_runs::{BoardChatMove, RunsPersistenceErrorCode};
use ticketry_workspace_runtime::MoveCodeError;
use uuid::Uuid;

use super::{
    board_commands::{
        move_code::{BoardMoveCodePeer, ConfirmedMoveCode},
        move_links::links,
        BoardCommand, BoardCommandOutcome, BoardCommandRuntime,
    },
    board_move_command::MoveResult,
    board_move_destination::FinishMoveFailure,
    board_move_source_check::{authorized_request, confirming_mac},
    board_move_source_journal::{SourceChat, SourceMoveJournal, SourceMovePlan},
    board_move_source_receipt::{accepts_receipt, finish_request, matches_scope, moved},
};

pub(super) use super::board_move_source_check::check_source;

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
    if !matches!(
        result,
        MoveResult::Pending | MoveResult::CheckoutBlocked { .. }
    ) {
        let _ = journal.clear();
    }
    result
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
        links(runtime.host)
            .thread_is_idle(runtime.environment, &receipt.source.thread_id)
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

async fn before_code_error(
    runtime: BoardCommandRuntime<'_>,
    journal: &SourceMoveJournal,
    permit: &ConfirmedMoveCode,
    error: MoveCodeError,
) -> MoveResult {
    // A bound transfer may already have changed one side.
    match journal.bound_transfer(permit) {
        Ok(None) => code_error(runtime, permit, error, false).await,
        Ok(Some(_)) if error == MoveCodeError::DestinationFilesWouldBeOverwritten => {
            MoveResult::CheckoutBlocked {
                reason: error.to_string(),
            }
        }
        _ => MoveResult::Pending,
    }
}

async fn code_error(
    runtime: BoardCommandRuntime<'_>,
    permit: &ConfirmedMoveCode,
    error: MoveCodeError,
    code_copied: bool,
) -> MoveResult {
    let name = async |id: &str| {
        ticketry_settings::board_actor_for_mac(runtime.database, id)
            .await
            .ok()
            .flatten()
            .map(|actor| actor.mac_name)
    };
    let reason = match error {
        MoveCodeError::DestinationConflict(_) => {
            return MoveResult::Conflict {
                source_mac_name: name(&permit.source_mac)
                    .await
                    .unwrap_or_else(|| "the source Mac".to_owned()),
                destination_mac_name: name(&permit.destination_mac)
                    .await
                    .unwrap_or_else(|| "the destination Mac".to_owned()),
            };
        }
        MoveCodeError::RemoteLaunchNotAccepted => name(&permit.destination_mac)
            .await
            .map(|name| format!("{name} no longer accepts launches from other Macs."))
            .unwrap_or_else(|| error.to_string()),
        MoveCodeError::PushFailed => {
            "Git could not push the ticket branch. Resolve the push issue on the source Mac and retry Move.".to_owned()
        }
        _ => error.to_string(),
    };
    MoveResult::Refused {
        reason,
        code_copied,
        retry_same_operation: true,
    }
}

#[cfg(test)]
#[path = "board_move_source_tests.rs"]
mod tests;
