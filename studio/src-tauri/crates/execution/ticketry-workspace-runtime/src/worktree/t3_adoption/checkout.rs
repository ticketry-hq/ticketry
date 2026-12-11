use std::path::{Path, PathBuf};

use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};

use crate::worktree::status::{
    owner::{self, WorktreeOwner},
    registry, repository,
    repository::RepositoryResolution,
    GitPort, WorktreeStatusService,
};
use crate::WorktreeCreateError;

use super::refused;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct T3WorktreePreview {
    pub checkout_path: String,
    pub branch: String,
    pub head: String,
}

/// The module link and the canonical checkout it currently names.
#[derive(PartialEq, Eq)]
pub(super) struct Destination {
    pub owner: WorktreeOwner,
    pub module_folder: PathBuf,
    pub repository: PathBuf,
}

impl Destination {
    pub(super) async fn resolve(
        status: &WorktreeStatusService,
        task_id: &str,
    ) -> Result<Self, WorktreeCreateError> {
        let owner = owner::resolve_mutation(status.work_items(), task_id).await?;
        if owner.is_shared {
            return Err(refused(
                "Adopt the checkout from the worktree-owning ticket.",
            ));
        }
        let (module_folder, repository) =
            module_repository(status.work_items(), status.git(), &owner).await?;
        Ok(Self {
            owner,
            module_folder,
            repository,
        })
    }

    pub(super) async fn inspect(
        &self,
        git: &GitPort,
        checkout: &Path,
    ) -> Result<T3WorktreePreview, WorktreeCreateError> {
        let checkout = canonical_checkout(checkout)?;
        let registered = registry::checkouts(git, &self.repository).await?;
        if checkout == self.repository
            || registered
                .first()
                .is_some_and(|primary| registry::same_path(&primary.path, &checkout))
        {
            return Err(refused(
                "Select a secondary worktree, away from the module checkout.",
            ));
        }
        let observed = registered
            .iter()
            .skip(1)
            .find(|entry| registry::same_path(&entry.path, &checkout))
            .ok_or_else(|| refused("This checkout is not registered in the module repository."))?;
        let Some((branch, head)) = observed.branch.as_ref().zip(observed.head.as_ref()) else {
            return Err(refused(
                "The checkout must have a branch and a committed HEAD.",
            ));
        };

        // A stale registration can point at a directory that now belongs to a
        // different repository. Prove the selected root and its Git identity.
        let actual_root = repository::discover(git, &checkout).await?;
        let module_git_dir = common_dir(git, &self.repository).await?;
        if actual_root != RepositoryResolution::Repository(checkout.clone())
            || module_git_dir.is_none()
            || common_dir(git, &checkout).await? != module_git_dir
        {
            return Err(refused(
                "The registered checkout no longer belongs to the module repository.",
            ));
        }
        let reference = git_text(git, &checkout, &["symbolic-ref", "--quiet", "HEAD"]).await?;
        let commit = git_text(git, &checkout, &["rev-parse", "--verify", "HEAD^{commit}"]).await?;
        if reference
            .as_deref()
            .and_then(|value| value.strip_prefix("refs/heads/"))
            != Some(branch)
            || commit.as_ref() != Some(head)
        {
            return Err(refused(
                "The checkout branch or HEAD changed during verification.",
            ));
        }
        Ok(T3WorktreePreview {
            checkout_path: checkout
                .to_str()
                .ok_or_else(|| refused("The checkout path must be valid UTF-8."))?
                .to_owned(),
            branch: branch.clone(),
            head: head.clone(),
        })
    }

    /// Use an observed merge base against the module branch when available.
    /// A commit in both fields is the existing representation for no known base branch.
    pub(super) async fn base(
        &self,
        git: &GitPort,
        head: &str,
    ) -> Result<(String, String), WorktreeCreateError> {
        if let Some(reference) =
            git_text(git, &self.repository, &["symbolic-ref", "--quiet", "HEAD"]).await?
        {
            if let Some(branch) = reference.strip_prefix("refs/heads/") {
                if let Some(base) =
                    git_text(git, &self.repository, &["merge-base", &reference, head]).await?
                {
                    return Ok((branch.to_owned(), base));
                }
            }
        }
        Ok((head.to_owned(), head.to_owned()))
    }
}

pub(super) fn canonical_checkout(checkout: &Path) -> Result<PathBuf, WorktreeCreateError> {
    if !checkout.is_absolute() {
        return Err(refused("Select the absolute path of a local worktree."));
    }
    checkout
        .canonicalize()
        .ok()
        .filter(|path| path.is_dir())
        .ok_or_else(|| refused("The selected checkout is missing or unavailable."))
}

async fn module_repository(
    database: &DatabaseConnection,
    git: &GitPort,
    owner: &WorktreeOwner,
) -> Result<(PathBuf, PathBuf), WorktreeCreateError> {
    let Some(module_id) = owner.module_id.as_deref() else {
        return Err(refused(
            "This ticket has no module with a local Git checkout.",
        ));
    };
    let folder = repository::module_folder(database, module_id)
        .await
        .filter(|folder| folder.is_dir())
        .ok_or_else(|| refused("The module's linked folder is unavailable."))?;
    match repository::discover(git, &folder).await? {
        RepositoryResolution::Repository(repository) => Ok((folder, repository)),
        RepositoryResolution::NoRepository(reason) => Err(refused(reason)),
    }
}

async fn common_dir(
    git: &GitPort,
    checkout: &Path,
) -> Result<Option<PathBuf>, WorktreeCreateError> {
    let observed = git_text(
        git,
        checkout,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .await?;
    Ok(observed.and_then(|path| PathBuf::from(path).canonicalize().ok()))
}

async fn git_text(
    git: &GitPort,
    checkout: &Path,
    arguments: &[&str],
) -> Result<Option<String>, WorktreeCreateError> {
    let result = git.run(arguments, checkout).await?;
    Ok(
        (result.succeeded && !result.stdout_truncated && result.stdout_valid_utf8)
            .then(|| result.stdout.trim_end_matches('\n').to_owned())
            .filter(|value| !value.is_empty()),
    )
}
