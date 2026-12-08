//! The checkout a chat ticket run opens its thread on (D-33).
//!
//! A ticket's folder is its task worktree when the index has one, and the
//! module checkout otherwise. A worktree row already names its branch and
//! repository root; a module checkout is read from Git: its toplevel,
//! canonicalized exactly as worktree creation does so both land in one T3
//! project (D-5), and its current branch. A folder Git does not own, or one
//! on a detached HEAD, has no branch to open a thread on and is refused with
//! `chat_folder_not_a_checkout` before anything is written.

use std::path::{Path, PathBuf};

use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use ticketry_entities::worktree;
use ticketry_workspace_runtime::GitPort;

use crate::paths::{LaunchPathsRequest, LaunchPathsService, LaunchScope};
use crate::terminal_session::{TerminalLaunchError, TerminalLaunchErrorCode};

/// The folder, branch and repository root a chat ticket run is opened on.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChatCheckout {
    /// The folder the run records as its working directory.
    pub folder: String,
    /// The branch checked out there, which the thread is created on.
    pub branch: String,
    /// The repository root that owns the folder: one T3 project each.
    pub repository_root: String,
}

/// The checkout the task's chat run would open on, resolved the way the
/// launch resolves its working directory. Writes nothing.
pub async fn chat_ticket_checkout(
    database: &DatabaseConnection,
    project_id: &str,
    module_id: &str,
    task_id: &str,
) -> Result<ChatCheckout, TerminalLaunchError> {
    let folder = LaunchPathsService::new(database.clone())
        .resolve(LaunchPathsRequest {
            version: 1,
            scope: LaunchScope::Task,
            agent_run_id: String::new(),
            project_id: project_id.to_owned(),
            module_id: Some(module_id.to_owned()),
            task_id: Some(task_id.to_owned()),
            document_id: None,
        })
        .await
        .ok()
        .and_then(|paths| paths.working_directory)
        .ok_or_else(|| {
            TerminalLaunchError::new(
                TerminalLaunchErrorCode::UnusableFolder,
                "The chat has no usable folder to run in.",
            )
        })?;
    checkout_at(database, folder).await
}

pub(crate) async fn checkout_at(
    database: &DatabaseConnection,
    folder: String,
) -> Result<ChatCheckout, TerminalLaunchError> {
    let row = worktree::Entity::find()
        .filter(worktree::Column::Path.eq(&folder))
        .one(database)
        .await
        .map_err(|error| {
            TerminalLaunchError::new(TerminalLaunchErrorCode::Storage, error.to_string())
        })?;
    if let Some(row) = row {
        return Ok(ChatCheckout {
            folder,
            branch: row.branch,
            repository_root: row.repo_root,
        });
    }
    let (repository_root, branch) = module_checkout(Path::new(&folder)).await?;
    Ok(ChatCheckout {
        folder,
        branch,
        repository_root,
    })
}

async fn module_checkout(folder: &Path) -> Result<(String, String), TerminalLaunchError> {
    let git = GitPort::new();
    let toplevel = git
        .run(&["rev-parse", "--show-toplevel"], folder)
        .await
        .map_err(|_| not_a_checkout())?;
    if !toplevel.succeeded || toplevel.trimmed_stdout().is_empty() {
        return Err(not_a_checkout());
    }
    let root = PathBuf::from(toplevel.trimmed_stdout());
    let root = root.canonicalize().unwrap_or(root);
    let head = git
        .run(&["symbolic-ref", "--quiet", "--short", "HEAD"], folder)
        .await
        .map_err(|_| not_a_checkout())?;
    if !head.succeeded || head.trimmed_stdout().is_empty() {
        return Err(not_a_checkout());
    }
    Ok((root.display().to_string(), head.trimmed_stdout().to_owned()))
}

fn not_a_checkout() -> TerminalLaunchError {
    TerminalLaunchError::new(
        TerminalLaunchErrorCode::ChatFolderNotACheckout,
        "A chat ticket run needs a Git checkout on a branch; this ticket's folder is not one.",
    )
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    fn git(directory: &Path, arguments: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(directory)
            .args([
                "-c",
                "user.name=Ticketry",
                "-c",
                "user.email=t@example.invalid",
            ])
            .args(arguments)
            .status()
            .unwrap();
        assert!(status.success(), "git {arguments:?}");
    }

    #[tokio::test]
    async fn a_branch_checkout_names_its_branch_and_canonical_root() {
        let directory = tempfile::tempdir().unwrap();
        git(directory.path(), &["init", "-q", "-b", "main"]);
        git(
            directory.path(),
            &["commit", "-q", "--allow-empty", "-m", "one"],
        );

        let (root, branch) = module_checkout(directory.path()).await.unwrap();

        assert_eq!(branch, "main");
        assert_eq!(
            root,
            directory
                .path()
                .canonicalize()
                .unwrap()
                .display()
                .to_string()
        );
    }

    #[tokio::test]
    async fn a_plain_folder_or_a_detached_head_is_not_a_checkout() {
        let plain = tempfile::tempdir().unwrap();
        let refused = module_checkout(plain.path()).await.unwrap_err();
        assert_eq!(refused.code_str(), "chat_folder_not_a_checkout");

        let detached = tempfile::tempdir().unwrap();
        git(detached.path(), &["init", "-q", "-b", "main"]);
        git(
            detached.path(),
            &["commit", "-q", "--allow-empty", "-m", "one"],
        );
        git(detached.path(), &["checkout", "-q", "--detach"]);
        let refused = module_checkout(detached.path()).await.unwrap_err();
        assert_eq!(
            refused.code,
            TerminalLaunchErrorCode::ChatFolderNotACheckout
        );
    }
}
