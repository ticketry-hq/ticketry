use std::{path::Path, time::Duration};

use sha2::{Digest, Sha256};

use crate::worktree::status::{GitOutcome, GitPort, RunOptions};

use super::{MoveCodeError, MoveCodeTransfer, MoveDestination};
use MoveCodeError as Failure;

pub(super) const PROBE: RunOptions = RunOptions {
    max_output_bytes: 64 * 1024,
    timeout: Duration::from_secs(15),
};
const TRANSFER: RunOptions = RunOptions {
    max_output_bytes: 64 * 1024,
    timeout: Duration::from_secs(120),
};

pub(super) fn is_hash(value: &str) -> bool {
    matches!(value.len(), 40 | 64)
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

pub(super) async fn checked(
    git: &GitPort,
    path: &Path,
    args: &[&str],
    failure: Failure,
) -> Result<GitOutcome, Failure> {
    let output = git
        .run_with(args, path, PROBE)
        .await
        .map_err(|_| failure.clone())?;
    if !output.succeeded || output.stdout_truncated || !output.stdout_valid_utf8 {
        return Err(failure);
    }
    Ok(output)
}

pub(super) async fn head(git: &GitPort, checkout: &Path) -> Result<String, Failure> {
    let output = checked(
        git,
        checkout,
        &["rev-parse", "--verify", "HEAD^{commit}"],
        Failure::CheckoutUnavailable,
    )
    .await?;
    let head = output.trimmed_stdout();
    is_hash(head)
        .then(|| head.to_owned())
        .ok_or(Failure::CheckoutUnavailable)
}

pub(super) async fn observed(
    git: &GitPort,
    checkout: &Path,
    repository: String,
) -> Result<MoveDestination, Failure> {
    let branch = checked(
        git,
        checkout,
        &["symbolic-ref", "--quiet", "--short", "HEAD"],
        Failure::CheckoutUnavailable,
    )
    .await?;
    let head = head(git, checkout).await?;
    // Keep status read-only, including Git's index stat cache.
    let state = git
        .run_with(
            &[
                "--no-optional-locks",
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=all",
            ],
            checkout,
            PROBE,
        )
        .await
        .map_err(|_| Failure::CheckoutUnavailable)?;
    if !state.succeeded {
        return Err(Failure::CheckoutUnavailable);
    }
    // Any retained bytes prove a dirty checkout, even with bounded output.
    Ok(MoveDestination {
        module_folder: true,
        worktree_present: true,
        branch: Some(branch.trimmed_stdout().to_owned()),
        head: Some(head),
        dirty: !state.stdout.is_empty() || state.stdout_truncated,
        repository: Some(repository),
    })
}

pub(super) async fn is_ancestor(
    git: &GitPort,
    checkout: &Path,
    ancestor: &str,
    descendant: &str,
) -> Result<bool, Failure> {
    if !is_hash(ancestor) || !is_hash(descendant) {
        return Err(Failure::InvalidRequest);
    }
    let result = git
        .run_with(
            &["merge-base", "--is-ancestor", ancestor, descendant],
            checkout,
            PROBE,
        )
        .await
        .map_err(|_| Failure::CheckoutUnavailable)?;
    Ok(result.succeeded)
}

pub(super) struct Remote {
    pub name: String,
    pub identity: String,
}

pub(super) async fn remote(git: &GitPort, repo: &Path, push: bool) -> Result<Remote, Failure> {
    let listed = checked(git, repo, &["remote"], Failure::MissingRemote).await?;
    let names: Vec<_> = listed
        .stdout
        .lines()
        .filter(|value| !value.is_empty())
        .collect();
    let remote = if names.contains(&"origin") {
        "origin"
    } else if let [only] = names.as_slice() {
        *only
    } else {
        return Err(Failure::MissingRemote);
    };
    let args = if push {
        vec!["remote", "get-url", "--push", remote]
    } else {
        vec!["remote", "get-url", remote]
    };
    let address = checked(git, repo, &args, Failure::MissingRemote).await?;
    let address = address.trimmed_stdout();
    let identity = repository_identity(address).ok_or(Failure::MissingRemote)?;
    Ok(Remote {
        name: remote.to_owned(),
        identity: format!("{:x}", Sha256::digest(identity.as_bytes())),
    })
}

/// Disposable local bare remotes, for this crate's tests and for other
/// crates' tests through the off-by-default `local-file-remotes` feature.
const LOCAL_FILE_REMOTES: bool = cfg!(any(test, feature = "local-file-remotes"));

pub(super) fn repository_identity(address: &str) -> Option<String> {
    if LOCAL_FILE_REMOTES && Path::new(address).is_absolute() {
        // This permits disposable local bare remotes in tests only.
        return Some(
            Path::new(address)
                .canonicalize()
                .ok()?
                .to_string_lossy()
                .into_owned(),
        );
    }
    let safe = ticketry_board_sync::board_repository_address(address)?;
    if let Ok(url) = reqwest::Url::parse(&safe) {
        let host = url.host_str()?;
        let port = url
            .port()
            .map(|port| format!(":{port}"))
            .unwrap_or_default();
        return Some(format!("{host}{port}/{}", common_remote_path(url.path())));
    }
    let (peer, path) = safe.split_once(':')?;
    let host = peer.rsplit('@').next()?.to_ascii_lowercase();
    Some(format!("{host}/{}", common_remote_path(path)))
}

fn common_remote_path(path: &str) -> &str {
    let path = path.trim_matches('/');
    path.strip_suffix(".git").unwrap_or(path)
}

pub(super) enum PushOutcome {
    Pushed,
    Rejected,
    Unconfirmed,
}

pub(super) async fn push(
    git: &GitPort,
    checkout: &Path,
    remote: &str,
    transfer: &MoveCodeTransfer,
) -> PushOutcome {
    // A named remote can push to several URLs. One rejected ref does not
    // settle the outcome for another destination.
    let single_push_url = checked(
        git,
        checkout,
        &["remote", "get-url", "--push", "--all", remote],
        Failure::PushFailed,
    )
    .await
    .is_ok_and(|output| output.stdout.lines().count() == 1);
    let refspec = format!("{}:refs/heads/{}", transfer.commit, transfer.branch);
    let Ok(output) = network_command(
        git,
        checkout,
        &["push", "--porcelain", "--", remote, &refspec],
        TRANSFER,
    )
    .await
    else {
        return PushOutcome::Unconfirmed;
    };
    if output.succeeded {
        return PushOutcome::Pushed;
    }
    if single_push_url && rejected_ref(&output, &refspec) {
        return PushOutcome::Rejected;
    }
    PushOutcome::Unconfirmed
}

fn rejected_ref(output: &GitOutcome, refspec: &str) -> bool {
    if output.stdout_truncated || !output.stdout_valid_utf8 {
        return false;
    }
    let mut lines = output.stdout.lines();
    let (Some(destination), Some(status), Some("Done"), None) =
        (lines.next(), lines.next(), lines.next(), lines.next())
    else {
        return false;
    };
    let Some((reference, summary)) = status
        .strip_prefix("!\t")
        .and_then(|row| row.split_once('\t'))
    else {
        return false;
    };
    destination.starts_with("To ")
        && reference == refspec
        && (summary.starts_with("[rejected] ") || summary.starts_with("[remote rejected] "))
}

pub(super) async fn fast_forward(
    git: &GitPort,
    checkout: &Path,
    commit: &str,
) -> Result<(), Failure> {
    let output = git
        .run_with(
            &[
                "merge",
                "--ff-only",
                "--no-edit",
                "--no-overwrite-ignore",
                commit,
            ],
            checkout,
            PROBE,
        )
        .await
        .map_err(|_| Failure::DestinationApplyFailed)?;
    if output.succeeded {
        return Ok(());
    }
    // The Git port sets LC_ALL=C. Use Git's refusal without exposing paths
    // or other diagnostics from the destination checkout.
    if output.stderr.lines().any(|line| {
        matches!(
            line,
            "error: The following untracked working tree files would be overwritten by merge:"
                | "error: Updating the following directories would lose untracked files in them:"
        )
    }) {
        return Err(Failure::DestinationFilesWouldBeOverwritten);
    }
    Err(Failure::DestinationApplyFailed)
}

pub(super) async fn transfer(
    git: &GitPort,
    repo: &Path,
    command: &[&str],
    failure: Failure,
) -> Result<(), Failure> {
    transfer_with(git, repo, command, failure, TRANSFER).await
}

pub(super) async fn transfer_with(
    git: &GitPort,
    repo: &Path,
    command: &[&str],
    failure: Failure,
    options: RunOptions,
) -> Result<(), Failure> {
    let completed = network_command(git, repo, command, options)
        .await
        .map_err(|_| failure.clone())?;
    completed.succeeded.then_some(()).ok_or(failure)
}

/// A network Git command restricted to the approved transports.
async fn network_command(
    git: &GitPort,
    repo: &Path,
    command: &[&str],
    options: RunOptions,
) -> Result<GitOutcome, crate::worktree::status::WorktreeStatusError> {
    let mut arguments = vec![
        "-c",
        "protocol.allow=never",
        "-c",
        "protocol.http.allow=always",
        "-c",
        "protocol.https.allow=always",
        "-c",
        "protocol.ssh.allow=always",
        "-c",
        "protocol.git.allow=always",
    ];
    if LOCAL_FILE_REMOTES {
        arguments.extend(["-c", "protocol.file.allow=always"]);
    }
    arguments.extend_from_slice(command);
    git.run_with(&arguments, repo, options).await
}
