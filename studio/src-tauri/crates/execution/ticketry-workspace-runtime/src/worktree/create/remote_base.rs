//! The freshly fetched remote default branch a ticket's checkout starts from.
//!
//! The primary checkout can be on any branch and arbitrarily far behind, so a
//! ticket never inherits it. A repository with no remote, or whose remote has
//! no branches yet, has nothing newer than its own HEAD and starts there. A
//! remote that exists but cannot be fetched refuses the creation: silently
//! starting from a stale commit is the outcome this module exists to prevent.

use std::path::Path;
use std::time::Duration;

use crate::worktree::status::{GitOutcome, GitPort, RunOptions};

use super::error::WorktreeCreateError;
use super::git_effects::{self, RepositoryHead};

const NETWORK: RunOptions = RunOptions {
    max_output_bytes: 64 * 1024,
    timeout: Duration::from_secs(120),
};

/// Fetch and resolve the base. The caller holds the repository lock, because
/// two fetches updating one tracking ref would refuse each other.
///
/// `base_ref` stays the plain branch name: it is the local merge destination
/// and the pull-request target, while `commit` is the remote's tip.
pub(super) async fn resolve(
    git: &GitPort,
    repository: &Path,
) -> Result<RepositoryHead, WorktreeCreateError> {
    let remotes = remotes(git, repository).await?;
    let Some(primary) = remotes
        .iter()
        .find(|name| *name == "origin")
        .or(remotes.first())
    else {
        return git_effects::head(git, repository).await;
    };
    let Some(branch) = default_branch(git, repository, primary).await? else {
        return git_effects::head(git, repository).await;
    };
    let remote = tracked_remote(git, repository, &branch, &remotes)
        .await?
        .unwrap_or_else(|| primary.clone());

    let tracking = format!("refs/remotes/{remote}/{branch}");
    let refspec = format!("+refs/heads/{branch}:{tracking}");
    let fetched = git
        .run_with(
            &[
                "fetch",
                "--quiet",
                "--no-tags",
                "--no-write-fetch-head",
                "--",
                &remote,
                &refspec,
            ],
            repository,
            NETWORK,
        )
        .await?;
    if !fetched.succeeded {
        return Err(unavailable(&format!("{remote}/{branch}"), &fetched));
    }
    let tip = git
        .run(
            &["rev-parse", "--verify", &format!("{tracking}^{{commit}}")],
            repository,
        )
        .await?;
    if !tip.succeeded || tip.trimmed_stdout().is_empty() {
        return Err(unavailable(&format!("{remote}/{branch}"), &tip));
    }
    Ok(RepositoryHead {
        commit: tip.trimmed_stdout().to_owned(),
        base_ref: branch,
    })
}

async fn remotes(git: &GitPort, repository: &Path) -> Result<Vec<String>, WorktreeCreateError> {
    let listed = git.run(&["remote"], repository).await?;
    if !listed.succeeded {
        return Err(WorktreeCreateError::git_failed(
            "The repository's remotes could not be read.",
            listed.trimmed_stderr(),
        ));
    }
    Ok(listed
        .stdout
        .lines()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect())
}

/// The remote's default branch: what the clone recorded, otherwise what the
/// remote itself answers. `None` is a remote with no branches.
async fn default_branch(
    git: &GitPort,
    repository: &Path,
    remote: &str,
) -> Result<Option<String>, WorktreeCreateError> {
    let head = format!("refs/remotes/{remote}/HEAD");
    let recorded = git
        .run(&["symbolic-ref", "--quiet", &head], repository)
        .await?;
    if recorded.succeeded {
        let prefix = format!("refs/remotes/{remote}/");
        if let Some(branch) = recorded.trimmed_stdout().strip_prefix(&prefix) {
            return Ok(Some(branch.to_owned()));
        }
    }
    let answered = git
        .run_with(
            &["ls-remote", "--symref", "--", remote, "HEAD"],
            repository,
            NETWORK,
        )
        .await?;
    if !answered.succeeded {
        return Err(unavailable(remote, &answered));
    }
    Ok(answered.stdout.lines().find_map(|line| {
        line.strip_prefix("ref: refs/heads/")?
            .strip_suffix("\tHEAD")
            .map(str::to_owned)
    }))
}

/// In a fork, `origin` is usually the personal copy while the local default
/// branch tracks the shared repository. That tracking is the user's own
/// statement of which remote is current, so it wins over the name `origin`.
async fn tracked_remote(
    git: &GitPort,
    repository: &Path,
    branch: &str,
    remotes: &[String],
) -> Result<Option<String>, WorktreeCreateError> {
    let merge = git
        .run(
            &["config", "--get", &format!("branch.{branch}.merge")],
            repository,
        )
        .await?;
    if !merge.succeeded || merge.trimmed_stdout() != format!("refs/heads/{branch}") {
        return Ok(None);
    }
    let remote = git
        .run(
            &["config", "--get", &format!("branch.{branch}.remote")],
            repository,
        )
        .await?;
    Ok(remotes
        .iter()
        .find(|name| remote.succeeded && *name == remote.trimmed_stdout())
        .cloned())
}

