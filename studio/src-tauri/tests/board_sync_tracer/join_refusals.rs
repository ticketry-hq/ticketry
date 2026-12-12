//! A refused join leaves the receiving board unchanged and keeps no backup.

use sea_orm::{ConnectionTrait, DbBackend, Statement};
use serde_json::json;
use ticketry_settings::BoardPersonChoice;
use ticketry_work_management::{
    activate_board_sharing, grant_join_numbers, BoardJoinError, BoardJoinRefusal,
    BoardNumberGrant,
};

use super::{
    baseline,
    join::{attempt_join, backup_count},
    read, BoardBackend,
};

struct Offer {
    source: BoardBackend,
    person_id: String,
    numbers: BoardNumberGrant,
    snapshot: ticketry_board_sync::JoinSnapshot,
}

async fn offer_to(receiver: &BoardBackend) -> Offer {
    let (source, _, _) = baseline().await;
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
    Offer {
        source,
        person_id: actor.person_id,
        numbers,
        snapshot,
    }
}

async fn refused(offer: &Offer, receiver: &BoardBackend, person: String) -> BoardJoinError {
    attempt_join(
        &offer.source,
        receiver,
        &offer.snapshot,
        &offer.numbers,
        person,
    )
    .await
    .err()
    .expect("the join must be refused")
}

/// A join held back by local work carries its typed reason, and its text is
/// the plain sentence Settings shows, not a database error.
fn assert_refused_for(error: BoardJoinError, expected: BoardJoinRefusal) {
    assert!(
        matches!(error, BoardJoinError::Refused(refusal) if refusal == expected),
        "{error:?}"
    );
    assert_eq!(error.to_string(), expected.reason());
    assert!(!error.to_string().contains("Custom Error"), "{error}");
}

async fn assert_unchanged(receiver: &BoardBackend, ticket: &str) {
    assert_eq!(read(receiver, ticket).await["name"], "Original");
    assert_eq!(backup_count(receiver), 0);
}

#[tokio::test]
async fn a_join_refused_for_live_work_preserves_the_local_board() {
    let (receiver, old_ticket, _) = baseline().await;
    let offer = offer_to(&receiver).await;
    // A fixture run that has started and has no end. It uses no actual provider.
    receiver.database().execute_raw(Statement::from_sql_and_values(DbBackend::Sqlite,
        "INSERT INTO agent_runs(id,issue_id,status,started_at,scope) VALUES('active-join-fixture',?,'running',CURRENT_TIMESTAMP,'task')",
        [old_ticket.replace('-', "").into()])).await.unwrap();
    let error = refused(&offer, &receiver, offer.person_id.clone()).await;
    assert_refused_for(error, BoardJoinRefusal::LiveRun);
    assert_eq!(
        BoardJoinRefusal::LiveRun.reason(),
        "End live runs on this Mac before joining a board."
    );
    assert_unchanged(&receiver, &old_ticket).await;

    receiver
        .database()
        .execute_unprepared(
            "UPDATE agent_runs SET ended_at = CURRENT_TIMESTAMP, status = 'stopped'
           WHERE id = 'active-join-fixture';
         INSERT INTO t3_cleanup_journal(agent_run_id,state,updated_at)
           VALUES('active-join-fixture','interrupted',CURRENT_TIMESTAMP);",
        )
        .await
        .unwrap();
    let error = refused(&offer, &receiver, uuid::Uuid::new_v4().to_string()).await;
    assert_refused_for(error, BoardJoinRefusal::PendingWork);
    assert_unchanged(&receiver, &old_ticket).await;
}

