//! A closed chat continued in T3 Code: the outside-activity mark undoes the
//! close, and acknowledging the mark never closes it again (CDN-3622). A turn
//! from before the close marks the chat but leaves it closed.

use super::*;

#[tokio::test]
async fn outside_activity_on_a_closed_chat_reopens_it_and_the_event_carries_it_open() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = launched(&fixture, "req-closed").await;
    let mut first = turn(1, "running", 1, false);
    first["requestedAt"] = json!("2026-01-01T00:00:00.000Z");
    set(&fixture, &thread, vec![first.clone()], vec![]);
    let watcher = Watcher::new(fixture.host.clone());
    watcher.reconcile_once().await;
    end_by_ticketry(&fixture, &run).await;
    fixture
        .database
        .execute_unprepared(&format!(
            "UPDATE agent_runs SET closed_at = '2026-01-01T00:05:00Z' WHERE id = '{run}'"
        ))
        .await
        .unwrap();
    assert_eq!(watcher.poll_ended().await.marked, 0);
    assert!(column(&fixture, &run, "closed_at").await.is_some());

    first["status"] = json!("interrupted");
    let later = turn(2, "running", 9, false);
    set(&fixture, &thread, vec![first, later], vec![]);
    assert_eq!(watcher.poll_ended().await.marked, 1);
    assert_eq!(column(&fixture, &run, "closed_at").await, None);
    let payload = fixture
        .text(&format!(
            "SELECT payload FROM runs_status_events WHERE agent_run_id = '{run}' AND event_kind = 'agent_run.terminal_activity'"
        ))
        .await
        .unwrap();
    let payload: Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(payload["run"]["closed_at"], Value::Null);
    assert!(payload["run"]["outside_activity_at"].is_string());

    fixture
        .database
        .execute_unprepared(&format!(
            "UPDATE agent_runs SET t3_outside_activity_at = NULL WHERE id = '{run}'"
        ))
        .await
        .unwrap();
    fixture.chat.edit_thread(&thread, |_| {});
    assert_eq!(watcher.poll_ended().await.marked, 0);
    assert_eq!(
        column(&fixture, &run, "closed_at").await,
        None,
        "an acknowledged mark leaves the chat open"
    );
}

#[tokio::test]
async fn a_turn_from_before_the_close_marks_the_chat_but_leaves_it_closed() {
    let fixture = ChatFixture::start().await;
    let (run, thread) = launched(&fixture, "req-closed-late").await;
    let mut first = turn(1, "running", 1, false);
    first["requestedAt"] = json!("2026-01-01T00:00:00.000Z");
    set(&fixture, &thread, vec![first.clone()], vec![]);
    let watcher = Watcher::new(fixture.host.clone());
    watcher.reconcile_once().await;
    end_by_ticketry(&fixture, &run).await;
    // The person continues the ended chat on the phone at minute 9, then
    // closes it in Ticketry at minute 10, before the next ended-chat poll.
    let closed_at = (*BASE + chrono::Duration::minutes(10))
        .naive_utc()
        .format("%Y-%m-%d %H:%M:%S%.f")
        .to_string();
    fixture
        .database
        .execute_unprepared(&format!(
            "UPDATE agent_runs SET closed_at = '{closed_at}' WHERE id = '{run}'"
        ))
        .await
        .unwrap();
    first["status"] = json!("interrupted");
    set(&fixture, &thread, vec![first, turn(2, "running", 9, false)], vec![]);
    assert_eq!(watcher.poll_ended().await.marked, 1);
    assert!(column(&fixture, &run, "t3_outside_activity_at").await.is_some());
    assert_eq!(
        column(&fixture, &run, "closed_at").await.as_deref(),
        Some(closed_at.as_str()),
        "the close came after the turn, so it stands"
    );
}
