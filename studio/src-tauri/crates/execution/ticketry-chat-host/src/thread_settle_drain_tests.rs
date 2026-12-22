use std::sync::atomic::Ordering;

use chrono::{Duration, Utc};
use sea_orm::ConnectionTrait;
use serde_json::{json, Value};
use ticketry_runs::close_chat_run;

use crate::launch_recovery::ChatLaunchRecovery;
use crate::test_chat_fake::ChatFixture;
use crate::watcher::Watcher;

async fn launch(fixture: &ChatFixture) -> (String, String) {
    let prepared = fixture.prepare("close", "reply with ok").await.unwrap();
    fixture.launch(&prepared).await.unwrap();
    let run = prepared.effect.agent_run_id;
    let thread = fixture
        .text(&format!(
            "SELECT t3_thread_id FROM agent_runs WHERE id = '{run}'"
        ))
        .await
        .unwrap();
    (run, thread)
}

async fn state(fixture: &ChatFixture) -> Option<String> {
    fixture
        .text("SELECT state FROM t3_thread_settle_journal")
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
                Some("run.interrupt" | "thread.settle")
            )
        })
        .collect()
}

fn related(fixture: &ChatFixture, parent: &str, name: &str, direct_parent: &str, side_chat: bool) {
    fixture.chat.add_child(name, None);
    fixture.chat.add_family_member(parent, name);
    fixture.chat.edit_thread(name, |projection| {
        projection["thread"]["lineage"] =
            json!({"parentThreadId": direct_parent, "sideChat": side_chat});
    });
}

