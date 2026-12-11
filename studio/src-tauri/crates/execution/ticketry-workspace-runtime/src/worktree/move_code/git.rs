use std::{path::Path, time::Duration};

use sha2::{Digest, Sha256};

use crate::worktree::status::{GitOutcome, GitPort, RunOptions};

use super::{MoveCodeError, MoveDestination};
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

pub(super) async fn transfer(
    git: &GitPort,
    repo: &Path,
    command: &[&str],
    failure: Failure,
) -> Result<(), Failure> {
    transfer_with(git, repo, command, failure, TRANSFER).await
}

/// A network Git command restricted to the approved transports.
pub(super) async fn transfer_with(
    git: &GitPort,
    repo: &Path,
    command: &[&str],
    failure: Failure,
    options: RunOptions,
) -> Result<(), Failure> {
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
    let completed = git
        .run_with(&arguments, repo, options)
        .await
        .map_err(|_| failure.clone())?;
    completed.succeeded.then_some(()).ok_or(failure)
}
