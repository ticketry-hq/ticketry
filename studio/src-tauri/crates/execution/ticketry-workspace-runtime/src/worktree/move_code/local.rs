use std::path::PathBuf;

use crate::{
    worktree::status::{owner, registry, repository},
    WorktreeOperations,
};

use super::{git, MoveCodeError, MoveCodeTransfer, MoveDestination};
use MoveCodeError as Failure;

pub(super) struct LocalCheckout {
    pub(super) path: PathBuf,
    pub(super) branch: String,
}

pub(super) struct LocalTarget {
    module_folder: bool,
    pub(super) repository: Option<PathBuf>,
    pub(super) checkout: Option<LocalCheckout>,
}

pub(super) async fn resolve(
    operations: &WorktreeOperations,
    task_id: &str,
) -> Result<LocalTarget, Failure> {
    let service = operations.status_service();
    let owner = owner::resolve(service.work_items(), task_id)
        .await
        .map_err(|_| Failure::CheckoutUnavailable)?;
    let module = owner
        .module_id
        .as_deref()
        .ok_or(Failure::CheckoutUnavailable)?;
    let folder = repository::module_folder(service.work_items(), module)
        .await
        .filter(|path| path.is_absolute() && path.is_dir());
    let Some(folder) = folder else {
        return Ok(LocalTarget {
            module_folder: false,
            repository: None,
            checkout: None,
        });
    };
    let repository = match repository::discover(service.git(), &folder)
        .await
        .map_err(|_| Failure::CheckoutUnavailable)?
    {
        repository::RepositoryResolution::Repository(repository) => repository,
        repository::RepositoryResolution::NoRepository(_) => {
            return Ok(LocalTarget {
                module_folder: true,
                repository: None,
                checkout: None,
            });
        }
    };
    let row = service
        .row_for(&owner)
        .await
        .map_err(|_| Failure::CheckoutUnavailable)?;
    let checkout = if let Some(row) = row {
        let path: PathBuf = row.path.into();
        let registered = registry::checkouts(service.git(), &repository)
            .await
            .map_err(|_| Failure::CheckoutUnavailable)?;
        if row.ephemeral
            || !path.is_absolute()
            || !path.is_dir()
            || !registered.iter().any(|entry| {
                registry::same_path(&entry.path, &path)
                    && entry.branch.as_deref() == Some(row.branch.as_str())
            })
        {
            return Err(Failure::CheckoutUnavailable);
        }
        Some(LocalCheckout {
            path,
            branch: row.branch,
        })
    } else {
        None
    };
    Ok(LocalTarget {
        module_folder: true,
        repository: Some(repository),
        checkout,
    })
}

impl WorktreeOperations {
    /// Inspect the selected Work Item on this authenticated destination.
    pub async fn observe_move_worktree_code(
        &self,
        task_id: &str,
    ) -> Result<MoveDestination, MoveCodeError> {
        let local = resolve(self, task_id).await?;
        observe(self, &local).await
    }

    /// Resolve the local module repository for the destination T3 project.
    /// The caller has already authorized the Move, and keeps this path local.
    pub async fn move_repository_root(&self, task_id: &str) -> Result<PathBuf, MoveCodeError> {
        let local = resolve(self, task_id).await?;
        let repository = local.repository.ok_or(if local.module_folder {
            Failure::MissingRemote
        } else {
            Failure::MissingDestinationFolder
        })?;
        tokio::fs::canonicalize(repository)
            .await
            .map_err(|_| Failure::CheckoutUnavailable)
    }

