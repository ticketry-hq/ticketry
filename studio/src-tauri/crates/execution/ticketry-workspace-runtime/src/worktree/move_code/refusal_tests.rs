//! Move is refused with a plain reason before anything changes when a Mac
//! has no usable Git remote or the source Mac cannot push.

use std::{os::unix::fs::PermissionsExt, path::PathBuf};

use crate::worktree::create::test_support::git;

use super::test_fixtures::MoveFixture;
use super::*;

fn index_bytes(checkout: &std::path::Path) -> Vec<u8> {
    let index = PathBuf::from(git(
        &["rev-parse", "--path-format=absolute", "--git-path", "index"],
        checkout,
    ));
    std::fs::read(index).unwrap()
}

#[tokio::test]
async fn move_is_refused_with_a_plain_reason_when_the_source_has_no_git_remote() {
    let fixture = MoveFixture::new().await;
    let MoveFixture {
        source,
        peer,
        source_path,
        source_repository,
        task_id,
        ..
    } = &fixture;
    std::fs::write(source_path.join("README.md"), "uncommitted edit\n").unwrap();
    let head_before = git(&["rev-parse", "HEAD"], source_path);
    let status_before = git(&["status", "--porcelain"], source_path);
    let index_before = index_bytes(source_path);
    git(&["remote", "remove", "origin"], source_repository);

    // Target readiness reads the source checkout first, then its push access.
    assert_eq!(
        source.observe_move_worktree_code(task_id).await,
        Err(MoveCodeError::MissingRemote)
    );
    assert_eq!(
        source.check_move_push(task_id).await,
        Err(MoveCodeError::MissingRemote)
    );
    let operation = uuid::Uuid::new_v4().to_string();
    let refused = source.move_worktree_code(&operation, task_id, peer).await;
    assert_eq!(refused, Err(MoveCodeError::MissingRemote));
    assert_eq!(
        refused.unwrap_err().to_string(),
        "The module has no usable Git remote."
    );

    // Nothing was fenced, checkpointed or pushed, and the destination is untouched.
    assert!(peer.bound.lock().unwrap().is_none());
    assert_eq!(git(&["rev-parse", "HEAD"], source_path), head_before);
    assert_eq!(git(&["status", "--porcelain"], source_path), status_before);
    assert_eq!(index_bytes(source_path), index_before);
    assert_eq!(fixture.remote_branch(), None);
    assert!(
        !peer
            .operations
            .observe_move_worktree_code(task_id)
            .await
            .unwrap()
            .worktree_present
    );
}

#[tokio::test]
async fn move_is_refused_when_the_destination_module_folder_has_no_git_remote() {
    let fixture = MoveFixture::new().await;
    let destination = fixture.root.path().join("destination-repo");
    git(&["remote", "remove", "origin"], &destination);
    assert_eq!(
        fixture
            .peer
            .operations
            .observe_move_worktree_code(&fixture.task_id)
            .await,
        Err(MoveCodeError::MissingRemote)
    );
    let head_before = git(&["rev-parse", "HEAD"], &fixture.source_path);
    let operation = uuid::Uuid::new_v4().to_string();
    assert_eq!(
        fixture
            .source
            .move_worktree_code(&operation, &fixture.task_id, &fixture.peer)
            .await,
        Err(MoveCodeError::MissingRemote)
    );
    assert!(fixture.peer.bound.lock().unwrap().is_none());
    assert_eq!(
        git(&["rev-parse", "HEAD"], &fixture.source_path),
        head_before
    );
    assert_eq!(fixture.remote_branch(), None);
}

