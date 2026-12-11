use std::{
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    sync::atomic::Ordering,
};

use crate::worktree::create::test_support::git;

use super::test_fixtures::MoveFixture;
use super::*;

#[tokio::test]
async fn move_preflights_then_retries_checkpoint_and_advances_two_disposable_git_repositories() {
    let fixture = MoveFixture::new().await;
    let MoveFixture {
        root,
        origin,
        task_id,
        source,
        peer,
        source_path,
        branch,
        ..
    } = &fixture;
    let (root, origin, task_id, source, source_path, branch) =
        (root, origin, task_id.as_str(), source, source_path, branch.as_str());
    peer.reject_receive.store(true, Ordering::SeqCst);
    let source_before = git(&["rev-parse", "HEAD"], source_path);

    std::fs::write(source_path.join(".env"), "local-only").unwrap();
    std::fs::write(source_path.join("README.md"), "tracked edit\n").unwrap();
    std::fs::write(source_path.join("new-file.md"), "new work\n").unwrap();
    git(&["add", "new-file.md"], &source_path);
    let state_before = git(&["status", "--porcelain"], &source_path);

    let source_index = PathBuf::from(git(
        &["rev-parse", "--path-format=absolute", "--git-path", "index"],
        &source_path,
    ));
    let index_before = std::fs::read(&source_index).unwrap();

    let operation_id = uuid::Uuid::new_v4().to_string();
    let refused = source
        .move_worktree_code(&operation_id, &task_id, peer)
        .await;
    assert_eq!(refused, Err(MoveCodeError::DestinationUnreachable));
    assert_eq!(std::fs::read(&source_index).unwrap(), index_before);
    assert_eq!(git(&["rev-parse", "HEAD"], &source_path), source_before);
    assert_eq!(git(&["status", "--porcelain"], &source_path), state_before);
    assert!(
        !peer
            .operations
            .observe_move_worktree_code(&task_id)
            .await
            .unwrap()
            .worktree_present
    );

    let pushed = git(&["rev-parse", &branch], &origin);
    peer.reject_receive.store(false, Ordering::SeqCst);
    peer.lose_receipt.store(true, Ordering::SeqCst);
    assert_eq!(
        source
            .move_worktree_code(&operation_id, &task_id, peer)
            .await,
        Err(MoveCodeError::DestinationUnreachable)
    );
    let applied = peer
        .operations
        .observe_move_worktree_code(&task_id)
        .await
        .unwrap();
    assert_eq!(applied.head.as_deref(), Some(pushed.as_str()));
    assert!(!applied.dirty);
    assert_eq!(std::fs::read(&source_index).unwrap(), index_before);
    assert_eq!(git(&["rev-parse", "HEAD"], &source_path), source_before);
    assert_eq!(
        git(
            &["--no-optional-locks", "status", "--porcelain"],
            &source_path
        ),
        state_before
    );

    peer.lose_receipt.store(false, Ordering::SeqCst);
    std::fs::write(
        source_path.join("README.md"),
        "changed after lost receipt\n",
    )
    .unwrap();
    assert_eq!(
        source
            .move_worktree_code(&operation_id, &task_id, peer)
            .await,
        Err(MoveCodeError::SourceChanged)
    );
    assert_eq!(
        peer.operations
            .observe_move_worktree_code(&task_id)
            .await
            .unwrap(),
        applied
    );
    assert_eq!(std::fs::read(&source_index).unwrap(), index_before);
    assert_eq!(git(&["rev-parse", "HEAD"], &source_path), source_before);
    assert_eq!(git(&["rev-parse", &branch], &origin), pushed);
    assert_eq!(
        std::fs::read_to_string(source_path.join("README.md")).unwrap(),
        "changed after lost receipt\n"
    );
    std::fs::write(source_path.join("README.md"), "tracked edit\n").unwrap();
    let moved = source
        .move_worktree_code(&operation_id, &task_id, peer)
        .await
        .unwrap();
    assert_eq!(peer.bound.lock().unwrap().take().as_ref(), Some(&moved));
    assert_eq!(moved.commit, pushed);
    assert_eq!(git(&["rev-parse", "HEAD"], &source_path), pushed);
    assert!(!serde_json::to_string(&moved)
        .unwrap()
        .contains(root.path().to_str().unwrap()));
    assert_eq!(
        git(&["log", "-1", "--format=%s"], &source_path),
        "sync checkpoint"
    );
    assert_eq!(git(&["status", "--porcelain"], &source_path), "");
    let destination_path = PathBuf::from(
        peer.operations
            .status_service()
            .status(&task_id)
            .await
            .unwrap()
            .path
            .unwrap(),
    );
    assert_eq!(git(&["rev-parse", "HEAD"], &destination_path), pushed);
    assert_eq!(
        peer.operations
            .verified_move_checkout(&moved)
            .await
            .unwrap(),
        destination_path.canonicalize().unwrap()
    );
    assert!(!destination_path.join(".env").exists());
    assert_eq!(
        std::fs::read_to_string(source_path.join(".env")).unwrap(),
        "local-only"
    );
    assert_eq!(
        std::fs::read_to_string(destination_path.join("new-file.md")).unwrap(),
        "new work\n"
    );

    // A second transfer fast-forwards the current checkout on its own Mac.
    std::fs::write(source_path.join("README.md"), "later source edit\n").unwrap();
    let second = uuid::Uuid::new_v4().to_string();
    let moved_again = source
        .move_worktree_code(&second, &task_id, peer)
        .await
        .unwrap();
    assert_eq!(
        git(&["rev-parse", "HEAD"], &destination_path),
        moved_again.commit
    );
    assert_eq!(
        peer.operations.verified_move_checkout(&moved).await,
        Err(MoveCodeError::DestinationApplyFailed)
    );

    assert_eq!(
        peer.bound.lock().unwrap().take().as_ref(),
        Some(&moved_again)
    );

    // Explicit push rejection leaves both real worktrees unchanged.
    let hooks = root.path().join("fixture-hooks");
    std::fs::create_dir(&hooks).unwrap();
    let hook = hooks.join("pre-receive");
    std::fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o700)).unwrap();
    git(
        &["config", "core.hooksPath", hooks.to_str().unwrap()],
        &origin,
    );
    std::fs::write(source_path.join("README.md"), "not pushed\n").unwrap();
    let state_before = git(&["status", "--porcelain"], &source_path);
    let last = uuid::Uuid::new_v4().to_string();
    assert_eq!(
        source.move_worktree_code(&last, &task_id, peer).await,
        Err(MoveCodeError::PushFailed)
    );
    assert_eq!(git(&["status", "--porcelain"], &source_path), state_before);
    assert_eq!(
        git(&["rev-parse", "HEAD"], &source_path),
        moved_again.commit
    );
    assert_eq!(git(&["rev-parse", &branch], &origin), moved_again.commit);

    // A separate Move observes current destination state afresh.
    peer.bound.lock().unwrap().take();
    let last = uuid::Uuid::new_v4().to_string();
    // Dirty and divergent destinations each refuse before a remote update.
    std::fs::write(destination_path.join("README.md"), "destination edit\n").unwrap();
    assert!(matches!(
        source.move_worktree_code(&last, &task_id, peer).await,
        Err(MoveCodeError::DestinationConflict(_))
    ));
    git(
        &["commit", "-am", "destination-only commit"],
        &destination_path,
    );
    assert!(matches!(
        source.move_worktree_code(&last, &task_id, peer).await,
        Err(MoveCodeError::DestinationConflict(_))
    ));
    assert_eq!(git(&["rev-parse", &branch], &origin), moved_again.commit);
    assert_eq!(git(&["status", "--porcelain"], &source_path), state_before);
}
