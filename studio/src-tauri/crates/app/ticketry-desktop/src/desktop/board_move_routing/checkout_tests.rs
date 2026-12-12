use std::{fs, path::PathBuf};

use super::fixture::{git, MovePair};
use super::send_to_tests::{assert_fresh_chat, edit_source, permit, routed, send_to};
use crate::desktop::{board_commands::move_code::ConfirmedBy, board_move_command::MoveResult};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_ignored_destination_file_explains_the_block_and_retries_the_pinned_commit() {
    let pair = MovePair::start(false).await;
    pair.laptop.accept_launches(true).await;
    let checkout = pair
        .laptop
        .side
        .worktrees
        .create()
        .create(&pair.task, &uuid::Uuid::new_v4().to_string())
        .await
        .unwrap();
    let checkout = PathBuf::from(checkout.path.unwrap());
    let private_file = checkout.join(".env");
    fs::write(&private_file, "private destination value\n").unwrap();

    edit_source(&pair);
    fs::write(
        pair.source_checkout.join(".env"),
        "intentional tracked value\n",
    )
    .unwrap();
    git(&pair.source_checkout, &["add", "--force", "--", ".env"]);
    git(
        &pair.source_checkout,
        &["commit", "-m", "Track the fixture environment file"],
    );
    pair.publish_workspaces().await;
    let source_before = git(&pair.source_checkout, &["rev-parse", "HEAD"]);
    let destination_before = git(&checkout, &["rev-parse", "HEAD"]);
    let branch = format!("refs/heads/{}", pair.branch);
    let request = permit(&pair, ConfirmedBy::Source);

    let result = routed(&pair, send_to(&pair, request.clone())).await;
    let MoveResult::CheckoutBlocked { reason } = result else {
        panic!("expected an actionable refusal, got {result:?}");
    };
    assert!(
        reason.contains("Git would overwrite untracked files"),
        "{reason}"
    );
    assert!(
        reason.contains("safe location on the destination Mac"),
        "{reason}"
    );
    assert_eq!(pair.laptop.starts(), 0);
    assert_eq!(pair.links.sent("finish_move_destination"), 0);
    assert!(pair
        .run(&pair.desk, &pair.source_run)
        .await
        .unwrap()
        .ended_at
        .is_none());
    assert_eq!(
        git(&pair.source_checkout, &["rev-parse", "HEAD"]),
        source_before
    );
    assert_eq!(git(&checkout, &["rev-parse", "HEAD"]), destination_before);
    assert_eq!(
        fs::read_to_string(&private_file).unwrap(),
        "private destination value\n"
    );
    let pushed = git(&pair.origin(), &["rev-parse", &branch]);

    let other = routed(&pair, send_to(&pair, permit(&pair, ConfirmedBy::Source))).await;
    assert!(
        matches!(other, MoveResult::Refused { reason, .. } if reason.contains("different Move"))
    );
    let saved = pair.origin().with_file_name("preserved-destination.env");
    fs::rename(&private_file, &saved).unwrap();
    let result = routed(&pair, send_to(&pair, request)).await;
    assert_fresh_chat(&pair, &result).await;
    assert_eq!(git(&pair.origin(), &["rev-parse", &branch]), pushed);
    assert_eq!(git(&checkout, &["rev-parse", "HEAD"]), pushed);
    assert_eq!(
        fs::read_to_string(&saved).unwrap(),
        "private destination value\n"
    );
    assert_eq!(
        fs::read_to_string(&private_file).unwrap(),
        "intentional tracked value\n"
    );
    assert_eq!(pair.links.sent("finish_move_destination"), 1);
}
