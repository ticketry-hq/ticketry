//! Received state moves are recorded once and pruned when they can end nothing.

use sea_orm::{ConnectionTrait, Database, DatabaseConnection};

use super::*;

const CLOSED: [&str; 2] = ["completed", "cancelled"];
const TICKET: &str = "50000000000000000000000000000001";

async fn board() -> DatabaseConnection {
    let db = Database::connect("sqlite::memory:").await.unwrap();
    db.execute_unprepared(
        "CREATE TABLE worktracker_state (id TEXT PRIMARY KEY, \"group\" TEXT NOT NULL);
         CREATE TABLE agent_runs (id TEXT PRIMARY KEY, issue_id TEXT NOT NULL,
             scope TEXT NOT NULL, ended_at TEXT);
         INSERT INTO worktracker_state VALUES ('open', 'started'), ('done', 'completed'),
             ('dropped', 'cancelled');",
    )
    .await
    .unwrap();
    install(&db).await.unwrap();
    db
}

async fn ids(db: &DatabaseConnection) -> Vec<String> {
    let mut ids = received_into_groups(db, &[TICKET.to_owned()], &CLOSED)
        .await
        .unwrap()
        .into_iter()
        .map(|moved| moved.change_id)
        .collect::<Vec<_>>();
    ids.sort();
    ids
}

#[tokio::test]
async fn recording_before_the_migration_is_a_no_op() {
    let db = Database::connect("sqlite::memory:").await.unwrap();
    record_in(&db, "c1", TICKET, "done", Some("completed"), "mac-a")
        .await
        .unwrap();
    assert!(received_into_groups(&db, &[TICKET.to_owned()], &CLOSED)
        .await
        .unwrap()
        .is_empty());
    prune(&db, &CLOSED).await.unwrap();
}

#[tokio::test]
async fn only_moves_into_a_closed_group_are_returned_and_a_replay_keeps_its_first_receipt() {
    let db = board().await;
    record_in(&db, "close", TICKET, "done", Some("completed"), "mac-a")
        .await
        .unwrap();
    record_in(&db, "cancel", TICKET, "dropped", None, "mac-a")
        .await
        .unwrap();
    record_in(&db, "reopen", TICKET, "open", Some("started"), "mac-a")
        .await
        .unwrap();
    let first = received_into_groups(&db, &[TICKET.to_owned()], &CLOSED)
        .await
        .unwrap()
        .into_iter()
        .find(|moved| moved.change_id == "close")
        .unwrap();
    record_in(&db, "close", TICKET, "done", Some("started"), "mac-a")
        .await
        .unwrap();
    assert_eq!(ids(&db).await, ["cancel", "close"]);
    let again = received_into_groups(&db, &[TICKET.to_owned()], &CLOSED)
        .await
        .unwrap()
        .into_iter()
        .find(|moved| moved.change_id == "close")
        .unwrap();
    assert_eq!(first.received_at, again.received_at);
}

#[tokio::test]
async fn prune_keeps_closes_a_live_run_may_still_owe_and_unknown_states() {
    let db = board().await;
    db.execute_unprepared(&format!(
        "INSERT INTO agent_runs VALUES ('live', '{}', 'task', NULL)",
        uuid::Uuid::parse_str(TICKET).unwrap().hyphenated()
    ))
    .await
    .unwrap();
    record_in(&db, "close", TICKET, "done", Some("completed"), "mac-a")
        .await
        .unwrap();
    record_in(&db, "reopen", TICKET, "open", Some("started"), "mac-a")
        .await
        .unwrap();
    record_in(&db, "pending", TICKET, "not-yet-received", None, "mac-a")
        .await
        .unwrap();
    db.execute_unprepared(
        "DELETE FROM worktracker_state WHERE id = 'done';
         UPDATE worktracker_state SET \"group\" = 'cancelled' WHERE id = 'open';",
    )
    .await
    .unwrap();
    assert_eq!(ids(&db).await, ["close"]);
    prune(&db, &CLOSED).await.unwrap();
    let kept = db
        .query_all_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            "SELECT change_id FROM board_received_state_moves ORDER BY change_id",
        ))
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.try_get::<String>("", "change_id").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(kept, ["close", "pending"]);

    db.execute_unprepared("UPDATE agent_runs SET ended_at = 'now'")
        .await
        .unwrap();
    prune(&db, &CLOSED).await.unwrap();
    assert!(ids(&db).await.is_empty());
}

#[tokio::test]
async fn upgrading_earlier_receipts_preserves_their_legacy_group_lookup() {
    let db = board().await;
    db.execute_unprepared(&format!(
        "ALTER TABLE board_received_state_moves DROP COLUMN destination_group;
         INSERT INTO board_received_state_moves VALUES ('legacy', '{TICKET}', 'done', 'mac-a', 'then');"
    ))
    .await
    .unwrap();
    install(&db).await.unwrap();
    install(&db).await.unwrap();
    let moves = received_into_groups(&db, &[TICKET.to_owned()], &CLOSED)
        .await
        .unwrap();
    assert_eq!(moves.len(), 1);
    assert_eq!(moves[0].change_id, "legacy");
    assert_eq!(moves[0].received_at, "then");
}
