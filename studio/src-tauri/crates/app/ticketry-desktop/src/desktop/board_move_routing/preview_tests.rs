use std::io;

use ticketry_board_link::AcceptedBoardLink;
use tokio::task::JoinSet;

use super::{
    fake_t3::MacSide,
    fake_t3_code::FakeT3Code,
    fixture::MovePair,
    send_to_tests::{assert_fresh_chat, edit_source, permit, routed, send_to},
};
use crate::desktop::{
    board_commands::{self, move_code::ConfirmedBy, move_links::FAKE_LINKS},
    board_move_command::MoveResult,
    board_transport::BoardTransport,
};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn send_to_over_fake_t3_preview_moves_only_the_selected_run() {
    let desk_t3 = FakeT3Code::start("desk-t3").await;
    let laptop_t3 = FakeT3Code::start("laptop-t3").await;
    desk_t3.link(&laptop_t3);
    let pair = MovePair::start_with_servers(true, Some((&desk_t3, &laptop_t3))).await;
    pair.laptop.accept_launches(true).await;
    edit_source(&pair);
    let sibling_run = pair
        .desk
        .seed_chat(&pair.task, "sibling-thread", &pair.source_checkout, false)
        .await;
    let sibling_before = pair.run(&pair.desk, &sibling_run).await.unwrap();

    let receiver = BoardTransport::bind(
        pair.laptop.side.host.clone(),
        pair.laptop.side.environment.clone(),
    )
    .await
    .expect("bind the laptop Board listener");
    laptop_t3.restrict_preview_to(receiver.listener.port().unwrap());

    let mut listeners = JoinSet::new();
    let laptop = pair.laptop.side.clone();
    let peer = pair.desk.actor.mac_id.clone();
    listeners.spawn(FAKE_LINKS.scope(pair.links.clone(), async move {
        serve_commands(receiver, laptop, peer).await
    }));

    let permit = permit(&pair, ConfirmedBy::Source);
    let operation = uuid::Uuid::parse_str(&permit.scope.operation_id).unwrap();
    let result = routed(&pair, async {
        tokio::select! {
            result = send_to(&pair, permit) => result,
            result = listeners.join_next() => {
                panic!("the laptop Board command listener stopped: {result:?}")
            }
        }
    })
    .await;
    listeners.shutdown().await;

    let fresh = assert_fresh_chat(&pair, &result).await;
    assert_eq!(pair.desk.starts(), 0);
    assert!(matches!(
        result,
        MoveResult::Moved {
            source_retired: true,
            ..
        }
    ));
    let expected = [
        "prepare_move_destination",
        "observe_move_code",
        "receive_move_code",
        "finish_move_destination",
    ];
    assert_eq!(laptop_t3.tunnels(), expected.len() as u32);
    assert_eq!(desk_t3.tunnels(), 0);
    assert_eq!(
        *pair.links.sent.lock().unwrap(),
        expected.map(|operation| format!("{operation}@{}", pair.laptop.actor.mac_id)),
    );

    let receipt = ticketry_runs::board_chat_move_receipt(pair.laptop.board.database(), operation)
        .await
        .unwrap()
        .expect("the laptop records which chat it continued");
    assert_eq!(receipt.source.run_id, pair.source_run);
    assert_eq!(receipt.source.thread_id, pair.source_thread);
    assert_eq!(receipt.destination.run_id, fresh);
    assert!(pair.run(&pair.laptop, &fresh).await.unwrap().workflow_chat);
    let selected = pair.run(&pair.desk, &pair.source_run).await.unwrap();
    assert_eq!(selected.status, "moved");
    assert!(selected.ended_at.is_some());
    assert_eq!(
        pair.run(&pair.desk, &sibling_run).await.unwrap(),
        sibling_before,
        "the unselected chat stays live and unchanged"
    );

    futures_util::future::join(
        pair.desk.side.host.shutdown(),
        pair.laptop.side.host.shutdown(),
    )
    .await;
}

async fn serve_commands(receiver: BoardTransport, laptop: MacSide, peer: String) -> io::Result<()> {
    let runtime = laptop.runtime();
    loop {
        let stream = receiver.listener.accept().await?.admit().await?;
        let AcceptedBoardLink::Commands(command) = receiver
            .accept(
                stream,
                runtime.database,
                runtime.data_directory,
                runtime.local_mac,
            )
            .await?
        else {
            panic!("the laptop expected an authenticated Board command");
        };
        assert_eq!(command.peer_mac_id(), peer);
        board_commands::serve(command, runtime).await?;
    }
}
