use super::*;
use crate::test_store;

fn launch(command_id: &str, run: &str) -> JournaledCommand {
    JournaledCommand {
        command_id: command_id.into(),
        agent_run_id: run.into(),
        kind: CommandKind::LaunchThread,
        thread_id: "thread-1".into(),
        message_id: Some("message-1".into()),
        payload_digest: digest(&["a", "b"]),
        payload: None,
        state: "pending".into(),
        launch_step: 0,
    }
}

#[test]
fn the_digest_separates_its_parts() {
    assert_ne!(digest(&["ab", "c"]), digest(&["a", "bc"]));
    assert_eq!(digest(&["a"]).len(), 64);
}

#[tokio::test]
async fn a_command_is_settled_once_and_never_returns_to_pending() {
    let (_dir, database) = test_store::open().await;
    test_store::insert_chat_run(&database, "run-1", "env-fake", Some("thread-1")).await;
    test_store::insert_chat_run(&database, "run-2", "env-fake", Some("thread-2")).await;
    CommandJournal::record_in(&database, &launch("cmd-1", "run-1"))
        .await
        .unwrap();
    assert_eq!(
        CommandJournal::pending_for_run(&database, "run-1")
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(CommandJournal::mark_accepted(&database, "cmd-1", Some(7))
        .await
        .unwrap());
    assert!(!CommandJournal::mark_rejected(&database, "cmd-1", "late")
        .await
        .unwrap());
    assert!(!CommandJournal::mark_accepted(&database, "cmd-1", None)
        .await
        .unwrap());
    let found = CommandJournal::launch_command(&database, "run-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.state, "accepted");
    assert_eq!(found.message_id.as_deref(), Some("message-1"));
    assert!(CommandJournal::pending_for_run(&database, "run-1")
        .await
        .unwrap()
        .is_empty());
    let sequence: Option<i64> = test_store::scalar(
        &database,
        "SELECT sequence FROM t3_thread_commands WHERE command_id = 'cmd-1'",
    )
    .await;
    assert_eq!(sequence, Some(7));
}

#[tokio::test]
async fn a_command_id_is_journaled_once() {
    let (_dir, database) = test_store::open().await;
    test_store::insert_chat_run(&database, "run-1", "env-fake", Some("thread-1")).await;
    test_store::insert_chat_run(&database, "run-2", "env-fake", Some("thread-2")).await;
    CommandJournal::record_in(&database, &launch("cmd-1", "run-1"))
        .await
        .unwrap();
    assert!(
        CommandJournal::record_in(&database, &launch("cmd-1", "run-2"))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn follow_ups_keep_their_payload_and_are_listed_by_run() {
    let (_dir, database) = test_store::open().await;
    test_store::insert_chat_run(&database, "run-1", "env-fake", Some("thread-1")).await;
    test_store::insert_chat_run(&database, "run-2", "env-fake", Some("thread-2")).await;
    CommandJournal::record_in(&database, &launch("cmd-1", "run-1"))
        .await
        .unwrap();
    let mut follow_up = launch("cmd-2", "run-1");
    follow_up.kind = CommandKind::DispatchMessage;
    follow_up.payload = Some("{\"text\":\"again\"}".into());
    CommandJournal::record_in(&database, &follow_up)
        .await
        .unwrap();
    assert_eq!(
        CommandJournal::runs_with_pending_follow_ups(&database)
            .await
            .unwrap(),
        vec!["run-1".to_owned()]
    );
    let pending = CommandJournal::pending_for_run(&database, "run-1")
        .await
        .unwrap();
    assert_eq!(pending[1].payload.as_deref(), Some("{\"text\":\"again\"}"));
    CommandJournal::mark_rejected(&database, "cmd-2", "gone")
        .await
        .unwrap();
    assert!(CommandJournal::runs_with_pending_follow_ups(&database)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn a_cleanup_stays_due_until_confirmed() {
    let (_dir, database) = test_store::open().await;
    test_store::insert_chat_run(&database, "run-1", "env-fake", Some("thread-1")).await;
    let transaction = sea_orm::TransactionTrait::begin(&database).await.unwrap();
    ticketry_runs::record_chat_cleanup_in(&transaction, "run-1")
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    let due = CommandJournal::pending_cleanups(&database).await.unwrap();
    assert_eq!(
        due.iter()
            .map(|row| row.agent_run_id.as_str())
            .collect::<Vec<_>>(),
        ["run-1"]
    );
    assert_eq!((due[0].state.as_str(), due[0].attempts), ("pending", 0));
    CommandJournal::mark_cleanup(&database, "run-1", "interrupted", Some("cmd-9"))
        .await
        .unwrap();
    assert_eq!(
        CommandJournal::pending_cleanups(&database)
            .await
            .unwrap()
            .len(),
        1
    );
    CommandJournal::mark_cleanup_done(&database, "run-1")
        .await
        .unwrap();
    assert!(CommandJournal::pending_cleanups(&database)
        .await
        .unwrap()
        .is_empty());
    let attempts: Option<i64> = test_store::scalar(
        &database,
        "SELECT attempts FROM t3_cleanup_journal WHERE agent_run_id = 'run-1'",
    )
    .await;
    assert_eq!(attempts, Some(2));
}

#[test]
fn a_tried_cleanup_backs_off_on_live_polls_then_waits_for_the_slow_tick() {
    let base = std::time::Duration::from_secs(2);
    let tried = chrono::DateTime::parse_from_rfc3339("2026-12-08T10:00:00.000Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let row = |attempts: i64, updated_at: &str| super::CleanupRow {
        agent_run_id: "run-1".into(),
        state: "interrupted".into(),
        attempts,
        updated_at: updated_at.into(),
    };
    let at = |seconds: i64| tried + chrono::Duration::seconds(seconds);
    let stamp = "2026-12-08T10:00:00.000Z";
    assert!(row(0, "2026-12-08 10:00:00").due_on_live_poll(tried, base));
    assert!(!row(1, stamp).due_on_live_poll(at(1), base));
    assert!(row(1, stamp).due_on_live_poll(at(2), base));
    assert!(!row(2, stamp).due_on_live_poll(at(3), base));
    assert!(row(2, stamp).due_on_live_poll(at(4), base));
    assert!(!row(3, stamp).due_on_live_poll(at(7), base));
    assert!(row(3, stamp).due_on_live_poll(at(8), base));
    assert!(
        !row(4, stamp).due_on_live_poll(at(600), base),
        "slow tick only"
    );
}
