use super::*;
use crate::t3_watch_store::{ended_run, ended_runs};
use crate::thread_snapshot::ThreadSnapshot;

async fn execute(fixture: &ChatFixture, sql: String) {
    fixture.database.execute_unprepared(&sql).await.unwrap();
}

async fn settlement_state(fixture: &ChatFixture, run: &str) -> Option<String> {
    fixture
        .text(&format!(
            "SELECT state FROM t3_thread_settle_journal WHERE agent_run_id = '{run}'"
        ))
        .await
}

async fn terminal_frames(fixture: &ChatFixture, run: &str) -> usize {
    events(fixture, run, "agent_run.terminal_activity").await as usize
}

fn state(fixture: &ChatFixture, thread: &str, host_settled: bool) {
    fixture.chat.edit_thread(thread, |projection| {
        projection["thread"]["settledOverride"] =
            json!(if host_settled { "settled" } else { "active" });
        projection["thread"]["settledAt"] = if host_settled {
            json!(t3(2, 0, 0))
        } else {
            Value::Null
        };
        projection["thread"]["unsettledAt"] = if host_settled {
            Value::Null
        } else {
            json!(t3(3, 0, 0))
        };
    });
}

async fn keep_same_cursor(fixture: &ChatFixture, run: &str) {
    execute(
        fixture,
        format!(
            "UPDATE agent_runs SET t3_watch_sequence = {} WHERE id = '{run}'",
            fixture.chat.snapshot_sequence(),
        ),
    )
    .await;
}

#[tokio::test]
async fn ended_chat_reflects_close_and_reopen_even_with_the_same_cursor() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = launched(&fixture, "ended-reflect").await;
    end_by_ticketry(&fixture, &run).await;
    let ended_at = column(&fixture, &run, "ended_at").await;
    let watcher = Watcher::new(fixture.host.clone());

    state(&fixture, &thread, false);
    watcher.poll_ended().await;
    assert_eq!(column(&fixture, &run, "closed_at").await, None);
    state(&fixture, &thread, true);
    keep_same_cursor(&fixture, &run).await;
    watcher.poll_ended().await;
    watcher.poll_ended().await;
    assert_eq!(
        column(&fixture, &run, "closed_at").await,
        Some(stored(&t3(2, 0, 0)))
    );
    assert_eq!(
        column(&fixture, &run, "closed_by").await.as_deref(),
        Some("t3")
    );
    assert_eq!(
        settlement_state(&fixture, &run).await.as_deref(),
        Some("settled")
    );
    assert_eq!(terminal_frames(&fixture, &run).await, 1);
    let payload = fixture
        .text(&format!(
            "SELECT payload FROM runs_status_events WHERE agent_run_id = '{run}'
            AND event_kind = 'agent_run.terminal_activity'"
        ))
        .await
        .unwrap();
    let payload: Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(payload["type"], "closed");
    assert_eq!(payload["run"]["closed_at"], json!(stored(&t3(2, 0, 0))));

    state(&fixture, &thread, false);
    keep_same_cursor(&fixture, &run).await;
    watcher.poll_ended().await;
    watcher.poll_ended().await;
    assert_eq!(column(&fixture, &run, "closed_at").await, None);
    assert_eq!(column(&fixture, &run, "closed_by").await, None);
    assert_eq!(
        column(&fixture, &run, "reopened_at").await,
        Some(stored(&t3(3, 0, 0)))
    );
    assert_eq!(settlement_state(&fixture, &run).await, None);
    assert_eq!(column(&fixture, &run, "ended_at").await, ended_at);
    assert_eq!(terminal_frames(&fixture, &run).await, 2);
    let payload = fixture
        .text(&format!("SELECT payload FROM runs_status_events WHERE agent_run_id = '{run}'
            AND event_kind = 'agent_run.terminal_activity' AND json_extract(payload, '$.type') = 'outside_activity'"))
        .await
        .unwrap();
    let payload: Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(payload["run"]["closed_at"], Value::Null);
    assert_eq!(payload["run"]["outside_activity_at"], Value::Null);
}

#[tokio::test]
async fn only_a_settled_read_adopts_a_legacy_close_and_no_frame_is_repeated() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = launched(&fixture, "ended-adopt").await;
    end_by_ticketry(&fixture, &run).await;
    let original_close = t3(1, 0, 0);
    execute(
        &fixture,
        format!("UPDATE agent_runs SET closed_at = '{original_close}' WHERE id = '{run}'"),
    )
    .await;
    let watcher = Watcher::new(fixture.host.clone());

    watcher.poll_ended().await;
    assert_eq!(settlement_state(&fixture, &run).await, None);
    assert_eq!(
        column(&fixture, &run, "closed_at").await.as_deref(),
        Some(original_close.as_str())
    );
    state(&fixture, &thread, true);
    watcher.poll_ended().await;
    assert_eq!(
        settlement_state(&fixture, &run).await.as_deref(),
        Some("settled")
    );
    assert_eq!(
        column(&fixture, &run, "closed_at").await.as_deref(),
        Some(original_close.as_str())
    );
    assert_eq!(terminal_frames(&fixture, &run).await, 0);
}