/// Git repeats the remote's address in its diagnostics, and an address can
/// carry a credential, so only the reason around it is kept.
fn unavailable(source: &str, outcome: &GitOutcome) -> WorktreeCreateError {
    let reason = outcome
        .stderr
        .split_whitespace()
        .map(|word| {
            if word.contains("://") {
                "the remote:"
            } else {
                word
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    WorktreeCreateError::git_failed(
        format!("The latest {source} could not be fetched, so no worktree was created."),
        &reason,
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::worktree::create::test_support::{git, repository};

    struct Fixture {
        directory: tempfile::TempDir,
        repository: PathBuf,
        base: String,
    }

    impl Fixture {
        fn new() -> Self {
            let directory = tempfile::tempdir().expect("create a fixture root");
            let root = directory.path().join("repository");
            let base = repository(&root);
            Self {
                directory,
                repository: root,
                base,
            }
        }

        /// Add a bare remote holding `main` one commit past the local branch.
        /// Returns that commit, which the repository has never fetched.
        fn remote_ahead(&self, name: &str) -> String {
            let bare = self.directory.path().join(format!("{name}.git"));
            let bare = bare.to_str().expect("a UTF-8 path");
            let clone = self.directory.path().join(format!("{name}-writer"));
            git(&["init", "--bare", "-b", "main", bare], &self.repository);
            git(&["remote", "add", name, bare], &self.repository);
            git(&["push", name, "main"], &self.repository);
            git(
                &["clone", bare, clone.to_str().expect("a UTF-8 path")],
                &self.repository,
            );
            git(&["commit", "--allow-empty", "-m", name], &clone);
            git(&["push", "origin", "main"], &clone);
            git(&["rev-parse", "HEAD"], &clone)
        }

        async fn resolve(&self) -> Result<RepositoryHead, WorktreeCreateError> {
            resolve(&GitPort::new(), &self.repository).await
        }
    }

    #[tokio::test]
    async fn the_remote_default_branch_wins_over_a_stale_unrelated_checkout() {
        let fixture = Fixture::new();
        let latest = fixture.remote_ahead("origin");
        git(&["switch", "-c", "unrelated"], &fixture.repository);
        git(
            &["commit", "--allow-empty", "-m", "unrelated"],
            &fixture.repository,
        );

        let base = fixture.resolve().await.expect("resolve the remote base");

        assert_eq!(base.commit, latest);
        assert_eq!(base.base_ref, "main");
        assert_eq!(
            git(&["rev-parse", "main"], &fixture.repository),
            fixture.base,
            "the local default branch is not moved"
        );
    }

    #[tokio::test]
    async fn a_fork_follows_the_remote_its_default_branch_tracks() {
        let fixture = Fixture::new();
        fixture.remote_ahead("origin");
        let shared = fixture.remote_ahead("upstream");
        git(&["fetch", "upstream"], &fixture.repository);
        git(
            &["branch", "--set-upstream-to", "upstream/main", "main"],
            &fixture.repository,
        );

        let base = fixture.resolve().await.expect("resolve the tracked base");

        assert_eq!(base.commit, shared);
    }

    #[tokio::test]
    async fn without_a_remote_branch_the_local_head_is_the_base() {
        let fixture = Fixture::new();
        assert_eq!(
            fixture.resolve().await.expect("no remote").commit,
            fixture.base
        );

        let empty = fixture.directory.path().join("empty.git");
        let empty = empty.to_str().expect("a UTF-8 path");
        git(&["init", "--bare", empty], &fixture.repository);
        git(&["remote", "add", "origin", empty], &fixture.repository);
        assert_eq!(
            fixture.resolve().await.expect("empty remote").commit,
            fixture.base
        );
    }

    #[tokio::test]
    async fn an_unreachable_remote_refuses_instead_of_using_a_stale_commit() {
        let fixture = Fixture::new();
        fixture.remote_ahead("origin");
        git(&["fetch", "origin"], &fixture.repository);
        git(
            &["remote", "set-head", "origin", "main"],
            &fixture.repository,
        );
        std::fs::remove_dir_all(fixture.directory.path().join("origin.git"))
            .expect("take the remote away");

        let error = fixture.resolve().await.expect_err("refuse a stale base");

        assert!(error
            .to_string()
            .contains("The latest origin/main could not be fetched"));
    }

    #[tokio::test]
    async fn a_fetch_failure_never_repeats_the_remote_address() {
        let fixture = Fixture::new();
        // Port 1 refuses immediately, so nothing leaves this machine.
        git(
            &[
                "remote",
                "add",
                "origin",
                "http://user:password@127.0.0.1:1/repo.git?token=secret",
            ],
            &fixture.repository,
        );

        let error = fixture.resolve().await.expect_err("refuse the base");

        let message = error.to_string();
        assert!(message.contains("The latest origin could not be fetched"));
        for private in ["password", "secret", "127.0.0.1:1/repo"] {
            assert!(!message.contains(private), "{message}");
        }
    }
}
