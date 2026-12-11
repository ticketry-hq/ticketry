//! Move hazards: busy chats, changing consent, repeated clicks and lost replies.

use std::sync::Arc;

use futures_util::future::join;
use tokio::sync::Notify;

use super::fake_t3::Hold;
use super::fixture::{git, MovePair};
use super::send_to_tests::{assert_fresh_chat, edit_source, permit, routed, send_to};
use ticketry_workspace_runtime::MoveCodeError;

use crate::desktop::{
    board_commands::{
        move_code::{ConfirmedBy, MoveCodePermitStore},
        move_links::{MoveLinks, MoveRoute},
        BoardCommand, BoardCommandOutcome,
    },
    board_move_command::MoveResult,
};

fn hold(pair: &MovePair, operation: &'static str) -> (Arc<Notify>, Arc<Notify>) {
    let (entered, release) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    *pair.links.hold.lock().unwrap() = Some(Hold {
        operation,
        entered: entered.clone(),
        release: release.clone(),
    });
    (entered, release)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn send_to_refuses_while_a_sibling_chat_is_mid_turn() {
    let pair = MovePair::start(false).await;
    pair.laptop.accept_launches(true).await;
    edit_source(&pair);
    let sibling_thread = "sibling-thread";
    let sibling_run = pair
        .desk
        .seed_chat(&pair.task, sibling_thread, &pair.source_checkout, false)
        .await;
    *pair.links.busy_thread.lock().unwrap() = Some(sibling_thread.to_owned());

    let source_before = pair.run(&pair.desk, &pair.source_run).await.unwrap();
    let sibling_before = pair.run(&pair.desk, &sibling_run).await.unwrap();
    let checkout = &pair.source_checkout;
    let status = ["--no-optional-locks", "status", "--porcelain", "--branch"];
    let status_before = git(checkout, &status);
    let head_before = git(checkout, &["rev-parse", "HEAD"]);
    let refs = ["for-each-ref", "--format=%(refname) %(objectname)"];
    let remote_before = git(&pair.origin(), &refs);

    let permit = permit(&pair, ConfirmedBy::Source);
    let result = routed(&pair, send_to(&pair, permit.clone())).await;
    let MoveResult::Refused {
        reason,
        code_copied,
        retry_same_operation,
    } = result
    else {
        panic!("a busy sibling must refuse Send to, got {result:?}");
    };
    assert_eq!(reason, MoveCodeError::SourceTicketInTurn.to_string());
    assert!(!code_copied);
    assert!(retry_same_operation);
    assert!(
        pair.links.sent.lock().unwrap().is_empty(),
        "refusal comes before destination preparation"
    );
    assert_eq!(pair.laptop.starts(), 0);
    assert_eq!(
        git(&pair.origin(), &refs),
        remote_before,
        "nothing is pushed"
    );
    assert_eq!(git(checkout, &["rev-parse", "HEAD"]), head_before);
    assert_eq!(git(checkout, &status), status_before);
    assert_eq!(
        std::fs::read_to_string(checkout.join("moved.txt")).unwrap(),
        "work in progress\n"
    );
    assert_eq!(
        pair.run(&pair.desk, &pair.source_run).await.unwrap(),
        source_before
    );
    assert_eq!(
        pair.run(&pair.desk, &sibling_run).await.unwrap(),
        sibling_before
    );

    *pair.links.busy_thread.lock().unwrap() = None;
    let retry = routed(&pair, send_to(&pair, permit)).await;
    assert_fresh_chat(&pair, &retry).await;
    let source = pair.run(&pair.desk, &pair.source_run).await.unwrap();
    assert_eq!(source.status, "moved");
    assert!(source.ended_at.is_some());
    assert_eq!(
        pair.run(&pair.desk, &sibling_run).await.unwrap(),
        sibling_before
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn send_to_is_refused_when_consent_is_withdrawn_before_preparation() {
    let pair = MovePair::start(false).await;
    pair.laptop.accept_launches(true).await;
    edit_source(&pair);
    let permit = permit(&pair, ConfirmedBy::Source);
    let refs = ["for-each-ref", "--format=%(refname) %(objectname)"];
    let remote_before = git(&pair.origin(), &refs);
    let (entered, release) = hold(&pair, "prepare_move_destination");
    let result = routed(&pair, async {
        let (result, ()) = join(send_to(&pair, permit.clone()), async {
            entered.notified().await;
            pair.laptop.accept_launches(false).await;
            release.notify_one();
        })
        .await;
        result
    })
    .await;
    let MoveResult::Refused {
        reason,
        code_copied,
        retry_same_operation,
    } = result
    else {
        panic!("Send to without consent must be refused, got {result:?}");
    };
    assert!(!code_copied);
    assert!(retry_same_operation);
    assert_eq!(reason, "Laptop no longer accepts launches from other Macs.");
    assert_eq!(pair.links.sent("prepare_move_destination"), 1);

    *pair.links.hold.lock().unwrap() = None;
    let route = MoveRoute {
        local_environment: &permit.source_environment,
        data_directory: &pair.desk.side.data_directory,
        local_mac: &permit.source_mac,
        peer_mac: &permit.destination_mac,
    };
    let reply = pair
        .links
        .request(route, &BoardCommand::PrepareMoveDestination(permit.clone()))
        .await
        .unwrap();
    assert!(matches!(
        reply,
        BoardCommandOutcome::MoveDestinationPrepared(Err(MoveCodeError::RemoteLaunchNotAccepted))
    ));
    assert!(MoveCodePermitStore::new(&pair.laptop.side.data_directory)
        .load(&permit.scope.operation_id)
        .unwrap()
        .is_none());
    assert_eq!(
        pair.links.sent("observe_move_code"),
        0,
        "no code is observed"
    );
    assert_eq!(pair.links.sent("receive_move_code"), 0, "no code is sent");
    assert_eq!(pair.links.sent("finish_move_destination"), 0);
    assert_eq!(
        git(&pair.origin(), &refs),
        remote_before,
        "nothing is pushed"
    );
    assert_eq!(pair.laptop.starts(), 0);
    assert!(pair
        .run(&pair.desk, &pair.source_run)
        .await
        .unwrap()
        .ended_at
        .is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn consent_withdrawn_before_finish_never_starts_even_on_replay() {
    let pair = MovePair::start(false).await;
    pair.laptop.accept_launches(true).await;
    edit_source(&pair);
    let permit = permit(&pair, ConfirmedBy::Source);
    let (entered, release) = hold(&pair, "finish_move_destination");
    let first = routed(&pair, async {
        let (result, ()) = join(send_to(&pair, permit.clone()), async {
            entered.notified().await;
            pair.laptop.accept_launches(false).await;
            release.notify_one();
        })
        .await;
        result
    })
    .await;
    let MoveResult::Refused {
        reason,
        retry_same_operation,
        ..
    } = &first
    else {
        panic!("withdrawn consent must refuse the launch, got {first:?}");
    };
    assert!(reason.contains("no longer accepts launches"), "{reason}");
    assert!(!retry_same_operation);
    assert_eq!(pair.laptop.starts(), 0);
    let source = pair.run(&pair.desk, &pair.source_run).await.unwrap();
    assert!(source.ended_at.is_none(), "the original chat keeps running");

    *pair.links.hold.lock().unwrap() = None;
    pair.laptop.accept_launches(true).await;
    let replay = routed(&pair, send_to(&pair, permit)).await;
    assert!(!matches!(replay, MoveResult::Moved { .. }), "{replay:?}");
    assert_eq!(
        pair.laptop.starts(),
        0,
        "the same operation never launches later"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_lost_finish_reply_settles_from_the_receipt_without_a_second_chat() {
    let pair = MovePair::start(false).await;
    pair.laptop.accept_launches(true).await;
    edit_source(&pair);
    let permit = permit(&pair, ConfirmedBy::Source);
    *pair.links.lose_reply.lock().unwrap() = Some("finish_move_destination");
    let first = routed(&pair, send_to(&pair, permit.clone())).await;
    assert!(matches!(first, MoveResult::Pending), "{first:?}");
    assert_eq!(pair.laptop.starts(), 1, "the destination launched once");
    assert!(pair
        .run(&pair.desk, &pair.source_run)
        .await
        .unwrap()
        .ended_at
        .is_none());

    let retry = routed(&pair, send_to(&pair, permit)).await;
    assert_fresh_chat(&pair, &retry).await;
    assert_eq!(pair.links.sent("finish_move_destination"), 1);
    assert_eq!(pair.links.sent("read_move_destination_receipt"), 1);
    assert!(pair
        .run(&pair.desk, &pair.source_run)
        .await
        .unwrap()
        .ended_at
        .is_some());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_repeated_click_while_moving_waits_and_starts_one_chat() {
    let pair = MovePair::start(false).await;
    pair.laptop.accept_launches(true).await;
    edit_source(&pair);
    let permit = permit(&pair, ConfirmedBy::Source);
    let (entered, release) = hold(&pair, "receive_move_code");
    let (first, second) = routed(&pair, async {
        join(send_to(&pair, permit.clone()), async {
            entered.notified().await;
            let second = send_to(&pair, permit.clone()).await;
            release.notify_one();
            second
        })
        .await
    })
    .await;
    assert!(matches!(second, MoveResult::Pending), "{second:?}");
    assert_fresh_chat(&pair, &first).await;
    assert_eq!(pair.links.sent("finish_move_destination"), 1);

    let again = routed(&pair, send_to(&pair, permit)).await;
    assert!(matches!(again, MoveResult::Moved { .. }), "{again:?}");
    assert_eq!(
        pair.laptop.starts(),
        1,
        "a later click reads the same receipt"
    );
}