#[tokio::test]
async fn push_check_reports_a_source_that_cannot_push_without_changing_the_remote() {
    let fixture = MoveFixture::new().await;
    let MoveFixture {
        source,
        source_path,
        source_repository,
        task_id,
        branch,
        ..
    } = &fixture;

    // A reachable remote passes, and the dry run creates no branch there.
    assert_eq!(source.check_move_push(task_id).await, Ok(()));
    assert_eq!(fixture.remote_branch(), None);

    // The check is about access, not the branch's position: a remote branch
    // the source has not fetched (as after a lost Move reply) still passes.
    let elsewhere = fixture.root.path().join("destination-repo");
    git(&["checkout", "-b", branch], &elsewhere);
    std::fs::write(elsewhere.join("other.md"), "other Mac\n").unwrap();
    git(&["add", "other.md"], &elsewhere);
    git(&["commit", "-m", "other Mac commit"], &elsewhere);
    git(&["push", "origin", branch], &elsewhere);
    let remote_before = fixture.remote_branch();
    assert!(remote_before.is_some());
    assert_eq!(source.check_move_push(task_id).await, Ok(()));
    assert_eq!(fixture.remote_branch(), remote_before);

    // The source's own pre-push hook neither runs nor refuses the check.
    let hooks = fixture.root.path().join("source-hooks");
    std::fs::create_dir(&hooks).unwrap();
    let marker = fixture.root.path().join("pre-push-ran");
    let hook = hooks.join("pre-push");
    std::fs::write(
        &hook,
        format!("#!/bin/sh\ntouch '{}'\nexit 1\n", marker.display()),
    )
    .unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o700)).unwrap();
    git(
        &["config", "core.hooksPath", hooks.to_str().unwrap()],
        source_repository,
    );
    assert_eq!(source.check_move_push(task_id).await, Ok(()));
    assert!(!marker.exists());

    // A push address that is not a repository cannot be pushed to. The
    // fetch address still works, so only the push check can catch this.
    let unusable = fixture.root.path().join("not-a-repository");
    std::fs::create_dir(&unusable).unwrap();
    git(
        &["remote", "set-url", "--push", "origin", unusable.to_str().unwrap()],
        source_repository,
    );
    let head_before = git(&["rev-parse", "HEAD"], source_path);
    assert!(source.observe_move_worktree_code(task_id).await.is_ok());
    let refused = source.check_move_push(task_id).await;
    assert_eq!(refused, Err(MoveCodeError::PushFailed));
    assert_eq!(
        refused.unwrap_err().to_string(),
        "Git could not push the ticket branch."
    );
    assert_eq!(fixture.remote_branch(), remote_before);
    assert_eq!(git(&["rev-parse", "HEAD"], source_path), head_before);
    assert_eq!(std::fs::read_dir(&unusable).unwrap().count(), 0);
}

#[tokio::test]
async fn a_ticket_turn_refusal_from_the_peer_stops_move_before_any_checkpoint_or_push() {
    let fixture = MoveFixture::new().await;
    let MoveFixture {
        source,
        peer,
        source_path,
        task_id,
        ..
    } = &fixture;
    std::fs::write(source_path.join("README.md"), "uncommitted edit\n").unwrap();
    let head_before = git(&["rev-parse", "HEAD"], source_path);
    let status_before = git(&["status", "--porcelain"], source_path);
    let index_before = index_bytes(source_path);
    *peer.observe_refusal.lock().unwrap() = Some(MoveCodeError::SourceTicketInTurn);

    let operation = uuid::Uuid::new_v4().to_string();
    let refused = source.move_worktree_code(&operation, task_id, peer).await;
    assert_eq!(refused, Err(MoveCodeError::SourceTicketInTurn));
    assert_eq!(
        refused.unwrap_err().to_string(),
        "A run on this ticket is still in a turn on the source Mac."
    );
    assert!(peer.bound.lock().unwrap().is_none());
    assert_eq!(git(&["rev-parse", "HEAD"], source_path), head_before);
    assert_eq!(git(&["status", "--porcelain"], source_path), status_before);
    assert_eq!(index_bytes(source_path), index_before);
    assert_eq!(fixture.remote_branch(), None);
}
