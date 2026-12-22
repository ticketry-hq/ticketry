use std::sync::atomic::Ordering;
use std::time::Duration;

use sea_orm::ConnectionTrait;
use serde_json::{json, Value};
use ticketry_launch::{RunHost, RunReopenError};

use crate::chat_close_turn::take_turn;
use crate::test_chat_fake::ChatFixture;

async fn closed_fixture() -> (ChatFixture, String, String) {
    let fixture = ChatFixture::start().await;
    let prepared = fixture
        .prepare("closed-chat", "reply with OK")
        .await
        .unwrap();
    fixture.launch(&prepared).await.unwrap();
    let run = prepared.effect.agent_run_id;
    let thread = field(&fixture, &run, "t3_thread_id").await.unwrap();
    fixture.chat.complete_turn(&thread);
    ticketry_runs::close_chat_run(&fixture.database, &run)
        .await
        .unwrap();
    fixture
        .database
        .execute_unprepared("UPDATE t3_cleanup_journal SET state = 'confirmed'")
        .await
        .unwrap();
    fixture.chat.edit_thread(&thread, |projection| {
        projection["thread"]["settledOverride"] = json!("settled");
    });
    (fixture, run, thread)
}

async fn field(fixture: &ChatFixture, run: &str, column: &str) -> Option<String> {
    fixture
        .text(&format!(
            "SELECT {column} FROM agent_runs WHERE id = '{run}'"
        ))
        .await
}

fn commands(fixture: &ChatFixture) -> Vec<Value> {
    fixture
        .server
        .requests()
        .into_iter()
        .map(|(_, payload)| payload)
        .filter(|payload| {
            matches!(
                payload["type"].as_str(),
                Some("thread.settle" | "thread.unsettle")
            )
        })
        .collect()
}

#[tokio::test]
async fn reopen_unsettles_an_already_unsettled_parent_and_keeps_the_run_ended() {
    let (fixture, run, thread) = closed_fixture().await;
    fixture.chat.edit_thread(&thread, |projection| {
        projection["thread"]["settledOverride"] = Value::Null;
    });
    fixture.chat.add_child("reopen-side-chat", None);
    fixture.chat.add_family_member(&thread, "reopen-side-chat");
    fixture.chat.edit_thread("reopen-side-chat", |projection| {
        projection["thread"]["settledOverride"] = json!("settled");
        projection["thread"]["lineage"] = json!({"parentThreadId": thread, "sideChat": true});
    });
    let ended = field(&fixture, &run, "ended_at").await;
    let lifecycle = field(&fixture, &run, "lifecycle_state").await;
    fixture.host.reopen(&run).await.unwrap();
    assert_eq!(field(&fixture, &run, "closed_at").await, None);
    assert_eq!(field(&fixture, &run, "closed_by").await, None);
    assert!(field(&fixture, &run, "reopened_at").await.is_some());
    assert_eq!(field(&fixture, &run, "ended_at").await, ended);
    assert_eq!(field(&fixture, &run, "lifecycle_state").await, lifecycle);
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM t3_thread_settle_journal")
            .await,
        0
    );
    let payload = fixture.text("SELECT payload FROM runs_status_events WHERE event_kind = 'agent_run.terminal_activity' AND json_extract(payload, '$.type') = 'outside_activity'").await.unwrap();
    let payload: Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(payload["run"]["closed_at"], Value::Null);
    let reads = fixture.chat.reads.load(Ordering::SeqCst);
    fixture.host.reopen(&run).await.unwrap();
    assert_eq!(fixture.chat.reads.load(Ordering::SeqCst), reads);
    let sent = commands(&fixture);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["reason"], "user");
    assert_eq!(sent[0]["threadId"], thread);
    assert_eq!(
        fixture.chat.threads.lock().unwrap()["reopen-side-chat"]["thread"]["settledOverride"],
        "settled"
    );
}

#[tokio::test]
async fn loss_after_apply_is_confirmed_and_loss_before_apply_leaves_the_close() {
    let (fixture, run, _) = closed_fixture().await;
    let closed = field(&fixture, &run, "closed_at").await;
    fixture
        .chat
        .settlement
        .lose_command
        .store(true, Ordering::SeqCst);
    assert_eq!(
        fixture.host.reopen(&run).await,
        Err(RunReopenError::HostUnavailable)
    );
    assert_eq!(field(&fixture, &run, "closed_at").await, closed);
    fixture
        .chat
        .settlement
        .lose_command
        .store(false, Ordering::SeqCst);
    fixture
        .chat
        .settlement
        .drop_reply
        .store(true, Ordering::SeqCst);
    fixture.host.reopen(&run).await.unwrap();
    assert_eq!(field(&fixture, &run, "closed_at").await, None);
    assert_eq!(commands(&fixture).len(), 2, "One send in each user attempt");
}