    /// Apply a transfer from an authenticated Board Mac. The link must have
    /// matched the sender's published ticket and branch to this request.
    pub async fn receive_verified_move_worktree_code(
        &self,
        transfer: MoveCodeTransfer,
    ) -> Result<(), MoveCodeError> {
        let operation =
            uuid::Uuid::parse_str(&transfer.operation_id).map_err(|_| Failure::InvalidRequest)?;
        if !git::is_hash(&transfer.commit) {
            return Err(Failure::InvalidRequest);
        }
        let local = resolve(self, &transfer.task_id).await?;
        let repo = local.repository.as_ref().ok_or(if local.module_folder {
            Failure::MissingRemote
        } else {
            Failure::MissingDestinationFolder
        })?;
        let status = self.status_service();
        let git = status.git();
        let reference = format!("refs/heads/{}", transfer.branch);
        git::checked(
            git,
            repo,
            &["check-ref-format", &reference],
            Failure::InvalidRequest,
        )
        .await?;
        let locked = status.repository_locks().acquire(repo).await;
        let observed = observe(self, &local).await?;
        if matches_move_receipt(&observed, &transfer) {
            return Ok(());
        }
        if observed != transfer.expected || observed.dirty {
            return Err(Failure::DestinationConflict(observed));
        }
        let remote = git::remote(git, repo, false).await?;
        let fetch_ref = format!("refs/ticketry/move/{}", operation.simple());
        let refspec = format!("+{reference}:{fetch_ref}");
        git::transfer(
            git,
            repo,
            &[
                "fetch",
                "--no-tags",
                "--no-write-fetch-head",
                "--",
                &remote.name,
                &refspec,
            ],
            Failure::FetchFailed,
        )
        .await?;
        let received = git::checked(
            git,
            repo,
            &["rev-parse", "--verify", &fetch_ref],
            Failure::FetchFailed,
        )
        .await?;
        if received.trimmed_stdout() != transfer.commit {
            return Err(Failure::FetchFailed);
        }
        let latest = observe(self, &local).await?;
        if latest != observed {
            return Err(Failure::DestinationConflict(latest));
        }
        if let Some(checkout) = local.checkout {
            let previous = observed.head.as_deref().ok_or(Failure::InvalidRequest)?;
            if !git::is_ancestor(git, &checkout.path, previous, &transfer.commit).await? {
                return Err(Failure::DestinationConflict(observed));
            }
            git::checked(
                git,
                &checkout.path,
                &["merge", "--ff-only", "--no-edit", &transfer.commit],
                Failure::DestinationApplyFailed,
            )
            .await?;
            drop(locked);
        } else {
            // Creation acquires the same lock inside its journalled executor.
            drop(locked);
            self.create()
                .create_from_move(
                    &transfer.task_id,
                    &transfer.operation_id,
                    repo,
                    &transfer.branch,
                    &transfer.commit,
                )
                .await
                .map_err(|_| Failure::DestinationApplyFailed)?;
        }
        self.verified_move_checkout(&transfer).await?;
        Ok(())
    }

    /// Recheck the local tracked checkout before binding the transferred chat.
    /// The returned path stays on the destination Mac.
    pub async fn verified_move_checkout(
        &self,
        transfer: &MoveCodeTransfer,
    ) -> Result<PathBuf, MoveCodeError> {
        let local = resolve(self, &transfer.task_id).await?;
        let repository = local.repository.ok_or(Failure::CheckoutUnavailable)?;
        let _locked = self.status_service().repository_locks().acquire(&repository).await;
        let current = resolve(self, &transfer.task_id).await?;
        if current.repository.as_ref() != Some(&repository)
            || !matches_move_receipt(&observe(self, &current).await?, transfer)
        {
            return Err(Failure::DestinationApplyFailed);
        }
        let checkout = current.checkout.ok_or(Failure::CheckoutUnavailable)?;
        tokio::fs::canonicalize(checkout.path)
            .await
            .map_err(|_| Failure::CheckoutUnavailable)
    }
}

fn matches_move_receipt(observed: &MoveDestination, transfer: &MoveCodeTransfer) -> bool {
    observed.head.as_deref() == Some(transfer.commit.as_str())
        && observed.branch.as_deref() == Some(transfer.branch.as_str())
        && observed.repository == transfer.expected.repository
        && !observed.dirty
}

async fn observe(
    operations: &WorktreeOperations,
    local: &LocalTarget,
) -> Result<MoveDestination, Failure> {
    let Some(repository) = local.repository.as_ref() else {
        return Ok(MoveDestination {
            module_folder: local.module_folder,
            ..MoveDestination::default()
        });
    };
    let git = operations.status_service().git();
    let remote = git::remote(git, repository, false).await?;
    let Some(checkout) = local.checkout.as_ref() else {
        return Ok(MoveDestination {
            module_folder: true,
            repository: Some(remote.identity),
            ..MoveDestination::default()
        });
    };
    let observed = git::observed(git, &checkout.path, remote.identity).await?;
    if observed.branch.as_deref() != Some(checkout.branch.as_str()) {
        return Err(Failure::CheckoutUnavailable);
    }
    Ok(observed)
}
