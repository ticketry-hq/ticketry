use sea_orm::{ConnectionTrait, DatabaseConnection};

use super::*;
use crate::test_store;

async fn exec(database: &DatabaseConnection, sql: &str) {
    database.execute_unprepared(sql).await.unwrap();
}

async fn end_with_cleanup(database: &DatabaseConnection, id: &str, state: &str) {
    exec(
        database,
        &format!("UPDATE agent_runs SET ended_at = '2026-12-07T01:00:00Z' WHERE id = '{id}'"),
    )
    .await;
    exec(
        database,
        &format!(
            "INSERT INTO t3_cleanup_journal (agent_run_id, state, attempts, updated_at)
             VALUES ('{id}', '{state}', 0, '2026-12-07T01:00:00Z')"
        ),
    )
    .await;
}

fn work(live_runs: u32, pending_cleanups: u32) -> BlockingWork {
    BlockingWork {
        live_runs,
        pending_cleanups,
    }
}

/// Plan D17: this environment's live chat runs block, another
/// environment's never do, and a terminal run is not chat work.
#[tokio::test]
async fn only_this_environments_chat_runs_block() {
    let (_dir, database) = test_store::open().await;
    test_store::insert_chat_run(&database, "a-live", "env-a", Some("thread-1")).await;
    test_store::insert_chat_run(&database, "b-live", "env-b", Some("thread-2")).await;
    test_store::insert_terminal_run(&database, "terminal").await;

    assert_eq!(blocking_work(&database, Some("env-a"), true).await.unwrap(), work(1, 0));
    assert_eq!(blocking_work(&database, Some("env-c"), true).await.unwrap(), work(0, 0));
    assert!(!work(0, 0).blocks());
    assert_eq!(
        blocking_work(&database, None, true).await.unwrap(),
        work(2, 0),
        "no environment known: every chat run counts"
    );
}

#[tokio::test]
async fn a_run_not_yet_tied_to_an_environment_blocks_every_one() {
    let (_dir, database) = test_store::open().await;
    test_store::insert_chat_run(&database, "preparing", "env-a", None).await;
    exec(&database, "UPDATE agent_runs SET t3_environment_id = NULL").await;
    assert_eq!(blocking_work(&database, Some("env-z"), false).await.unwrap(), work(1, 0));
}

/// Pending cleanups block only while the host is Ready; confirmed ones and
/// another environment's never do.
#[tokio::test]
async fn pending_cleanups_block_only_while_the_host_is_ready() {
    let (_dir, database) = test_store::open().await;
    test_store::insert_chat_run(&database, "a-pending", "env-a", Some("t1")).await;
    end_with_cleanup(&database, "a-pending", "pending").await;
    test_store::insert_chat_run(&database, "a-interrupted", "env-a", Some("t2")).await;
    end_with_cleanup(&database, "a-interrupted", "interrupted").await;
    test_store::insert_chat_run(&database, "a-confirmed", "env-a", Some("t3")).await;
    end_with_cleanup(&database, "a-confirmed", "confirmed").await;
    test_store::insert_chat_run(&database, "b-pending", "env-b", Some("t4")).await;
    end_with_cleanup(&database, "b-pending", "pending").await;

    let ready = blocking_work(&database, Some("env-a"), true).await.unwrap();
    assert_eq!(ready, work(0, 2));
    assert!(ready.blocks());
    assert_eq!(blocking_work(&database, Some("env-a"), false).await.unwrap(), work(0, 0));
}

#[test]
fn counts_serialize_for_the_page() {
    assert_eq!(
        serde_json::to_value(work(2, 1)).unwrap(),
        serde_json::json!({"liveRuns": 2, "pendingCleanups": 1})
    );
}
