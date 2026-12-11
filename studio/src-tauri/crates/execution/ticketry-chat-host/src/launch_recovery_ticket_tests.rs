//! Each lost reply recovers to one thread and one first message; an ended or
//! never-sent launch is settled without a send; replay leaves launch rows
//! alone.

use std::sync::atomic::Ordering;

use sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait};
use ticketry_launch::RunHostError;

use crate::launch_recovery::ChatLaunchRecovery;
use crate::test_chat_fake::ChatFixture;
use crate::ticket_launch::RUN_ENDED_CODE;

async fn recover(fixture: &ChatFixture) {
    fixture.expire_leases().await;
    ChatLaunchRecovery::new(fixture.host.clone()).pass().await;
}

async fn one_thread_one_message(fixture: &ChatFixture, run: &str) {
    let threads = fixture.chat.threads.lock().unwrap().clone();
    assert_eq!(threads.len(), 1);
    let thread = threads.values().next().unwrap();
    assert_eq!(thread["messages"].as_array().unwrap().len(), 1, "{run}");
    assert_eq!(thread["runs"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_lost_create_reply_recovers_to_one_thread_and_one_message() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-lost-create").await.unwrap();
    fixture
        .chat
        .ticket
        .drop_create_reply
        .store(true, Ordering::SeqCst);
    let pending = fixture.launch_ticket(&prepared).await.unwrap_err();
    assert!(matches!(pending, RunHostError::Pending { .. }));
    fixture
        .chat
        .ticket
        .drop_create_reply
        .store(false, Ordering::SeqCst);
    recover(&fixture).await;
    assert_eq!(fixture.effect_state(&prepared).await, "applied");
    assert_eq!(fixture.chat.ticket.creates.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.chat.dispatches.load(Ordering::SeqCst), 1);
    one_thread_one_message(&fixture, &prepared.effect.agent_run_id).await;
}

#[tokio::test]
async fn a_board_launch_that_lost_its_destination_never_sends_the_first_message() {
    let fixture = ChatFixture::start_ticketed().await;
    let request_id = "a".repeat(64);
    let prepared = fixture.prepare_ticket(&request_id).await.unwrap();
    fixture
        .chat
        .ticket
        .drop_create_reply
        .store(true, Ordering::SeqCst);
    assert!(matches!(
        fixture.launch_ticket(&prepared).await,
        Err(RunHostError::Pending { .. })
    ));
    fixture
        .chat
        .ticket
        .drop_create_reply
        .store(false, Ordering::SeqCst);

    // The existing effect still has its Board receipt, even though the
    // destination no longer has an active local Board identity.
    ticketry_runs::install_board_launch_receipts(&fixture.database)
        .await
        .unwrap();
    let transaction = fixture.database.begin().await.unwrap();
    ticketry_runs::record_board_launch_receipt(
        &transaction,
        &ticketry_runs::BoardLaunchReceipt {
            launch_key: request_id,
            source_mac_id: "source-mac".into(),
            issue_id: "remote-task".into(),
            person_id: "person".into(),
            person_name: "Person".into(),
            requested_host: Some("t3_thread".into()),
            run_id: prepared.effect.agent_run_id.clone(),
            effect_id: prepared.effect.effect_id.clone(),
        },
    )
    .await
    .unwrap();
    transaction.commit().await.unwrap();

    recover(&fixture).await;
    assert_eq!(fixture.effect_state(&prepared).await, "cleanup_pending");
    assert_eq!(fixture.chat.dispatches.load(Ordering::SeqCst), 0);
    recover(&fixture).await;
    assert_eq!(fixture.effect_state(&prepared).await, "failed");
    assert_eq!(fixture.chat.dispatches.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_fresh_move_that_lost_its_destination_never_sends_the_first_message() {
    let fixture = ChatFixture::start_ticketed().await;
    let request_id = uuid::Uuid::new_v4().to_string();
    let prepared = fixture.prepare_ticket(&request_id).await.unwrap();
    fixture
        .chat
        .ticket
        .drop_create_reply
        .store(true, Ordering::SeqCst);
    assert!(matches!(
        fixture.launch_ticket(&prepared).await,
        Err(RunHostError::Pending { .. })
    ));
    fixture
        .chat
        .ticket
        .drop_create_reply
        .store(false, Ordering::SeqCst);
    fixture
        .database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO board_chat_move_receipts (
            operation_id, issue_id, source_mac_id, source_run_id, source_environment_id,
            source_thread_id, destination_mac_id, destination_run_id,
            destination_environment_id, destination_thread_id, workflow_chat, phase,
            launch_request_id, requester_person_id, requires_remote_launch_consent
         ) VALUES ('move', 'ticket', 'source', 'original-run', 'source-environment',
                   'original-thread', 'destination', ?, 'destination-environment', '',
                   1, 'prepared', ?, ?, 1)",
            [
                prepared.effect.agent_run_id.as_str().into(),
                request_id.into(),
                uuid::Uuid::new_v4().to_string().into(),
            ],
        ))
        .await
        .unwrap();

    recover(&fixture).await;
    assert_eq!(fixture.effect_state(&prepared).await, "cleanup_pending");
    assert_eq!(fixture.chat.dispatches.load(Ordering::SeqCst), 0);
    recover(&fixture).await;
    assert_eq!(fixture.effect_state(&prepared).await, "failed");
    assert_eq!(fixture.chat.dispatches.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_lost_dispatch_reply_is_adopted_without_a_second_message() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-lost-dispatch").await.unwrap();
    fixture
        .chat
        .drop_dispatch_reply
        .store(true, Ordering::SeqCst);
    fixture.launch_ticket(&prepared).await.unwrap_err();
    fixture
        .chat
        .drop_dispatch_reply
        .store(false, Ordering::SeqCst);
    recover(&fixture).await;
    assert_eq!(fixture.effect_state(&prepared).await, "applied");
    assert_eq!(fixture.chat.dispatches.load(Ordering::SeqCst), 1);
    one_thread_one_message(&fixture, &prepared.effect.agent_run_id).await;
}

#[tokio::test]
async fn a_crash_after_register_re_registers_the_same_name_and_creates_once() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-lost-register").await.unwrap();
    fixture
        .chat
        .ticket
        .drop_register_reply
        .store(true, Ordering::SeqCst);
    fixture.launch_ticket(&prepared).await.unwrap_err();
    fixture
        .chat
        .ticket
        .drop_register_reply
        .store(false, Ordering::SeqCst);
    assert_eq!(fixture.chat.ticket.creates.load(Ordering::SeqCst), 0);
    recover(&fixture).await;
    assert_eq!(fixture.effect_state(&prepared).await, "applied");
    let ticket = &fixture.chat.ticket;
    assert_eq!(ticket.registers.load(Ordering::SeqCst), 2);
    assert_eq!(ticket.creates.load(Ordering::SeqCst), 1);
    let names: Vec<String> = ticket.servers.lock().unwrap().keys().cloned().collect();
    assert_eq!(names, ["ticketry-r1"]);
    one_thread_one_message(&fixture, &prepared.effect.agent_run_id).await;
}

#[tokio::test]
async fn replay_never_sends_a_launch_row() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-replay").await.unwrap();
    fixture
        .chat
        .ticket
        .drop_create_reply
        .store(true, Ordering::SeqCst);
    fixture.launch_ticket(&prepared).await.unwrap_err();
    // The sender's lease is still live, so the pass leaves the effect alone;
    // its pending first message is not a follow-up.
    let pass = ChatLaunchRecovery::new(fixture.host.clone()).pass().await;
    assert_eq!(pass.follow_ups, 0);
    assert_eq!(fixture.chat.dispatches.load(Ordering::SeqCst), 0);
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM t3_thread_commands WHERE launch_step > 0 AND state = 'pending'")
            .await,
        2
    );
}