#[tokio::test]
async fn the_watcher_leaves_owed_and_failed_settlements_to_the_family_drain() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = launched(&fixture, "ended-pending").await;
    ticketry_runs::close_chat_run(&fixture.database, &run)
        .await
        .unwrap();
    let watcher = Watcher::new(fixture.host.clone());
    let closed_at = column(&fixture, &run, "closed_at").await;
    for journal in ["owed", "failed"] {
        execute(
            &fixture,
            format!(
            "UPDATE t3_thread_settle_journal SET state = '{journal}' WHERE agent_run_id = '{run}'"
        ),
        )
        .await;
        for host_settled in [true, false] {
            state(&fixture, &thread, host_settled);
            watcher.poll_ended().await;
            assert_eq!(
                settlement_state(&fixture, &run).await.as_deref(),
                Some(journal)
            );
            assert_eq!(column(&fixture, &run, "closed_at").await, closed_at);
            assert_eq!(terminal_frames(&fixture, &run).await, 1);
        }
    }
}

#[tokio::test]
async fn an_outside_turn_after_confirmed_close_emits_only_one_reopen_frame() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = launched(&fixture, "ended-outside").await;
    end_by_ticketry(&fixture, &run).await;
    state(&fixture, &thread, true);
    let watcher = Watcher::new(fixture.host.clone());
    watcher.poll_ended().await;
    state(&fixture, &thread, false);
    set(
        &fixture,
        &thread,
        vec![turn(2, "running", 4, false)],
        vec![],
    );
    assert_eq!(watcher.poll_ended().await.marked, 1);
    assert_eq!(watcher.poll_ended().await.marked, 0);
    assert_eq!(terminal_frames(&fixture, &run).await, 2);
    assert_eq!(column(&fixture, &run, "closed_at").await, None);
    assert!(column(&fixture, &run, "t3_outside_activity_at")
        .await
        .is_some());
    assert_eq!(settlement_state(&fixture, &run).await, None);
}

#[tokio::test]
async fn stale_reads_cannot_close_reopened_chats_or_change_other_close_generations() {
    let fixture = ChatFixture::start().await;
    let (run, _) = launched(&fixture, "ended-stale").await;
    end_by_ticketry(&fixture, &run).await;
    let endpoint = fixture.host.ready_endpoint().unwrap();
    let environment = endpoint.environment_id();
    let settled: ThreadSnapshot = serde_json::from_value(json!({
        "snapshotSequence": 200,
        "projection": {"thread": {"settledOverride": "settled", "settledAt": t3(2, 0, 0)}}
    }))
    .unwrap();
    let unsettled: ThreadSnapshot = serde_json::from_value(json!({
        "snapshotSequence": 201, "projection": {"thread": {"settledOverride": "active"}}
    }))
    .unwrap();
    let observed = ended_run(&fixture.database, environment, &run)
        .await
        .unwrap()
        .unwrap();
    // The run was closed and reopened while T3's previous settled snapshot was in flight.
    execute(
        &fixture,
        format!(
            "UPDATE agent_runs SET reopened_at = '{}' WHERE id = '{run}'",
            t3(3, 0, 0)
        ),
    )
    .await;
    observe_ended_chat(&fixture.host, environment, &observed, &settled)
        .await
        .unwrap();
    assert_eq!(column(&fixture, &run, "closed_at").await, None);

    ticketry_runs::close_chat_run(&fixture.database, &run)
        .await
        .unwrap();
    execute(
        &fixture,
        format!(
            "UPDATE t3_thread_settle_journal SET state = 'settled' WHERE agent_run_id = '{run}'"
        ),
    )
    .await;
    let closed = ended_run(&fixture.database, environment, &run)
        .await
        .unwrap()
        .unwrap();
    execute(
        &fixture,
        format!(
            "UPDATE t3_thread_settle_journal SET generation = 'new' WHERE agent_run_id = '{run}'"
        ),
    )
    .await;
    observe_ended_chat(&fixture.host, environment, &closed, &unsettled)
        .await
        .unwrap();
    assert_eq!(column(&fixture, &run, "closed_at").await, closed.closed_at);

    execute(
        &fixture,
        format!("DELETE FROM t3_thread_settle_journal WHERE agent_run_id = '{run}'"),
    )
    .await;
    let legacy = ended_run(&fixture.database, environment, &run)
        .await
        .unwrap()
        .unwrap();
    execute(
        &fixture,
        format!(
            "UPDATE agent_runs SET ended_at = '{}' WHERE id = '{run}'",
            t3(1, 0, 0)
        ),
    )
    .await;
    observe_ended_chat(&fixture.host, environment, &legacy, &settled)
        .await
        .unwrap();
    assert_eq!(settlement_state(&fixture, &run).await, None);
    assert_eq!(terminal_frames(&fixture, &run).await, 1);
}

