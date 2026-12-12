use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use crate::worktree::status::GitPort;

use super::{git, MoveCodeError};
use MoveCodeError as Failure;

pub(super) struct Checkpoint {
    directory: tempfile::TempDir,
    pub commit: String,
    base: String,
    branch: String,
    tree: String,
    index: PathBuf,
    initial_index: Option<Vec<u8>>,
}

impl Checkpoint {
    pub(super) async fn prepare(
        git: &GitPort,
        checkout: &Path,
        branch: &str,
        base: &str,
    ) -> Result<Self, Failure> {
        let directory = tempfile::tempdir().map_err(|_| Failure::CheckpointFailed)?;
        let index = git::checked(
            git,
            checkout,
            &["rev-parse", "--path-format=absolute", "--git-path", "index"],
            Failure::CheckpointFailed,
        )
        .await?;
        let index = PathBuf::from(index.trimmed_stdout());
        if !index.is_absolute() {
            return Err(Failure::CheckpointFailed);
        }
        let initial_index = read_index(&index)?;
        let candidate = directory.path().join("index");
        let tree = stage(git, checkout, &candidate, initial_index.as_deref(), base).await?;
        let date = git::checked(
            git,
            checkout,
            &["show", "-s", "--format=%cI", base],
            Failure::CheckpointFailed,
        )
        .await?;
        // A retry on the same checkout, base and tree recreates the same commit.
        let commit = indexed(
            git,
            checkout,
            &candidate,
            Some(date.trimmed_stdout()),
            &["commit-tree", &tree, "-p", base, "-m", "sync checkpoint"],
        )
        .await?;
        let commit = commit.trim();
        if !git::is_hash(commit) {
            return Err(Failure::CheckpointFailed);
        }
        Ok(Self {
            directory,
            commit: commit.to_owned(),
            base: base.to_owned(),
            branch: branch.to_owned(),
            tree,
            index,
            initial_index,
        })
    }

    pub(super) async fn finalize(&self, git: &GitPort, checkout: &Path) -> Result<(), Failure> {
        let candidate = self.directory.path().join("latest");
        let tree = stage(
            git,
            checkout,
            &candidate,
            self.initial_index.as_deref(),
            &self.base,
        )
        .await?;
        if tree != self.tree {
            return Err(Failure::SourceChanged);
        }
        let mut index_lock = IndexLock::open(&self.index)?;
        if read_index(&self.index)? != self.initial_index {
            return Err(Failure::SourceChanged);
        }
        let reference = format!("refs/heads/{}", self.branch);
        let current_branch = git::checked(
            git,
            checkout,
            &["symbolic-ref", "--quiet", "HEAD"],
            Failure::SourceChanged,
        )
        .await?;
        if current_branch.trimmed_stdout() != reference {
            return Err(Failure::SourceChanged);
        }
        // Publish a full index only after the branch compare-and-set. Before
        // the compare-and-set, failures have touched only the scratch index.
        let index_bytes = fs::read(candidate).map_err(|_| Failure::CheckpointFailed)?;
        index_lock.write(&index_bytes)?;
        git::checked(
            git,
            checkout,
            &["update-ref", &reference, &self.commit, &self.base],
            Failure::SourceChanged,
        )
        .await?;
        if index_lock.publish(&self.index).is_err() {
            git::checked(
                git,
                checkout,
                &["update-ref", &reference, &self.base, &self.commit],
                Failure::SourceChanged,
            )
            .await?;
            return Err(Failure::CheckpointFailed);
        }
        Ok(())
    }
}

async fn stage(
    git: &GitPort,
    checkout: &Path,
    index: &Path,
    initial_index: Option<&[u8]>,
    base: &str,
) -> Result<String, Failure> {
    // A staged removal can turn a previously tracked file into an ignored
    // working copy before the next commit.
    if let Some(bytes) = initial_index {
        fs::write(index, bytes).map_err(|_| Failure::CheckpointFailed)?;
    } else {
        indexed(git, checkout, index, None, &["read-tree", "--empty"]).await?;
    }
    check_ignored_additions(git, checkout, index, base).await?;
    indexed(git, checkout, index, None, &["add", "--all", "--", "."]).await?;
    indexed(git, checkout, index, None, &["write-tree"])
        .await
        .map(|tree| tree.trim().to_owned())
}

async fn check_ignored_additions(
    git: &GitPort,
    checkout: &Path,
    index: &Path,
    base: &str,
) -> Result<(), Failure> {
    let ignored = indexed(
        git,
        checkout,
        index,
        None,
        &[
            "ls-files",
            "--cached",
            "--ignored",
            "--exclude-standard",
            "-z",
        ],
    )
    .await?;
    if ignored.is_empty() {
        return Ok(());
    }
    // Keep paths already tracked at the base. Newly indexed ignored paths
    // need an explicit decision from the user before they can be published.
    let mut args = vec![
        "--literal-pathspecs",
        "diff",
        "--cached",
        "--name-only",
        "--diff-filter=A",
        "--no-renames",
        "--ignore-submodules=none",
        "--ita-visible-in-index",
        "-z",
        base,
        "--",
    ];
    args.extend(ignored.split_terminator('\0'));
    let added = indexed(git, checkout, index, None, &args).await?;
    if !added.is_empty() {
        return Err(Failure::IgnoredSourceAdditions);
    }
    Ok(())
}

async fn indexed(
    git: &GitPort,
    checkout: &Path,
    index: &Path,
    date: Option<&str>,
    args: &[&str],
) -> Result<String, Failure> {
    let result = git
        .run_move_index(args, checkout, git::PROBE, Some(index), date)
        .await
        .map_err(|_| Failure::CheckpointFailed)?;
    if !result.succeeded || result.stdout_truncated || !result.stdout_valid_utf8 {
        return Err(Failure::CheckpointFailed);
    }
    Ok(result.stdout)
}

fn read_index(path: &Path) -> Result<Option<Vec<u8>>, Failure> {
    match fs::read(path) {
        Ok(index) => Ok(Some(index)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(Failure::CheckpointFailed),
    }
}

/// Use Git's lock name to avoid discarding staged work from another command.
struct IndexLock {
    file: fs::File,
    path: Option<PathBuf>,
}

impl IndexLock {
    fn open(index: &Path) -> Result<Self, Failure> {
        let mut path = index.as_os_str().to_owned();
        path.push(".lock");
        let path = PathBuf::from(path);
        let file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|_| Failure::SourceChanged)?;
        Ok(Self {
            file,
            path: Some(path),
        })
    }

    fn write(&self, bytes: &[u8]) -> Result<(), Failure> {
        (&self.file)
            .write_all(bytes)
            .and_then(|_| self.file.sync_all())
            .map_err(|_| Failure::CheckpointFailed)
    }

    fn publish(&mut self, index: &Path) -> Result<(), Failure> {
        let path = self.path.as_ref().ok_or(Failure::CheckpointFailed)?;
        fs::rename(path, index).map_err(|_| Failure::CheckpointFailed)?;
        self.path = None;
        Ok(())
    }
}

impl Drop for IndexLock {
    fn drop(&mut self) {
        if let Some(path) = &self.path {
            let _ = fs::remove_file(path);
        }
    }
}