#[tokio::test]
async fn ready_drains_a_close_by_stopping_the_side_chat_then_settling_it_and_the_parent() {
    let fixture = ChatFixture::start().await;
    let (run, parent) = launch(&fixture).await;
    related(&fixture, &parent, "side", &parent, true);
    related(&fixture, &parent, "fork", &parent, false);
    related(&fixture, &parent, "nested-side", "side", true);
    related(&fixture, &parent, "archived-side", &parent, true);
    fixture.chat.edit_thread("archived-side", |projection| {
        projection["thread"]["archivedAt"] = json!("2026-12-07T11:00:00Z");
    });

    fixture.host_went_down();
    close_chat_run(&fixture.database, &run).await.unwrap();
    assert_eq!(state(&fixture).await.as_deref(), Some("owed"));
    let watcher = Watcher::new(fixture.host.clone());
    watcher.on_ready().await;
    assert!(commands(&fixture).is_empty());

    fixture.fixed.lock().unwrap().down = false;
    watcher.on_ready().await;
    let sent = commands(&fixture);
    let order: Vec<_> = sent
        .iter()
        .map(|payload| {
            (
                payload["type"].as_str().unwrap(),
                payload["threadId"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        order,
        [
            ("run.interrupt", parent.as_str()),
            ("run.interrupt", "side"),
            ("thread.settle", "side"),
            ("thread.settle", parent.as_str()),
        ]
    );
    assert_eq!(sent[2]["expectedLatestRunId"], "run:thread:side:ordinal:1");
    assert_eq!(
        sent[3]["expectedLatestRunId"],
        format!("run:thread:{parent}:ordinal:1")
    );
    assert_ne!(sent[2]["commandId"], sent[3]["commandId"]);
    assert_eq!(state(&fixture).await.as_deref(), Some("settled"));
    let threads = fixture.chat.threads.lock().unwrap();
    for thread in ["side", parent.as_str()] {
        assert_eq!(threads[thread]["thread"]["settledOverride"], "settled");
    }
    for thread in ["fork", "nested-side"] {
        assert_eq!(threads[thread]["runs"][0]["status"], "running");
    }
}

#[tokio::test]
async fn a_lost_send_retries_the_same_id_across_restart_and_skips_an_already_settled_side_chat() {
    let fixture = ChatFixture::start().await;
    let (run, parent) = launch(&fixture).await;
    related(&fixture, &parent, "side", &parent, true);
    fixture.chat.complete_turn("side");
    fixture.chat.apply_external_settlement("side", true);
    close_chat_run(&fixture.database, &run).await.unwrap();
    fixture
        .chat
        .settlement
        .lose_command
        .store(true, Ordering::SeqCst);
    Watcher::new(fixture.host.clone()).on_ready().await;
    assert_eq!(state(&fixture).await.as_deref(), Some("owed"));

    fixture
        .chat
        .settlement
        .lose_command
        .store(false, Ordering::SeqCst);
    Watcher::new(fixture.restarted_host()).on_ready().await;
    let sent: Vec<_> = commands(&fixture)
        .into_iter()
        .filter(|p| p["type"] == "thread.settle")
        .collect();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0], sent[1]);
    assert_eq!(sent[0]["threadId"], parent);
    assert_eq!(state(&fixture).await.as_deref(), Some("settled"));
}

#[tokio::test]
async fn a_parent_turn_requested_after_close_reopens_and_sends_no_settlement() {
    let fixture = ChatFixture::start().await;
    let (run, parent) = launch(&fixture).await;
    close_chat_run(&fixture.database, &run).await.unwrap();
    let at = (Utc::now() + Duration::seconds(1)).to_rfc3339();
    fixture.chat.edit_thread(&parent, |projection| {
        projection["runs"].as_array_mut().unwrap().push(json!({
            "id": "phone-turn", "ordinal": 2, "status": "completed",
            "requestedAt": at, "userMessageId": "phone-message",
        }));
    });
    ChatLaunchRecovery::new(fixture.host.clone()).pass().await;

    assert_eq!(state(&fixture).await, None);
    assert!(commands(&fixture)
        .iter()
        .all(|p| p["type"] != "thread.settle"));
    assert_eq!(
        fixture.count("SELECT COUNT(*) FROM agent_runs WHERE closed_at IS NULL
            AND closed_by IS NULL AND reopened_at IS NOT NULL AND t3_outside_activity_at IS NOT NULL").await,
        1
    );
}

#[tokio::test]
async fn refusal_backs_off_uses_a_fresh_command_and_stops_sending_at_twelve() {
    let fixture = ChatFixture::start().await;
    let (run, parent) = launch(&fixture).await;
    close_chat_run(&fixture.database, &run).await.unwrap();
    fixture.chat.edit_thread(&parent, |projection| {
        projection["runtimeRequests"] = json!([{"kind": "command", "status": "pending"}]);
    });
    let recovery = ChatLaunchRecovery::new(fixture.host.clone());
    recovery.pass().await;
    assert_eq!(state(&fixture).await.as_deref(), Some("owed"));
    assert_eq!(
        fixture
            .count("SELECT attempts FROM t3_thread_settle_journal")
            .await,
        1
    );

    recovery.pass().await;
    assert_eq!(
        fixture
            .count("SELECT attempts FROM t3_thread_settle_journal")
            .await,
        1
    );
    fixture
        .database
        .execute_unprepared(
            "UPDATE t3_thread_settle_journal SET attempts = 11, next_attempt_at = NULL",
        )
        .await
        .unwrap();
    recovery.pass().await;
    assert_eq!(state(&fixture).await.as_deref(), Some("failed"));
    assert_eq!(
        fixture
            .count("SELECT attempts FROM t3_thread_settle_journal")
            .await,
        12
    );

    recovery.pass().await;
    let sent: Vec<_> = commands(&fixture)
        .into_iter()
        .filter(|p| p["type"] == "thread.settle")
        .collect();
    assert_eq!(sent.len(), 2);
    assert_ne!(sent[0]["commandId"], sent[1]["commandId"]);
    fixture.chat.apply_external_settlement(&parent, true);
    recovery.pass().await;
    assert_eq!(state(&fixture).await.as_deref(), Some("settled"));
}

#[tokio::test]
async fn a_ready_host_in_another_environment_does_not_pay_the_close() {
    let fixture = ChatFixture::start().await;
    let (run, _) = launch(&fixture).await;
    close_chat_run(&fixture.database, &run).await.unwrap();
    fixture
        .database
        .execute_unprepared("UPDATE agent_runs SET t3_environment_id = 'another-host'")
        .await
        .unwrap();
    Watcher::new(fixture.host.clone()).on_ready().await;

    assert!(commands(&fixture).is_empty());
    assert_eq!(state(&fixture).await.as_deref(), Some("owed"));
}

#[tokio::test]
async fn an_archived_parent_removes_the_debt_without_settling_or_interrupting_a_side_chat() {
    let fixture = ChatFixture::start().await;
    let (run, parent) = launch(&fixture).await;
    related(&fixture, &parent, "side", &parent, true);
    close_chat_run(&fixture.database, &run).await.unwrap();
    fixture.chat.edit_thread(&parent, |projection| {
        projection["thread"]["archivedAt"] = json!("2026-12-07T11:00:00Z");
    });
    ChatLaunchRecovery::new(fixture.host.clone()).pass().await;

    assert_eq!(state(&fixture).await, None);
    assert!(commands(&fixture)
        .iter()
        .all(|p| p["threadId"] != "side" && p["type"] != "thread.settle"));
}

#[tokio::test]
async fn a_lost_reply_after_apply_is_confirmed_from_the_snapshot_after_restart() {
    let fixture = ChatFixture::start().await;
    let (run, _) = launch(&fixture).await;
    close_chat_run(&fixture.database, &run).await.unwrap();
    fixture
        .chat
        .settlement
        .drop_reply
        .store(true, Ordering::SeqCst);
    Watcher::new(fixture.host.clone()).on_ready().await;
    assert_eq!(state(&fixture).await.as_deref(), Some("owed"));

    Watcher::new(fixture.restarted_host()).on_ready().await;
    assert_eq!(state(&fixture).await.as_deref(), Some("settled"));
    let settles = commands(&fixture)
        .iter()
        .filter(|p| p["type"] == "thread.settle")
        .count();
    assert_eq!(settles, 1);
}

#[tokio::test]
async fn end_keeps_the_thread_open_and_a_later_close_is_paid_on_a_live_tick() {
    let fixture = ChatFixture::start().await;
    let (run, parent) = launch(&fixture).await;
    fixture.end(&run).await;
    let recovery = ChatLaunchRecovery::new(fixture.host.clone());
    recovery.pass().await;
    assert_eq!(state(&fixture).await, None);
    assert!(commands(&fixture)
        .iter()
        .all(|p| p["type"] != "thread.settle"));

    close_chat_run(&fixture.database, &run).await.unwrap();
    recovery
        .drain_due_cleanups(std::time::Duration::from_secs(2))
        .await;
    assert_eq!(state(&fixture).await.as_deref(), Some("settled"));
    let sent = commands(&fixture);
    let closes: Vec<_> = sent
        .iter()
        .filter(|p| p["type"] == "thread.settle")
        .collect();
    assert_eq!(closes.len(), 1);
    assert_eq!(closes[0]["threadId"], parent);
}

#[tokio::test]
async fn a_pending_end_does_not_delay_the_side_chat_interrupt_but_blocks_settlement() {
    let fixture = ChatFixture::start().await;
    let (run, parent) = launch(&fixture).await;
    related(&fixture, &parent, "side", &parent, true);
    *fixture.chat.ignore_interrupts_for.lock().unwrap() = Some(parent.clone());
    close_chat_run(&fixture.database, &run).await.unwrap();
    let watcher = Watcher::new(fixture.host.clone());
    watcher.on_ready().await;

    let sent = commands(&fixture);
    assert!(sent
        .iter()
        .any(|p| p["type"] == "run.interrupt" && p["threadId"] == "side"));
    assert!(sent.iter().all(|p| p["type"] != "thread.settle"));
    assert_eq!(state(&fixture).await.as_deref(), Some("owed"));
    {
        let threads = fixture.chat.threads.lock().unwrap();
        assert_eq!(threads[&parent]["runs"][0]["status"], "running");
        assert_eq!(threads["side"]["runs"][0]["status"], "interrupted");
    }

    *fixture.chat.ignore_interrupts_for.lock().unwrap() = None;
    watcher.on_ready().await;
    assert_eq!(state(&fixture).await.as_deref(), Some("settled"));
}

#[tokio::test]
async fn an_already_settled_parent_is_marked_without_a_command() {
    let fixture = ChatFixture::start().await;
    let (run, parent) = launch(&fixture).await;
    fixture.chat.complete_turn(&parent);
    close_chat_run(&fixture.database, &run).await.unwrap();
    fixture.chat.apply_external_settlement(&parent, true);
    ChatLaunchRecovery::new(fixture.host.clone()).pass().await;

    assert_eq!(state(&fixture).await.as_deref(), Some("settled"));
    assert!(commands(&fixture)
        .iter()
        .all(|p| p["type"] != "thread.settle"));
}

#[tokio::test]
async fn an_accepted_settle_a_read_does_not_show_yet_stays_owed() {
    let fixture = ChatFixture::start().await;
    let (run, parent) = launch(&fixture).await;
    close_chat_run(&fixture.database, &run).await.unwrap();
    fixture
        .chat
        .settlement
        .accept_unseen
        .store(true, Ordering::SeqCst);
    let recovery = ChatLaunchRecovery::new(fixture.host.clone());
    recovery.pass().await;
    assert_eq!(state(&fixture).await.as_deref(), Some("owed"));
    assert_eq!(
        fixture
            .count("SELECT attempts FROM t3_thread_settle_journal")
            .await,
        0
    );

    // T3's read catches up with the accepted command.
    fixture.chat.apply_external_settlement(&parent, true);
    recovery.pass().await;
    assert_eq!(state(&fixture).await.as_deref(), Some("settled"));
    let settles = commands(&fixture)
        .iter()
        .filter(|p| p["type"] == "thread.settle")
        .count();
    assert_eq!(settles, 1);
}