#[tokio::test]
async fn an_end_while_unsettled_then_a_restart_settles_without_a_send() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-end-restart").await.unwrap();
    fixture.claim(&prepared).await;
    ticketry_runs::end_chat_run(
        &fixture.database,
        &prepared.effect.agent_run_id,
        ticketry_runs::EndOfLifeOrigin::PersonStopAction,
        None,
    )
    .await
    .unwrap();
    recover(&fixture).await;
    let (state, code) = fixture.effect_outcome(&prepared.effect.effect_id).await;
    assert_eq!(
        (state.as_str(), code.as_deref()),
        ("failed", Some(RUN_ENDED_CODE))
    );
    assert_eq!(fixture.chat.ticket.registers.load(Ordering::SeqCst), 0);
    assert_eq!(fixture.chat.dispatches.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_launch_that_never_saved_its_payloads_fails_retryably_without_a_send() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-unsent").await.unwrap();
    fixture.claim(&prepared).await;
    recover(&fixture).await;
    let (state, code) = fixture.effect_outcome(&prepared.effect.effect_id).await;
    assert_eq!(
        (state.as_str(), code.as_deref()),
        ("failed", Some("chat_launch_interrupted"))
    );
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM t3_thread_commands WHERE launch_step > 0 AND state = 'rejected'")
            .await,
        2
    );
    assert_eq!(fixture.chat.ticket.registers.load(Ordering::SeqCst), 0);
    // A sender that comes back finds the lease gone.
    let late = ticketry_launch::RunHost::start(&*fixture.host, fixture.ticket_start(&prepared))
        .await
        .unwrap_err();
    assert!(matches!(late, RunHostError::Pending { .. }));
    assert_eq!(fixture.chat.ticket.creates.load(Ordering::SeqCst), 0);
}

