//! Conversation handoff after the worktree Move receipt.
//!
//! Production enrollment still requires the installed two-Mac proof. The
//! provider seam may report early T3 departure, so the owning authority holds
//! the fence until it verifies and settles the destination.

use async_trait::async_trait;
use ticketry_workspace_runtime::{MoveCodeError, MoveCodeTransfer};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConversationProof {
    Unproven,
    PreservesTrackedWorktree,
    PreservesAdoptedWorktree,
    FreshHandoffApproved,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConversationDelivery {
    TrackedWorktree,
    AdoptedWorktree,
    FreshWithHandoff,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConversationMove {
    pub operation_id: Uuid,
    pub ticket_id: String,
    pub source_run_id: String,
    pub destination_mac_id: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceChat {
    pub mac_id: String,
    pub t3_thread_id: String,
    pub workflow_chat: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreparedChat {
    pub run_id: String,
    pub t3_thread_id: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConversationMoveResult {
    pub source_run_id: String,
    pub destination_run_id: String,
    pub delivery: ConversationDelivery,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MoveClaim {
    Proceed(SourceChat),
    ResumeSettlement(PreparedChat),
    AlreadySettled(ConversationMoveResult),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConversationMoveError {
    ProofRequired,
    SourceNotLive,
    SourceTicketInTurn,
    RequestChanged,
    MoveInProgress,
    Code(MoveCodeError),
    ReceiptMismatch,
    DestinationUnavailable,
    SettlementPending,
}

/// A verified link using the owning run/session authority at each end.
/// Every method replays by operation ID and rejects a changed request.
#[async_trait]
pub trait ConversationMovePort: Sync {
    /// Check the owning source run and all source ticket turns before writes.
    /// Persist the exact intent and acquire a source-ticket turn fence. A
    /// settled replay returns its original receipt without acquiring a fence.
    /// A pending settlement resumes directly, even if the original liveness
    /// observation is no longer authoritative.
    async fn claim(
        &self,
        request: &ConversationMove,
        delivery: ConversationDelivery,
    ) -> Result<MoveClaim, ConversationMoveError>;

    /// Use WorktreeOperations with its verified peer and retain the exact
    /// receipted commit. Retry observes the last received code result first.
    async fn transfer_code(
        &self,
        request: &ConversationMove,
    ) -> Result<MoveCodeTransfer, ConversationMoveError>;

    /// Prepare exactly one unpublished destination run, carrying the source
    /// role and continuation. A preservation route may mark the source chat
    /// departed during preparation. Fresh mode creates a
    /// destination thread with a handoff link to the earlier readable chat.
    async fn prepare_destination(
        &self,
        request: &ConversationMove,
        source: &SourceChat,
        code: &MoveCodeTransfer,
        delivery: ConversationDelivery,
    ) -> Result<PreparedChat, ConversationMoveError>;

    /// Record the source's moved outcome, publish the continuation, and
    /// release the fence. Retrying returns the same committed result. If the
    /// outcome is unknown, retain the fence and return SettlementPending
    /// until the authoritative adapter can resolve it.
    async fn settle(
        &self,
        request: &ConversationMove,
        prepared: &PreparedChat,
    ) -> Result<ConversationMoveResult, ConversationMoveError>;

    /// Release the attempt fence after a refusal with the source still live.
    /// Keep durable receipts for this exact intent so a retry cannot start
    /// another destination thread. Never release a pending settlement.
    async fn release_refused(
        &self,
        request: &ConversationMove,
    ) -> Result<(), ConversationMoveError>;
}

pub async fn move_conversation(
    request: &ConversationMove,
    proof: ConversationProof,
    port: &dyn ConversationMovePort,
) -> Result<ConversationMoveResult, ConversationMoveError> {
    let delivery = match proof {
        ConversationProof::Unproven => return Err(ConversationMoveError::ProofRequired),
        ConversationProof::PreservesTrackedWorktree => ConversationDelivery::TrackedWorktree,
        ConversationProof::PreservesAdoptedWorktree => ConversationDelivery::AdoptedWorktree,
        ConversationProof::FreshHandoffApproved => ConversationDelivery::FreshWithHandoff,
    };
    let source = match port.claim(request, delivery).await? {
        MoveClaim::Proceed(source) => source,
        MoveClaim::ResumeSettlement(prepared) => return port.settle(request, &prepared).await,
        MoveClaim::AlreadySettled(result) => return Ok(result),
    };
    match prepare(request, source, delivery, port).await {
        Ok(prepared) => port.settle(request, &prepared).await,
        Err(ConversationMoveError::SettlementPending) => {
            Err(ConversationMoveError::SettlementPending)
        }
        Err(error) => {
            port.release_refused(request).await?;
            Err(error)
        }
    }
}

async fn prepare(
    request: &ConversationMove,
    source: SourceChat,
    delivery: ConversationDelivery,
    port: &dyn ConversationMovePort,
) -> Result<PreparedChat, ConversationMoveError> {
    let receipt = port.transfer_code(request).await?;
    if Uuid::parse_str(&receipt.operation_id).ok() != Some(request.operation_id)
        || receipt.task_id != request.ticket_id
    {
        return Err(ConversationMoveError::ReceiptMismatch);
    }
    port.prepare_destination(request, &source, &receipt, delivery)
        .await
}

#[cfg(test)]
mod tests;
