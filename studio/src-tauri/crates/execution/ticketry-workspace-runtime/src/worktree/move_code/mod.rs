//! Named domain operation for transferring a ticket branch through Git.

mod checkpoint;
mod git;
mod local;
pub(crate) mod module_folder;
mod operation_registry;
mod push_check;

#[cfg(test)]
mod refusal_tests;
#[cfg(test)]
mod test_fixtures;
#[cfg(test)]
mod tests;

use std::fmt;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::WorktreeOperations;

use checkpoint::Checkpoint;
use MoveCodeError as Failure;

/// Registry entry for the authenticated board operation. The transfer requires
/// a remote observation, Git ancestry and settlement, beyond a Worktree write.
pub const MOVE_WORKTREE_CODE_OPERATION: &str = operation_registry::MOVE_WORKTREE_CODE.field;

/// The live checks a Mac can report without sharing its filesystem layout.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct MoveDestination {
    pub module_folder: bool,
    pub worktree_present: bool,
    pub branch: Option<String>,
    pub head: Option<String>,
    pub dirty: bool,
    /// Digest of the credential-free network repository identity.
    pub repository: Option<String>,
}

/// The destination observes and fetches independently through its own Git configuration.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MoveCodeTransfer {
    pub operation_id: String,
    pub task_id: String,
    pub branch: String,
    pub commit: String,
    pub expected: MoveDestination,
}

/// Implemented by the verified board link (or a local disposable fixture).
#[async_trait]
pub trait MoveCodePeer: Send + Sync {
    async fn observe(&self, task_id: &str) -> Result<MoveDestination, MoveCodeError>;
    /// Fence the exact transfer before writing to the remote branch.
    async fn before_push(&self, _transfer: &MoveCodeTransfer) -> Result<(), MoveCodeError> {
        Ok(())
    }

    /// Git explicitly reported rejection of the exact branch before receive.
    async fn push_rejected(&self, _transfer: &MoveCodeTransfer) {}

    async fn receive(&self, transfer: MoveCodeTransfer) -> Result<(), MoveCodeError>;
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "code", content = "detail", rename_all = "snake_case")]
pub enum MoveCodeError {
    InvalidRequest,
    DestinationUnreachable,
    RemoteLaunchNotAccepted,
    RemoteLaunchPreferenceUnavailable,
    MissingDestinationFolder,
    MissingRemote,
    RepositoryMismatch,
    CheckoutUnavailable,
    DestinationConflict(MoveDestination),
    SourceChanged,
    SourceTicketInTurn,
    SourceTurnUnverified,
    IgnoredSourceAdditions,
    CheckpointFailed,
    PushFailed,
    FetchFailed,
    DestinationApplyFailed,
    DestinationFilesWouldBeOverwritten,
}

impl fmt::Display for MoveCodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sentence = match self {
            Self::InvalidRequest => "The code Move request is invalid.",
            Self::DestinationUnreachable => "The other Mac is unreachable.",
            Self::RemoteLaunchNotAccepted => "The destination Mac no longer accepts launches from other Macs.",
            Self::RemoteLaunchPreferenceUnavailable => {
                "Ticketry could not check whether the destination Mac accepts launches from other Macs."
            }
            Self::MissingDestinationFolder => "The other Mac has no folder for this module.",
            Self::MissingRemote => "The module has no usable Git remote.",
            Self::RepositoryMismatch => "The two module folders use different Git repositories.",
            Self::CheckoutUnavailable => {
                "Ticketry could not confirm the ticket's worktree and branch."
            }
            Self::DestinationConflict(_) => {
                "The destination has different work. Move left both local worktrees unchanged."
            }
            Self::SourceChanged => {
                "The source worktree changed during Move. Try again from its current branch."
            }
            Self::SourceTicketInTurn => {
                "A run on this ticket is still in a turn on the source Mac."
            }
            Self::SourceTurnUnverified => {
                "The source Mac could not confirm that all runs on this ticket are idle."
            }
            Self::IgnoredSourceAdditions => {
                "The source has staged new files that Git ignores. Unstage those files and retry Move."
            }
            Self::CheckpointFailed => "Ticketry could not prepare or record the sync checkpoint.",
            Self::PushFailed => "Git could not push the ticket branch.",
            Self::FetchFailed => "The destination could not fetch the pushed ticket branch.",
            Self::DestinationApplyFailed => {
                "The destination could not fast-forward the ticket worktree."
            }
            Self::DestinationFilesWouldBeOverwritten => {
                "Git would overwrite untracked files in the destination worktree. Move those files to a safe location on the destination Mac and retry Move."
            }
        };
        formatter.write_str(sentence)
    }
}

