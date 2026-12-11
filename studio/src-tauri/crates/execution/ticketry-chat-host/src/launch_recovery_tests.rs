use std::sync::atomic::Ordering;

use super::*;
use crate::command_journal::CommandKind;
use crate::test_chat_fake::ChatFixture;
use sea_orm::ConnectionTrait;
use ticketry_launch::{Delivery, RunHost, RunHostError};

fn recovery(fixture: &ChatFixture) -> Arc<ChatLaunchRecovery> {
    ChatLaunchRecovery::new(fixture.host.clone())
}

async fn thread_of(fixture: &ChatFixture, run: &str) -> String {
    fixture
        .text(&format!(
            "SELECT t3_thread_id FROM agent_runs WHERE id = '{run}'"
        ))
        .await
        .unwrap()
}

#[tokio::test]
async fn a_launch_is_sent_once_and_settles_its_first_turn() {
    let fixture = ChatFixture::start().await;
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    fixture.launch(&prepared).await.unwrap();
    assert_eq!(fixture.effect_state(&prepared).await, "applied");
    assert_eq!(fixture.chat.launches.load(Ordering::SeqCst), 1);
    let run = &prepared.effect.agent_run_id;
    assert_eq!(
        fixture
            .text(&format!(
                "SELECT lifecycle_state FROM agent_runs WHERE id = '{run}'"
            ))
            .await
            .as_deref(),
        Some("working")
    );
    assert_eq!(
        fixture
            .text("SELECT state FROM t3_thread_commands WHERE kind = 'launch_thread'")
            .await
            .as_deref(),
        Some("accepted")
    );
    let sent = fixture
        .server
        .requests()
        .into_iter()
        .find(|(tag, _)| tag == crate::orchestration_commands::LAUNCH_THREAD)
        .unwrap()
        .1;
    assert_eq!(sent["threadId"], thread_of(&fixture, run).await);
    assert_eq!(sent["workspaceStrategy"]["worktreePath"], fixture.folder());
    assert_eq!(sent["modelSelection"]["instanceId"], "claudeAgent");
    assert_eq!(fixture.chat.projects.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_refused_launch_fails_and_its_command_stays_rejected() {
    let fixture = ChatFixture::start().await;
    fixture.chat.refuse_launch.store(true, Ordering::SeqCst);
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    let error = fixture.launch(&prepared).await.unwrap_err();
    assert!(matches!(error, RunHostError::Rejected { .. }), "{error:?}");
    assert_eq!(fixture.effect_state(&prepared).await, "failed");
    assert_eq!(
        fixture
            .text("SELECT state FROM t3_thread_commands")
            .await
            .as_deref(),
        Some("rejected")
    );
    assert_eq!(recovery(&fixture).pass().await, RecoveryPass::default());
    assert_eq!(fixture.chat.launches.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_thread_in_another_folder_is_stopped_and_the_launch_fails() {
    let fixture = ChatFixture::start().await;
    *fixture.chat.elsewhere.lock().unwrap() = Some("/somewhere/else".into());
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    let error = fixture.launch(&prepared).await.unwrap_err();
    assert!(matches!(error, RunHostError::Rejected { .. }), "{error:?}");
    assert_eq!(fixture.effect_state(&prepared).await, "failed");
    assert_eq!(fixture.chat.interrupts.load(Ordering::SeqCst), 1);
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM t3_thread_commands WHERE kind = 'interrupt_run' AND state = 'accepted'")
            .await,
        1
    );
}

#[tokio::test]
async fn a_lost_reply_is_adopted_after_restart_without_a_second_send() {
    let fixture = ChatFixture::start().await;
    fixture.chat.drop_launch_reply.store(true, Ordering::SeqCst);
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    let error = fixture.launch(&prepared).await.unwrap_err();
    assert!(matches!(error, RunHostError::Pending { .. }), "{error:?}");
    assert_eq!(fixture.effect_state(&prepared).await, "leased");
    // Turn 1 finishes while Ticketry is down.
    let thread = thread_of(&fixture, &prepared.effect.agent_run_id).await;
    fixture.chat.complete_turn(&thread);
    // A live lease is left alone.
    assert_eq!(recovery(&fixture).pass().await, RecoveryPass::default());
    assert_eq!(fixture.effect_state(&prepared).await, "leased");
    fixture.expire_leases().await;
    let pass = recovery(&fixture).pass().await;
    assert_eq!(pass.adopted, 1, "{pass:?}");
    assert_eq!(fixture.effect_state(&prepared).await, "applied");
    assert_eq!(fixture.chat.launches.load(Ordering::SeqCst), 1);
    assert!(
        fixture
            .text("SELECT runtime_evidence FROM runs_launch_effects")
            .await
            .unwrap()
            .contains("\"adopted\":true")
    );
}

#[tokio::test]
async fn a_launch_never_sent_is_sent_by_recovery_with_its_journaled_ids() {
    let fixture = ChatFixture::start().await;
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    let command = CommandJournal::launch_command(&fixture.database, &prepared.effect.agent_run_id)
        .await
        .unwrap()
        .unwrap();
    let pass = recovery(&fixture).pass().await;
    assert_eq!(pass.resent, 1, "{pass:?}");
    assert_eq!(fixture.effect_state(&prepared).await, "applied");
    let requests = fixture.server.requests();
    let sent = &requests
        .iter()
        .find(|(tag, _)| tag == crate::orchestration_commands::LAUNCH_THREAD)
        .unwrap()
        .1;
    assert_eq!(sent["commandId"], command.command_id);
    assert_eq!(sent["threadId"], command.thread_id);
    assert_eq!(
        sent["initialMessage"]["messageId"],
        command.message_id.unwrap()
    );
}

#[tokio::test]
async fn of_two_concurrent_passes_only_one_sends() {
    let fixture = ChatFixture::start().await;
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    let (one, two) = (recovery(&fixture), recovery(&fixture));
    let (first, second) = futures_util::future::join(one.pass(), two.pass()).await;
    assert_eq!(first.resent + second.resent, 1, "{first:?} {second:?}");
    assert_eq!(fixture.chat.launches.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.effect_state(&prepared).await, "applied");
}

#[tokio::test]
async fn an_unreadable_host_defers_instead_of_resending() {
    let fixture = ChatFixture::start().await;
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    fixture.chat.unreadable.store(true, Ordering::SeqCst);
    let pass = recovery(&fixture).pass().await;
    assert_eq!(pass.deferred, 1, "{pass:?}");
    assert_eq!(fixture.effect_state(&prepared).await, "prepared");
    assert_eq!(fixture.chat.launches.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_cleanup_pending_launch_is_interrupted_and_never_adopted() {
    let fixture = ChatFixture::start().await;
    fixture.chat.drop_launch_reply.store(true, Ordering::SeqCst);
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    let _ = fixture.launch(&prepared).await;
    // The launch was failed without proof that T3's work stopped.
    settle_failed(
        &fixture.host.runs,
        &prepared.effect.effect_id,
        "launch-owner",
        "chat_launch_abandoned",
        "abandoned",
        false,
    )
    .await
    .unwrap();
    assert_eq!(fixture.effect_state(&prepared).await, "cleanup_pending");
    let pass = recovery(&fixture).pass().await;
    assert_eq!((pass.adopted, pass.cleaned), (0, 1), "{pass:?}");
    assert_eq!(fixture.chat.interrupts.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.effect_state(&prepared).await, "failed");
    assert!(
        !fixture
            .text("SELECT COALESCE(runtime_evidence, '') FROM runs_launch_effects")
            .await
            .unwrap_or_default()
            .contains("adopted")
    );
}

#[tokio::test]
async fn a_follow_up_with_a_lost_reply_is_settled_from_the_thread() {
    let fixture = ChatFixture::start().await;
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    fixture.launch(&prepared).await.unwrap();
    let run = prepared.effect.agent_run_id.clone();
    fixture
        .chat
        .drop_dispatch_reply
        .store(true, Ordering::SeqCst);
    fixture.chat.complete_turn(&thread_of(&fixture, &run).await);
    let delivery = fixture.host.deliver(&run, "and again", "root-1").await;
    assert_eq!(
        delivery,
        Ok(Delivery::InFlight),
        "a lost reply after journaling"
    );
    fixture
        .chat
        .drop_dispatch_reply
        .store(false, Ordering::SeqCst);
    let pass = recovery(&fixture).pass().await;
    assert_eq!(pass.follow_ups, 1, "{pass:?}");
    assert_eq!(fixture.chat.dispatches.load(Ordering::SeqCst), 1);
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM t3_thread_commands WHERE state = 'pending'")
            .await,
        0
    );
}

#[tokio::test]
async fn a_follow_up_never_received_is_resent_with_its_saved_ids() {
    let fixture = ChatFixture::start().await;
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    fixture.launch(&prepared).await.unwrap();
    let run = prepared.effect.agent_run_id.clone();
    let thread = thread_of(&fixture, &run).await;
    let command = crate::orchestration_commands::dispatch_message(
        "cmd-follow",
        &thread,
        "msg-follow",
        "and again",
    );
    let payload = command.payload.to_string();
    CommandJournal::record_in(
        &fixture.database,
        &crate::command_journal::JournaledCommand {
            command_id: "cmd-follow".into(),
            agent_run_id: run,
            kind: CommandKind::DispatchMessage,
            thread_id: thread,
            message_id: Some("msg-follow".into()),
            payload_digest: crate::command_journal::digest(&[&payload]),
            payload: Some(payload),
            state: "pending".into(),
            launch_step: 0,
        },
    )
    .await
    .unwrap();
    let pass = recovery(&fixture).pass().await;
    assert_eq!(pass.follow_ups, 1, "{pass:?}");
    assert_eq!(fixture.chat.dispatches.load(Ordering::SeqCst), 1);
    let resent = fixture.server.requests().last().unwrap().1.clone();
    assert_eq!(resent["commandId"], "cmd-follow");
    assert_eq!(resent["messageId"], "msg-follow");
}

#[tokio::test]
async fn an_ended_run_has_its_t3_work_stopped() {
    let fixture = ChatFixture::start().await;
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    fixture.launch(&prepared).await.unwrap();
    let transaction = sea_orm::TransactionTrait::begin(&fixture.database)
        .await
        .unwrap();
    ticketry_runs::record_chat_cleanup_in(&transaction, &prepared.effect.agent_run_id)
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    let pass = recovery(&fixture).pass().await;
    assert_eq!(pass.cleaned, 1, "{pass:?}");
    assert_eq!(fixture.chat.interrupts.load(Ordering::SeqCst), 1);
    assert!(
        CommandJournal::pending_cleanups(&fixture.database)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn an_unreadable_journal_defers_instead_of_failing() {
    let fixture = ChatFixture::start().await;
    fixture.chat.drop_launch_reply.store(true, Ordering::SeqCst);
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    let _ = fixture.launch(&prepared).await;
    fixture.expire_leases().await;
    fixture
        .database
        .execute_unprepared("ALTER TABLE t3_thread_commands RENAME TO t3_thread_commands_away")
        .await
        .unwrap();
    let pass = recovery(&fixture).pass().await;
    assert_eq!((pass.deferred, pass.failed), (1, 0), "{pass:?}");
    assert_eq!(fixture.effect_state(&prepared).await, "prepared");
    fixture
        .database
        .execute_unprepared("ALTER TABLE t3_thread_commands_away RENAME TO t3_thread_commands")
        .await
        .unwrap();
    let pass = recovery(&fixture).pass().await;
    assert_eq!(pass.adopted, 1, "{pass:?}");
    assert_eq!(fixture.chat.launches.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_launch_with_no_journaled_command_fails_with_cleanup_open() {
    let fixture = ChatFixture::start().await;
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    fixture
        .database
        .execute_unprepared("DELETE FROM t3_thread_commands")
        .await
        .unwrap();
    let pass = recovery(&fixture).pass().await;
    assert_eq!(pass.failed, 1, "{pass:?}");
    assert_eq!(fixture.effect_state(&prepared).await, "cleanup_pending");
    assert_eq!(fixture.chat.launches.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_launch_is_never_sent_into_another_environment() {
    let fixture = ChatFixture::start().await;
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    let run = &prepared.effect.agent_run_id;
    fixture
        .database
        .execute_unprepared(&format!(
            "UPDATE agent_runs SET t3_environment_id = 'env-old' WHERE id = '{run}'"
        ))
        .await
        .unwrap();
    let error = fixture.launch(&prepared).await.unwrap_err();
    assert!(matches!(error, RunHostError::Unavailable), "{error:?}");
    assert_eq!(fixture.effect_state(&prepared).await, "leased");
    assert_eq!(fixture.chat.launches.load(Ordering::SeqCst), 0);
    assert!(fixture.chat.projects.lock().unwrap().is_empty());
    assert_eq!(
        fixture
            .text(&format!(
                "SELECT t3_environment_id FROM agent_runs WHERE id = '{run}'"
            ))
            .await
            .as_deref(),
        Some("env-old")
    );
    assert_eq!(
        fixture
            .text("SELECT COALESCE(last_error_code, '') FROM runs_launch_effects")
            .await
            .as_deref(),
        Some("")
    );
}

#[tokio::test]
async fn a_project_server_error_leaves_the_launch_pending() {
    let fixture = ChatFixture::start().await;
    *fixture.chat.project_answer.lock().unwrap() = Some((500, r#"{"message":"busy"}"#.into()));
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    let error = fixture.launch(&prepared).await.unwrap_err();
    assert!(matches!(error, RunHostError::Pending { .. }), "{error:?}");
    assert_eq!(fixture.effect_state(&prepared).await, "leased");
}

#[path = "launch_recovery_end_tests.rs"]
mod end;

async fn move_runs_elsewhere(fixture: &ChatFixture) {
    use sea_orm::ConnectionTrait;
    fixture
        .database
        .execute_unprepared("UPDATE agent_runs SET t3_environment_id = 'env-other'")
        .await
        .unwrap();
}

// Phase 6 S1: recovery leaves another chat server's runs as they are.
#[tokio::test]
async fn a_cleanup_of_another_environment_is_not_tried_or_counted() {
    let fixture = ChatFixture::start().await;
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    fixture.launch(&prepared).await.unwrap();
    let transaction = sea_orm::TransactionTrait::begin(&fixture.database)
        .await
        .unwrap();
    ticketry_runs::record_chat_cleanup_in(&transaction, &prepared.effect.agent_run_id)
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    move_runs_elsewhere(&fixture).await;
    let pass = recovery(&fixture).pass().await;
    assert_eq!(pass.cleaned, 0, "{pass:?}");
    assert_eq!(fixture.chat.interrupts.load(Ordering::SeqCst), 0);
    let rows = CommandJournal::pending_cleanups(&fixture.database)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].attempts, 0);
}

#[tokio::test]
async fn an_unsettled_launch_of_another_environment_is_not_recovered() {
    let fixture = ChatFixture::start().await;
    fixture.chat.drop_launch_reply.store(true, Ordering::SeqCst);
    let prepared = fixture.prepare("req-1", "reply with ok").await.unwrap();
    let _ = fixture.launch(&prepared).await;
    fixture.expire_leases().await;
    let before = fixture.effect_state(&prepared).await;
    let launches = fixture.chat.launches.load(Ordering::SeqCst);
    move_runs_elsewhere(&fixture).await;
    recovery(&fixture).pass().await;
    assert_eq!(fixture.effect_state(&prepared).await, before);
    assert_eq!(fixture.chat.launches.load(Ordering::SeqCst), launches);
}
