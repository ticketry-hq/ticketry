use std::time::Duration;

use ticketry_board_sync::BoardBlobStore;
use ticketry_documents::DocumentsService;

use super::{edit, link_choice::LinkStream, pair, read, BoardBackend, BoardLink};

async fn run(board: &BoardBackend, peer_mac_id: &str, stream: &mut Box<dyn LinkStream>) -> sea_orm::DbErr {
    let documents = DocumentsService::new(board.database().clone());
    let blobs = BoardBlobStore::new(board.data_directory());
    ticketry_workspace_runtime::run_board_workspace_link(
        board.database(),
        &board.events(),
        &documents,
        &blobs,
        peer_mac_id,
        ticketry_workspace_runtime::BOARD_ROUND_INTERVAL,
        stream,
    )
    .await
    .unwrap_err()
}

async fn wait_for_field(board: &BoardBackend, issue: &str, key: &str, value: &str) {
    tokio::time::timeout(Duration::from_secs(12), async {
        while read(board, issue).await[key] != value {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the next scheduled round delivers the change");
}

#[tokio::test]
async fn later_writes_cross_the_same_workspace_link_in_each_direction() {
    let (left, right, issue, _) = pair().await;
    for (board, name) in [(&left, "Left Mac"), (&right, "Right Mac")] {
        ticketry_settings::assign_board_person(
            board.database(),
            name,
            ticketry_settings::BoardPersonChoice::new_person(name),
        )
        .await
        .unwrap();
    }
    let mut link = BoardLink::new();
    let mut opened = super::link_choice::open(&left, &right, &mut link).await;
    let changes = async {
        edit(&left, &issue, Some("Rename from the first Mac"), None).await;
        wait_for_field(&right, &issue, "name", "Rename from the first Mac").await;
        edit(
            &right,
            &issue,
            None,
            Some("Description from the second Mac"),
        )
        .await;
        wait_for_field(
            &left,
            &issue,
            "description",
            "Description from the second Mac",
        )
        .await;
    };
    tokio::select! {
        error = run(&left, right.mac_id(), &mut opened.left) => panic!("first Board link failed: {error}"),
        error = run(&right, left.mac_id(), &mut opened.right) => panic!("second Board link failed: {error}"),
        _ = changes => {}
    }
    opened.close().await;
}