impl std::error::Error for MoveCodeError {}

impl WorktreeOperations {
    /// Transfer the ticket's code. Call only after verifying the chosen peer
    /// in the link and the Work Item and chat in the Move action.
    pub async fn move_worktree_code(
        &self,
        operation_id: &str,
        task_id: &str,
        peer: &dyn MoveCodePeer,
    ) -> Result<MoveCodeTransfer, MoveCodeError> {
        debug_assert!(!operation_registry::MOVE_WORKTREE_CODE.reason.is_empty());
        if uuid::Uuid::parse_str(operation_id).is_err() {
            return Err(Failure::InvalidRequest);
        }

        // The destination reports before source preparation can write Git
        // objects, push, or update a real index or worktree.
        let expected = peer.observe(task_id).await?;
        if !expected.module_folder {
            return Err(Failure::MissingDestinationFolder);
        }
        if expected.dirty {
            return Err(Failure::DestinationConflict(expected));
        }
        if expected.repository.is_none() {
            return Err(Failure::MissingRemote);
        }
        let local = local::resolve(self, task_id).await?;
        let repo = local.repository.ok_or(Failure::MissingRemote)?;
        let checkout = local.checkout.ok_or(Failure::CheckoutUnavailable)?;
        let git = self.status_service().git();
        let _guard = self
            .status_service()
            .repository_locks()
            .acquire(&repo)
            .await;
        let remote = git::remote(git, &repo, true).await?;
        if expected.repository.as_deref() != Some(remote.identity.as_str()) {
            return Err(Failure::RepositoryMismatch);
        }
        let source = git::observed(git, &checkout.path, remote.identity).await?;
        let base = source.head.as_deref().ok_or(Failure::CheckoutUnavailable)?;
        let branch = source
            .branch
            .filter(|branch| branch == &checkout.branch)
            .ok_or(Failure::CheckoutUnavailable)?;
        let destination_needs_checkpoint = if expected.worktree_present {
            let head = expected.head.as_deref().ok_or(Failure::InvalidRequest)?;
            if expected.branch.as_deref() != Some(branch.as_str()) {
                return Err(Failure::DestinationConflict(expected));
            }
            !git::is_ancestor(git, &checkout.path, head, base).await?
        } else {
            false
        };
        let checkpoint = if source.dirty {
            match Checkpoint::prepare(git, &checkout.path, &branch, base).await {
                Ok(checkpoint) => Some(checkpoint),
                Err(_) if destination_needs_checkpoint => {
                    return Err(Failure::DestinationConflict(expected))
                }
                Err(error) => return Err(error),
            }
        } else {
            None
        };
        // A lost receipt can leave the destination at the checkpoint while
        // the source still has its original HEAD and working files.
        let checkpoint_commit = checkpoint
            .as_ref()
            .map(|checkpoint| checkpoint.commit.as_str());
        if destination_needs_checkpoint
            && (checkpoint_commit.is_none() || expected.head.as_deref() != checkpoint_commit)
        {
            return Err(Failure::DestinationConflict(expected));
        }
        let commit = checkpoint_commit.unwrap_or(base);
        let transfer = MoveCodeTransfer {
            operation_id: operation_id.to_owned(),
            task_id: task_id.to_owned(),
            branch,
            commit: commit.to_owned(),
            expected,
        };
        peer.before_push(&transfer).await?;
        match git::push(git, &checkout.path, &remote.name, &transfer).await {
            git::PushOutcome::Pushed => {}
            git::PushOutcome::Rejected => {
                peer.push_rejected(&transfer).await;
                return Err(Failure::PushFailed);
            }
            git::PushOutcome::Unconfirmed => return Err(Failure::PushFailed),
        }
        peer.receive(transfer.clone()).await?;
        if let Some(checkpoint) = checkpoint {
            checkpoint.finalize(git, &checkout.path).await?;
        } else {
            let confirmed = git::observed(
                git,
                &checkout.path,
                transfer
                    .expected
                    .repository
                    .clone()
                    .ok_or(Failure::InvalidRequest)?,
            )
            .await?;
            if confirmed.head.as_deref() != Some(transfer.commit.as_str())
                || confirmed.branch.as_deref() != Some(transfer.branch.as_str())
                || confirmed.dirty
            {
                return Err(Failure::SourceChanged);
            }
        }
        Ok(transfer)
    }
}
