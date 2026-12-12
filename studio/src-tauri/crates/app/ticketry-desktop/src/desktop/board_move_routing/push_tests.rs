use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

use super::fixture::{git, MovePair};
use super::send_to_tests::{assert_fresh_chat, edit_source, permit, routed, send_to};
use crate::desktop::{board_commands::move_code::ConfirmedBy, board_move_command::MoveResult};

fn reject_push(pair: &MovePair) -> PathBuf {
    let origin = pair.origin();
    let hooks = origin.join("hooks");
    git(
        &origin,
        &["config", "core.hooksPath", hooks.to_str().unwrap()],
    );
    let hook = hooks.join("pre-receive");
    fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o700)).unwrap();
    hook
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_rejected_push_releases_the_move_and_retry_uses_the_current_work() {
    let pair = MovePair::start(false).await;
    pair.laptop.accept_launches(true).await;
    edit_source(&pair);
    let origin = pair.origin();
    let refs = ["for-each-ref", "--format=%(refname) %(objectname)"];
    let remote_before = git(&origin, &refs);
    let source_before = git(&pair.source_checkout, &["rev-parse", "HEAD"]);
    let status_before = git(&pair.source_checkout, &["status", "--porcelain"]);
    let hook = reject_push(&pair);
    let permit = permit(&pair, ConfirmedBy::Source);

    let result = routed(&pair, send_to(&pair, permit.clone())).await;
    let MoveResult::Refused {
        reason,
        code_copied: false,
        retry_same_operation: true,
    } = result
    else {
        panic!("expected a retryable refusal, got {result:?}");
    };
    assert!(
        reason.contains("Git could not push the ticket branch"),
        "{reason}"
    );
    assert_eq!(git(&origin, &refs), remote_before);
    assert_eq!(
        git(&pair.source_checkout, &["rev-parse", "HEAD"]),
        source_before
    );
    assert_eq!(
        git(&pair.source_checkout, &["status", "--porcelain"]),
        status_before
    );
    assert_eq!(pair.links.sent("receive_move_code"), 0);
    assert_eq!(pair.laptop.starts(), 0);
    assert!(pair
        .run(&pair.desk, &pair.source_run)
        .await
        .unwrap()
        .ended_at
        .is_none());

    fs::remove_file(hook).unwrap();
    fs::write(pair.source_checkout.join("after-refusal.txt"), "new edit\n").unwrap();
    let result = routed(&pair, send_to(&pair, permit)).await;
    assert_fresh_chat(&pair, &result).await;
    let checkout = pair.laptop.chat.starts.lock().unwrap()[0]
        .worktree_path
        .clone();
    assert_eq!(
        fs::read_to_string(std::path::Path::new(&checkout).join("after-refusal.txt")).unwrap(),
        "new edit\n"
    );
    assert_eq!(pair.links.sent("receive_move_code"), 1);
    assert!(pair
        .run(&pair.desk, &pair.source_run)
        .await
        .unwrap()
        .ended_at
        .is_some());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_rejected_retry_keeps_the_binding_when_receive_already_ran() {
    let pair = MovePair::start(false).await;
    pair.laptop.accept_launches(true).await;
    edit_source(&pair);
    let permit = permit(&pair, ConfirmedBy::Source);
    *pair.links.lose_reply.lock().unwrap() = Some("receive_move_code");

    let result = routed(&pair, send_to(&pair, permit.clone())).await;
    assert!(matches!(result, MoveResult::Pending), "{result:?}");
    let branch = format!("refs/heads/{}", pair.branch);
    let pushed = git(&pair.origin(), &["rev-parse", &branch]);
    git(&pair.origin(), &["update-ref", "-d", &branch, &pushed]);
    let hook = reject_push(&pair);

    let result = routed(&pair, send_to(&pair, permit.clone())).await;
    assert!(matches!(result, MoveResult::Pending), "{result:?}");
    assert_eq!(pair.links.sent("receive_move_code"), 1);
    assert_eq!(pair.laptop.starts(), 0);

    fs::remove_file(hook).unwrap();
    let newer_edit = pair.source_checkout.join("newer-edit.txt");
    fs::write(&newer_edit, "another edit\n").unwrap();
    let result = routed(&pair, send_to(&pair, permit.clone())).await;
    assert!(matches!(result, MoveResult::Pending), "{result:?}");
    assert_eq!(pair.links.sent("receive_move_code"), 1);
    fs::remove_file(newer_edit).unwrap();

    let result = routed(&pair, send_to(&pair, permit)).await;
    assert_fresh_chat(&pair, &result).await;
    assert_eq!(git(&pair.origin(), &["rev-parse", &branch]), pushed);
    assert_eq!(pair.links.sent("receive_move_code"), 2);
}
