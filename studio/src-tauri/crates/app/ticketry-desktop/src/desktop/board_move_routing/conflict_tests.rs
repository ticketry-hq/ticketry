//! Both Macs changed the ticket's checkout: Move stops with nothing changed.

use super::fixture::{git, MovePair};
use super::send_to_tests::{edit_source, permit, routed, send_to};
use crate::desktop::{board_commands::move_code::ConfirmedBy, board_move_command::MoveResult};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_changed_destination_checkout_is_a_conflict_that_names_both_macs() {
    let pair = MovePair::start(false).await;
    pair.laptop.accept_launches(true).await;
    edit_source(&pair);
    let laptop_checkout = pair
        .laptop
        .side
        .worktrees
        .create()
        .create(&pair.task, &uuid::Uuid::new_v4().to_string())
        .await
        .unwrap();
    let laptop_checkout = std::path::PathBuf::from(laptop_checkout.path.unwrap());
    std::fs::write(laptop_checkout.join("README.md"), "laptop edit\n").unwrap();
    pair.publish_workspaces().await;
    let source_before = git(&pair.source_checkout, &["status", "--porcelain"]);
    let source_head = git(&pair.source_checkout, &["rev-parse", "HEAD"]);
    let remote_before = git(
        &pair.origin(),
        &["for-each-ref", "--format=%(refname) %(objectname)"],
    );

    let result = routed(&pair, send_to(&pair, permit(&pair, ConfirmedBy::Source))).await;

    let MoveResult::Conflict {
        source_mac_name,
        destination_mac_name,
    } = &result
    else {
        panic!("a changed destination must be a conflict, got {result:?}");
    };
    assert_eq!(source_mac_name, "Desk");
    assert_eq!(destination_mac_name, "Laptop");
    assert_eq!(pair.laptop.starts(), 0);
    assert_eq!(pair.links.sent("finish_move_destination"), 0);
    let source = pair.run(&pair.desk, &pair.source_run).await.unwrap();
    assert!(source.ended_at.is_none(), "the original chat keeps running");
    assert_eq!(
        git(&pair.source_checkout, &["status", "--porcelain"]),
        source_before
    );
    assert_eq!(
        git(&pair.source_checkout, &["rev-parse", "HEAD"]),
        source_head
    );
    assert_eq!(
        git(
            &pair.origin(),
            &["for-each-ref", "--format=%(refname) %(objectname)"]
        ),
        remote_before,
        "nothing is pushed"
    );
    assert_eq!(
        std::fs::read_to_string(laptop_checkout.join("README.md")).unwrap(),
        "laptop edit\n"
    );
}
