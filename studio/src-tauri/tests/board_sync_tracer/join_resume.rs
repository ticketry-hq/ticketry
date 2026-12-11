//! A pending join keeps the source's snapshot cursor until the joiner syncs.

use sea_orm::{ConnectionTrait, DbBackend, Statement};
use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::{activate_board_sharing, grant_join_numbers};

use super::{baseline, edit, join::attempt_join, read, sync, BoardBackend, BoardLink};

#[tokio::test]
async fn a_pending_join_keeps_its_snapshot_cursor_across_source_restart() {
    let (mut source, ticket, _) = baseline().await;
    let receiver = BoardBackend::start(500).await;
    let actor = activate_board_sharing(
        source.database(),
        "Source Mac",
        BoardPersonChoice::new_person("Alex"),
    )
    .await
    .unwrap();
    let numbers = grant_join_numbers(source.database(), receiver.mac_id(), receiver.mac_id())
        .await
        .unwrap();
    let snapshot = ticketry_board_sync::snapshot_for_join(source.database(), receiver.mac_id())
        .await
        .unwrap();
    let snapshot_cursor = serde_json::to_value(&snapshot).unwrap()["through"]
        .as_i64()
        .unwrap();
    assert!(pending_join_pin(&source, receiver.mac_id()).await.unwrap() <= snapshot_cursor);
    source.restart().await;
    assert!(pending_join_pin(&source, receiver.mac_id()).await.is_some());
    edit(
        &source,
        &ticket,
        Some("Edited with an in-flight join"),
        None,
    )
    .await;
    let retried_snapshot =
        ticketry_board_sync::snapshot_for_join(source.database(), receiver.mac_id())
            .await
            .unwrap();
    assert!(
        serde_json::to_value(&retried_snapshot).unwrap()["through"]
            .as_i64()
            .unwrap()
            > snapshot_cursor
    );
    assert!(pending_join_pin(&source, receiver.mac_id()).await.unwrap() <= snapshot_cursor);

    attempt_join(&source, &receiver, &snapshot, &numbers, actor.person_id)
        .await
        .unwrap();
    assert_ne!(
        read(&receiver, &ticket).await["name"],
        "Edited with an in-flight join"
    );
    sync(&source, &receiver, &mut BoardLink::new()).await;
    assert_eq!(
        read(&receiver, &ticket).await["name"],
        "Edited with an in-flight join"
    );
    assert!(pending_join_pin(&source, receiver.mac_id()).await.is_none());
}

async fn pending_join_pin(source: &BoardBackend, peer: &str) -> Option<i64> {
    source
        .database()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT snapshot_after FROM board_sync_join_pins WHERE peer_id = ?",
            [peer.into()],
        ))
        .await
        .unwrap()
        .map(|row| row.try_get("", "snapshot_after").unwrap())
}
