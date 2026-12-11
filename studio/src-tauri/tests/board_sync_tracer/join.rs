//! Shared join helpers for the tracer's join scenarios.

use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::{
    join_shared_board, prepare_board_join_offer, BoardJoinError, BoardJoinOffer,
    BoardNumberGrant, JoinBoardRequest, JoinedBoard,
};

use super::BoardBackend;

pub(super) fn backup_count(board: &BoardBackend) -> usize {
    std::fs::read_dir(board.data_directory())
        .unwrap()
        .filter(|entry| {
            entry
                .as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("board-before-join-")
        })
        .count()
}

pub(super) async fn join(
    source: &BoardBackend,
    receiver: &BoardBackend,
    person: &str,
) -> ticketry_work_management::JoinedBoard {
    let offer = prepare_board_join_offer(source.database(), receiver.mac_id(), receiver.mac_id())
        .await
        .unwrap();
    let encoded = serde_json::to_vec(&offer.snapshot).unwrap();
    assert!(!String::from_utf8_lossy(&encoded).contains("source-folder-not-shared"));
    let (mut send, mut receive) = tokio::io::duplex(768);
    let (_, decoded): ((), BoardJoinOffer) = futures_util::future::try_join(
        ticketry_board_sync::write_board_join_offer(&mut send, &offer),
        ticketry_board_sync::read_board_join_offer(&mut receive),
    )
    .await
    .unwrap();
    join_shared_board(
        receiver.database(),
        JoinBoardRequest {
            data_directory: receiver.data_directory(),
            joining_mac_id: receiver.mac_id(),
            authenticated_peer: source.mac_id(),
            snapshot: &decoded.snapshot,
            numbers: &decoded.numbers,
            mac_name: "New Mac",
            accepts_remote_launches: None,
            pending_work: &crate::board_backend::AppJoinQuiescence,
            person: BoardPersonChoice::Existing(person.to_owned()),
        },
    )
    .await
    .unwrap()
}

/// Join `receiver` to `source` from an offer the caller prepared, passing the
/// same higher-tier pending-work checks the desktop app passes.
pub(super) async fn attempt_join(
    source: &BoardBackend,
    receiver: &BoardBackend,
    snapshot: &ticketry_board_sync::JoinSnapshot,
    numbers: &BoardNumberGrant,
    person: String,
) -> Result<JoinedBoard, BoardJoinError> {
    join_shared_board(
        receiver.database(),
        JoinBoardRequest {
            data_directory: receiver.data_directory(),
            joining_mac_id: receiver.mac_id(),
            authenticated_peer: source.mac_id(),
            snapshot,
            numbers,
            mac_name: "Joining Mac",
            accepts_remote_launches: None,
            pending_work: &crate::board_backend::AppJoinQuiescence,
            person: BoardPersonChoice::Existing(person),
        },
    )
    .await
}