#[tokio::test]
async fn refusal_keeps_the_close_and_a_later_user_action_has_a_fresh_id() {
    let (fixture, run, _) = closed_fixture().await;
    let closed = field(&fixture, &run, "closed_at").await;
    let message = "Fixture refused this unsettle.";
    *fixture.chat.settlement.refuse_unsettle.lock().unwrap() = Some(message.into());
    assert_eq!(
        fixture.host.reopen(&run).await,
        Err(RunReopenError::Refused {
            message: message.into()
        })
    );
    assert_eq!(field(&fixture, &run, "closed_at").await, closed);
    *fixture.chat.settlement.refuse_unsettle.lock().unwrap() = None;
    fixture.host.reopen(&run).await.unwrap();
    let sent = commands(&fixture);
    assert_eq!(sent.len(), 2);
    assert_ne!(sent[0]["commandId"], sent[1]["commandId"]);
    assert_eq!(field(&fixture, &run, "closed_at").await, None);
}

#[tokio::test]
async fn reopen_refuses_gone_threads_and_a_mismatched_or_unreachable_environment() {
    let (fixture, run, thread) = closed_fixture().await;
    let environment = field(&fixture, &run, "t3_environment_id").await.unwrap();
    fixture
        .database
        .execute_unprepared("UPDATE agent_runs SET t3_environment_id = 'elsewhere'")
        .await
        .unwrap();
    assert_eq!(
        fixture.host.reopen(&run).await,
        Err(RunReopenError::HostUnavailable)
    );
    fixture
        .database
        .execute_unprepared(&format!(
            "UPDATE agent_runs SET t3_environment_id = '{environment}'"
        ))
        .await
        .unwrap();
    for column in ["archivedAt", "deletedAt"] {
        fixture.chat.edit_thread(&thread, |projection| {
            projection["thread"][column] = json!("2026-12-01T10:00:00Z");
        });
        assert_eq!(
            fixture.host.reopen(&run).await,
            Err(RunReopenError::ThreadGone)
        );
        fixture.chat.edit_thread(&thread, |projection| {
            projection["thread"][column] = Value::Null;
        });
    }
    fixture.chat.threads.lock().unwrap().remove(&thread);
    assert_eq!(
        fixture.host.reopen(&run).await,
        Err(RunReopenError::ThreadGone)
    );
    fixture.host_went_down();
    assert_eq!(
        fixture.host.reopen(&run).await,
        Err(RunReopenError::HostUnavailable)
    );
    assert!(commands(&fixture).is_empty());
    assert!(field(&fixture, &run, "closed_at").await.is_some());
}

#[tokio::test]
async fn a_failed_status_write_rolls_back_reopen_and_its_journal_delete() {
    let (fixture, run, _) = closed_fixture().await;
    let closed = field(&fixture, &run, "closed_at").await;
    fixture
        .database
        .execute_unprepared(
            "CREATE TRIGGER fail_reopen_event BEFORE INSERT ON runs_status_events
         WHEN NEW.event_kind = 'agent_run.terminal_activity' BEGIN
           SELECT RAISE(ABORT, 'test: status event unavailable');
         END;",
        )
        .await
        .unwrap();
    assert_eq!(fixture.host.reopen(&run).await, Err(RunReopenError::Failed));
    assert_eq!(field(&fixture, &run, "closed_at").await, closed);
    assert_eq!(field(&fixture, &run, "reopened_at").await, None);
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM t3_thread_settle_journal")
            .await,
        1
    );
}

#[tokio::test]
async fn the_drain_rechecks_its_generation_after_waiting_for_reopen() {
    let (fixture, run, thread) = closed_fixture().await;
    let endpoint = fixture.host.ready_endpoint().unwrap();
    let turn = take_turn(&run).await;
    let reopen = fixture.host.reopen(&run);
    let drain = crate::thread_settle_drain::drain(&fixture.host, &endpoint);
    tokio::pin!(reopen, drain);
    let wait = Duration::from_millis(40);
    assert!(tokio::time::timeout(wait, reopen.as_mut()).await.is_err());
    assert!(tokio::time::timeout(wait, drain.as_mut()).await.is_err());
    assert!(commands(&fixture).is_empty());
    drop(turn);
    // Poll both to completion together, as a join would.
    let (mut opened, mut drained) = (None, false);
    while opened.is_none() || !drained {
        tokio::select! {
            result = &mut reopen, if opened.is_none() => opened = Some(result),
            () = &mut drain, if !drained => drained = true,
        }
    }
    opened.unwrap().unwrap();
    assert_eq!(commands(&fixture).len(), 1);
    assert_eq!(commands(&fixture)[0]["type"], "thread.unsettle");
    assert_eq!(field(&fixture, &run, "closed_at").await, None);
    assert_eq!(
        fixture.chat.threads.lock().unwrap()[&thread]["thread"]["settledOverride"],
        "active"
    );
}