#[tokio::test]
async fn recent_close_and_reopen_keep_old_runs_in_their_environments_top_twenty() {
    let fixture = ChatFixture::start().await;
    let endpoint = fixture.host.ready_endpoint().unwrap();
    let mut ids = Vec::new();
    for index in 0..23 {
        let (run, _) = launched(&fixture, &format!("ended-order-{index}")).await;
        end_by_ticketry(&fixture, &run).await;
        execute(
            &fixture,
            format!(
                "UPDATE agent_runs SET ended_at = '{}' WHERE id = '{run}'",
                t3(index, 0, 0)
            ),
        )
        .await;
        ids.push(run);
    }
    execute(
        &fixture,
        format!(
            "UPDATE agent_runs SET closed_at = '{}' WHERE id = '{}'",
            t3(25, 0, 0),
            ids[0]
        ),
    )
    .await;
    execute(
        &fixture,
        format!(
            "UPDATE agent_runs SET reopened_at = '{}' WHERE id = '{}'",
            t3(30, 0, 0),
            ids[1]
        ),
    )
    .await;
    execute(
        &fixture,
        format!(
            "UPDATE agent_runs SET t3_environment_id = 'elsewhere' WHERE id = '{}'",
            ids[22]
        ),
    )
    .await;
    let watched = ended_runs(&fixture.database, endpoint.environment_id(), 20)
        .await
        .unwrap();
    let ordered: Vec<_> = watched.iter().map(|row| row.id.as_str()).collect();
    assert_eq!(ordered.len(), 20);
    assert_eq!(&ordered[..2], &[ids[1].as_str(), ids[0].as_str()]);
    assert!(!ordered.contains(&ids[2].as_str()));
    assert!(!ordered.contains(&ids[22].as_str()));
}

#[tokio::test]
async fn archived_deleted_missing_and_unreachable_threads_do_not_change_ended_chats() {
    let fixture = ChatFixture::start().await;
    let watcher = Watcher::new(fixture.host.clone());
    for field in ["archivedAt", "deletedAt"] {
        let (run, thread) = launched(&fixture, field).await;
        end_by_ticketry(&fixture, &run).await;
        state(&fixture, &thread, true);
        set(
            &fixture,
            &thread,
            vec![turn(2, "running", 4, false)],
            vec![],
        );
        fixture.chat.edit_thread(&thread, |projection| {
            projection["thread"][field] = json!(t3(6, 0, 0));
        });
        watcher.poll_ended().await;
        assert_eq!(column(&fixture, &run, "closed_at").await, None);
        assert_eq!(column(&fixture, &run, "t3_outside_activity_at").await, None);
        assert_eq!(settlement_state(&fixture, &run).await, None);
        assert_eq!(terminal_frames(&fixture, &run).await, 0);
    }
    let (missing, _) = launched(&fixture, "ended-missing").await;
    end_by_ticketry(&fixture, &missing).await;
    execute(
        &fixture,
        format!("UPDATE agent_runs SET t3_thread_id = 'missing-thread' WHERE id = '{missing}'"),
    )
    .await;
    watcher.poll_ended().await;
    assert_eq!(column(&fixture, &missing, "closed_at").await, None);
    assert_eq!(settlement_state(&fixture, &missing).await, None);

    let (unreachable, thread) = launched(&fixture, "ended-unreachable").await;
    end_by_ticketry(&fixture, &unreachable).await;
    state(&fixture, &thread, true);
    fixture.host_went_down();
    watcher.poll_ended().await;
    assert_eq!(column(&fixture, &unreachable, "closed_at").await, None);
    assert_eq!(settlement_state(&fixture, &unreachable).await, None);
}
