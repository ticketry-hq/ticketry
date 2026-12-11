//! Journal cursor coverage that applies before tombstones become reclaimable.

use serde_json::json;
use ticketry_board_sync::JournalWaitReason;
use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::activate_board_sharing;

use super::{
    baseline,
    join::join,
    join_fence::{rounds, status},
    wire_guard::{receive, send},
    BoardBackend,
};

#[tokio::test]
async fn a_reader_of_a_reclaimed_tail_still_drains_its_peer() {
    let (board, _, _) = baseline().await;
    activate_board_sharing(
        board.database(),
        "Home Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap();
    let peer_id = uuid::Uuid::new_v4().to_string();
    let (mut receiver, mut peer) = tokio::io::duplex(4096);
    let events = board.events();
    let serve = async {
        let hello = receive(&mut peer).await;
        send(
            &mut peer,
            json!({"protocol":hello["protocol"],"mac_id":peer_id,"migrations":hello["migrations"]}),
        )
        .await;
        let ack = receive(&mut peer).await;
        assert_eq!(ack["received_through"], 0);
        // Model the wire of a peer whose whole remaining tail was reclaimed.
        // Phase 1's successor-based compactor still needs a later witness.
        send(
            &mut peer,
            json!({"received_through":ack["drain_through"],
                              "settled_through":ack["drain_through"],"drain_through":20}),
        )
        .await;
        assert_eq!(receive(&mut peer).await, json!([]));
        send(&mut peer, json!([])).await;

        let hello = receive(&mut peer).await;
        send(
            &mut peer,
            json!({"protocol":hello["protocol"],"mac_id":peer_id,"migrations":hello["migrations"]}),
        )
        .await;
        let ack = receive(&mut peer).await;
        assert_eq!(ack["received_through"], 20);
        send(
            &mut peer,
            json!({"received_through":ack["drain_through"],
                              "settled_through":ack["drain_through"],"drain_through":20}),
        )
        .await;
        assert_eq!(receive(&mut peer).await, json!([]));
        send(&mut peer, json!([])).await;
    };
    let client = async {
        for _ in 0..2 {
            ticketry_board_sync::synchronize(board.database(), &events, &peer_id, &mut receiver)
                .await
                .unwrap();
            assert!(!status(&board).await.waiting_on.iter().any(|wait| {
                wait.mac_id == peer_id && wait.reason == JournalWaitReason::Draining
            }));
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        tokio::join!(client, serve);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn an_idle_pair_writes_nothing_to_the_journal() {
    let (source, _, _) = baseline().await;
    let person = activate_board_sharing(
        source.database(),
        "Home Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap()
    .person_id;
    let other = BoardBackend::start(1_000).await;
    join(&source, &other, &person).await;
    rounds(&source, &other, 4).await;
    let before = (
        status(&source).await.held_changes,
        status(&other).await.held_changes,
    );
    rounds(&source, &other, 20).await;
    assert_eq!(
        (
            status(&source).await.held_changes,
            status(&other).await.held_changes
        ),
        before
    );
}