/// Recovery that cannot save a grant defers the launch instead of ending
/// the run; once the store works the launch is sent.
#[tokio::test]
async fn a_grant_store_failure_in_recovery_defers_then_sends() {
    let grants = tempfile::tempdir().unwrap();
    let fixture = ChatFixture::start_ticketed_in(grants.path()).await;
    let prepared = fixture.prepare_ticket("req-recover-grant").await.unwrap();
    fixture
        .chat
        .ticket
        .drop_register_reply
        .store(true, Ordering::SeqCst);
    fixture.launch_ticket(&prepared).await.unwrap_err();
    fixture
        .chat
        .ticket
        .drop_register_reply
        .store(false, Ordering::SeqCst);
    ChatFixture::lock_grants(grants.path(), true);
    recover(&fixture).await;
    ChatFixture::lock_grants(grants.path(), false);
    let (state, code) = fixture.effect_outcome(&prepared.effect.effect_id).await;
    assert_eq!(
        (state.as_str(), code.as_deref()),
        ("prepared", Some("chat_grant_unavailable"))
    );
    recover(&fixture).await;
    assert_eq!(fixture.effect_state(&prepared).await, "applied");
    one_thread_one_message(&fixture, &prepared.effect.agent_run_id).await;
}

/// A registration T3 refuses in recovery fails the launch once, ends the
/// run and has its server removed; later passes send nothing.
#[tokio::test]
async fn a_refused_registration_in_recovery_settles_once_and_cleans_up() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture
        .prepare_ticket("req-refused-register")
        .await
        .unwrap();
    let ticket = &fixture.chat.ticket;
    ticket.drop_register_reply.store(true, Ordering::SeqCst);
    fixture.launch_ticket(&prepared).await.unwrap_err();
    ticket.drop_register_reply.store(false, Ordering::SeqCst);
    ticket.refuse_register.store(true, Ordering::SeqCst);
    recover(&fixture).await;
    let (state, code) = fixture.effect_outcome(&prepared.effect.effect_id).await;
    assert_eq!(
        (state.as_str(), code.as_deref()),
        ("failed", Some("chat_server_rejected"))
    );
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM t3_thread_commands WHERE launch_step > 0 AND state = 'rejected'")
            .await,
        2
    );
    let run = &prepared.effect.agent_run_id;
    assert_eq!(
        fixture
            .count(&format!(
                "SELECT COUNT(*) FROM agent_runs WHERE id = '{run}' AND ended_at IS NOT NULL"
            ))
            .await,
        1
    );
    recover(&fixture).await;
    assert_eq!(ticket.register_refusals.load(Ordering::SeqCst), 1);
    assert_eq!(ticket.creates.load(Ordering::SeqCst), 0);
    assert!(ticket.servers.lock().unwrap().is_empty());
}

/// A create the crashed sender already marked accepted, resent because T3
/// lost the thread, is done, not the run's end.
#[tokio::test]
async fn a_resent_create_already_accepted_goes_on_to_the_first_message() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-resent-create").await.unwrap();
    let ticket = &fixture.chat.ticket;
    ticket.drop_create_reply.store(true, Ordering::SeqCst);
    fixture.launch_ticket(&prepared).await.unwrap_err();
    ticket.drop_create_reply.store(false, Ordering::SeqCst);
    // The sender marked the create before it crashed; T3 then lost the thread.
    let create = fixture
        .text("SELECT command_id FROM t3_thread_commands WHERE launch_step = 1")
        .await
        .unwrap();
    use sea_orm::ConnectionTrait;
    fixture
        .database
        .execute_unprepared(&format!(
            "UPDATE t3_thread_commands SET state = 'accepted' WHERE command_id = '{create}'"
        ))
        .await
        .unwrap();
    fixture.forget_threads();
    recover(&fixture).await;
    assert_eq!(fixture.effect_state(&prepared).await, "applied");
    assert_eq!(ticket.creates.load(Ordering::SeqCst), 2);
    assert_eq!(fixture.chat.dispatches.load(Ordering::SeqCst), 1);
    one_thread_one_message(&fixture, &prepared.effect.agent_run_id).await;
}