/// Workspace operations and merge turns belong to crates above Work
/// Management; the app's composed check must still refuse the join.
#[tokio::test]
async fn pending_work_owned_above_work_management_refuses_the_join() {
    let (receiver, old_ticket, _) = baseline().await;
    let offer = offer_to(&receiver).await;
    let database = receiver.database();
    ticketry_workspace_runtime::install_workspace_operations(database)
        .await
        .unwrap();
    database
        .execute_unprepared(
            "INSERT INTO workspace_operations
               (operation_id,kind,intent_version,resource_kind,resource_key,intent,intent_fingerprint)
             VALUES ('0123456789abcdef0123456789abcdef','fixture',1,'worktree','fixture','{}',
                     '0000000000000000000000000000000000000000000000000000000000000000')",
        )
        .await
        .unwrap();
    let error = refused(&offer, &receiver, offer.person_id.clone()).await;
    assert_refused_for(error, BoardJoinRefusal::PendingWork);
    assert_unchanged(&receiver, &old_ticket).await;

    database
        .execute_unprepared(
            "UPDATE workspace_operations SET state = 'failed', settled_at = CURRENT_TIMESTAMP;
             DROP TABLE IF EXISTS merge_turns;
             CREATE TABLE merge_turns (id TEXT PRIMARY KEY NOT NULL);
             INSERT INTO merge_turns VALUES ('waiting-turn');",
        )
        .await
        .unwrap();
    let error = refused(&offer, &receiver, offer.person_id.clone()).await;
    assert_refused_for(error, BoardJoinRefusal::PendingWork);
    assert_unchanged(&receiver, &old_ticket).await;
}

#[tokio::test]
async fn an_invalid_snapshot_or_person_leaves_the_receiver_unchanged_without_backup() {
    let (receiver, previous, _) = baseline().await;
    let mut offer = offer_to(&receiver).await;
    let valid = serde_json::to_value(&offer.snapshot).unwrap();
    let mut altered = valid.clone();
    altered["protocol"] = json!(14);
    offer.snapshot = serde_json::from_value(altered).unwrap();
    let error = refused(&offer, &receiver, offer.person_id.clone()).await;
    assert!(matches!(error, BoardJoinError::Database(_)), "{error:?}");
    assert_unchanged(&receiver, &previous).await;

    offer.snapshot = serde_json::from_value(valid).unwrap();
    let error = refused(&offer, &receiver, uuid::Uuid::new_v4().to_string()).await;
    assert!(matches!(error, BoardJoinError::Database(_)), "{error:?}");
    assert_unchanged(&receiver, &previous).await;
}

/// The offer generation must be a UUID, and each reclaimed cut must lie
/// strictly below the snapshot frontier of an origin the snapshot carries.
#[tokio::test]
async fn a_snapshot_with_a_bad_generation_or_reclaimed_cut_is_refused() {
    let (receiver, previous, _) = baseline().await;
    let mut offer = offer_to(&receiver).await;
    // A captured change gives the source an entry in the snapshot frontier.
    // The retried snapshot keeps the live offer's generation.
    super::board_people::set_prompt(&offer.source, "Captured before the snapshot").await;
    offer.snapshot =
        ticketry_board_sync::snapshot_for_join(offer.source.database(), receiver.mac_id())
            .await
            .unwrap();
    let valid = serde_json::to_value(&offer.snapshot).unwrap();
    let source = offer.source.mac_id().to_owned();
    let frontier = valid["frontier"][&source].clone();
    assert!(
        frontier
            .as_array()
            .is_some_and(|stamp| stamp[0].as_i64() > Some(0)),
        "{valid}"
    );
    let unknown_origin = uuid::Uuid::new_v4().to_string();
    for (field, value) in [
        ("offer_generation", json!("")),
        ("offer_generation", json!("not-a-generation")),
        ("reclaimed_cut", json!({ source.as_str(): frontier })),
        ("reclaimed_cut", json!({ unknown_origin.as_str(): [0, 0] })),
    ] {
        let mut altered = valid.clone();
        altered[field] = value;
        offer.snapshot = serde_json::from_value(altered).unwrap();
        let error = refused(&offer, &receiver, offer.person_id.clone())
            .await
            .to_string();
        assert!(
            error.contains("Invalid shared board snapshot"),
            "{field}: {error}"
        );
        assert_unchanged(&receiver, &previous).await;
    }

    let mut below = valid;
    below["reclaimed_cut"] = json!({ source.as_str(): [0, 0] });
    offer.snapshot = serde_json::from_value(below).unwrap();
    attempt_join(
        &offer.source,
        &receiver,
        &offer.snapshot,
        &offer.numbers,
        offer.person_id.clone(),
    )
    .await
    .unwrap();
}
