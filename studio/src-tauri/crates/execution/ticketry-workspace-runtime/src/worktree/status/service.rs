//! The one place a worktree status answer is assembled.
//!
//! The caller supplies a Work Item identity and nothing else. Ownership,
//! module, linked folder, repository, branch, base, and checkout identity are
//! all derived here from trusted data, and the live facts are read from Git
//! under the owning repository's lock.

use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};

use ticketry_entities::worktree;

use super::error::WorktreeStatusError;
use super::git::GitPort;
use super::live_facts;
use super::owner::{self, WorktreeOwner};
use super::repository::{self, RepositoryResolution};
use super::repository_locks::RepositoryLocks;
use super::view::WorktreeStatusView;

/// Reads live worktree status. Cloning shares the repository locks, so every
/// caller in the process serializes against the same repository.
#[derive(Clone)]
pub struct WorktreeStatusService {
    work_items: DatabaseConnection,
    git: GitPort,
    locks: RepositoryLocks,
}

impl WorktreeStatusService {
    pub fn new(work_items: DatabaseConnection) -> Self {
        Self::with_locks(work_items, RepositoryLocks::new())
    }

    /// Share one set of repository locks with the other worktree capabilities
    /// in this process, so a status read and a creation never observe the same
    /// repository at the same time.
    pub fn with_locks(work_items: DatabaseConnection, locks: RepositoryLocks) -> Self {
        Self {
            work_items,
            git: GitPort::new(),
            locks,
        }
    }

    /// The locks this service serializes Git work on, so later worktree
    /// operations in the same process share them rather than opening a second,
    /// independent set.
    pub fn repository_locks(&self) -> &RepositoryLocks {
        &self.locks
    }

    pub fn work_items(&self) -> &DatabaseConnection {
        &self.work_items
    }

    pub fn git(&self) -> &GitPort {
        &self.git
    }

    pub async fn status(&self, task_id: &str) -> Result<WorktreeStatusView, WorktreeStatusError> {
        let owner = owner::resolve(&self.work_items, task_id).await?;
        match self.row_for(&owner).await? {
            Some(row) => self.live_status(&owner, row).await,
            None => self.absent_status(&owner).await,
        }
    }

    /// The index is keyed by the nearest owning Work Item, so descendants
    /// without their own record read that owner's row.
    pub(crate) async fn row_for(
        &self,
        owner: &WorktreeOwner,
    ) -> Result<Option<worktree::Model>, WorktreeStatusError> {
        Ok(worktree::Entity::find()
            .filter(worktree::Column::TaskId.eq(owner.top_level_row_id()))
            .filter(crate::worktree::edition_policy::visible_rows())
            .one(&self.work_items)
            .await?)
    }

    async fn live_status(
        &self,
        owner: &WorktreeOwner,
        row: worktree::Model,
    ) -> Result<WorktreeStatusView, WorktreeStatusError> {
        let repository = std::path::PathBuf::from(&row.repo_root);
        let repository = repository.canonicalize().unwrap_or(repository);
        // Status-sensitive Git work for this repository is serialized; another
        // repository stays free.
        let _guard = self.locks.acquire(&repository).await;
        let facts = live_facts::observe(
            &self.git,
            std::path::Path::new(&row.path),
            &row.base_branch,
            &row.base_commit,
            row.status == "conflict",
        )
        .await?;
        let mut work_after_integration = row.status == "integrated" && row.ephemeral && facts.dirty;
        let mut integration_evidence_unavailable = false;
        if row.status == "integrated" && row.ephemeral && !facts.dirty {
            // Missing evidence must retain the checkout without inventing a
            // post-integration work claim (including legacy fixture schemas).
            if let Some(expected) = crate::worktree::integrated::tip(&self.work_items, &row.id)
                .await
                .ok()
                .flatten()
            {
                let reference = format!("refs/heads/{}^{{commit}}", row.branch);
                let tip = self
                    .git
                    .run(&["rev-parse", "--verify", &reference], &repository)
                    .await;
                match tip {
                    Ok(tip) if tip.succeeded && !tip.stdout_truncated && tip.stdout_valid_utf8 => {
                        work_after_integration = tip.trimmed_stdout() != expected;
                    }
                    _ => integration_evidence_unavailable = true,
                }
            } else {
                integration_evidence_unavailable = true;
            }
        }
        let adopted_from_t3 = crate::worktree::provenance::journal_installed(&self.work_items)
            .await?
            && crate::worktree::provenance::adopted_from_t3(&self.work_items, &row).await?;
        let mut view = WorktreeStatusView::worktree(owner, &row, facts, adopted_from_t3);
        if work_after_integration {
            view.reason = Some("Work after integration".into());
        } else if integration_evidence_unavailable {
            view.reason = Some("Integration evidence unavailable".into());
        }
        Ok(view)
    }

    /// No row: the answer is whether one could exist at all. `none` offers
    /// creation; `no_repo` explains why creation is not on the table.
    async fn absent_status(
        &self,
        owner: &WorktreeOwner,
    ) -> Result<WorktreeStatusView, WorktreeStatusError> {
        match repository::resolve(&self.work_items, &self.git, owner.module_id.as_deref()).await? {
            RepositoryResolution::Repository(_) => Ok(WorktreeStatusView::none(owner)),
            RepositoryResolution::NoRepository(reason) => {
                Ok(WorktreeStatusView::no_repository(owner, reason))
            }
        }
    }
}
