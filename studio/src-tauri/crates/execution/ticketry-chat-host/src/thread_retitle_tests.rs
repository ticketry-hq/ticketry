//! Renaming a live run's thread on the built-in endpoint: one unjournalled
//! `thread.metadata.update` with the title, to the run's thread; a refused,
//! unknown or unreachable rename is an error that leaves the run as it was;
//! a run with no live thread sends nothing. A ticket run between launch
//! preparation and its accepted `thread.create` names a thread T3 does not
//! have yet: it awaits its thread and a rename sends nothing (CDN-3652). The
//! attached endpoint's case is in `attached_launch_tests.rs`.

use std::sync::atomic::Ordering;

use sea_orm::{ConnectionTrait, EntityTrait};
use serde_json::Value;
use ticketry_entities::agent_run;
use ticketry_launch::{RunHost, RunHostError};

use super::rename_failure;
use crate::test_chat_fake::ChatFixture;

const TITLE: &str = "CODING-7 \u{b7} Title the thread \u{b7} Review";

/// A launched ticket run and its thread.
pub(crate) async fn live_ticket_run(fixture: &ChatFixture, request: &str) -> (String, String) {
    let prepared = fixture.prepare_ticket(request).await.unwrap();
    fixture.launch_ticket(&prepared).await.unwrap();
    let run = prepared.effect.agent_run_id.clone();
    let thread = fixture
        .text(&format!(
            "SELECT t3_thread_id FROM agent_runs WHERE id = '{run}'"
        ))
        .await
        .unwrap();
    (run, thread)
}

/// Every rename T3 was sent.
pub(crate) fn renames(fixture: &ChatFixture) -> Vec<Value> {
    fixture
        .server
        .requests()
        .into_iter()
        .filter(|(_, payload)| payload["type"] == "thread.metadata.update")
        .map(|(_, payload)| payload)
        .collect()
}

/// The run row, the run's journal rows and its launch effects, as one value.
async fn run_record(fixture: &ChatFixture, run: &str) -> (agent_run::Model, i64, String) {
    let row = agent_run::Entity::find_by_id(run)
        .one(&fixture.database)
        .await
        .unwrap()
        .unwrap();
    let commands = fixture
        .count(&format!(
            "SELECT COUNT(*) FROM t3_thread_commands WHERE agent_run_id = '{run}'"
        ))
        .await;
    let effects = fixture
        .text(&format!(
            "SELECT group_concat(state) FROM runs_launch_effects WHERE agent_run_id = '{run}'"
        ))
        .await
        .unwrap_or_default();
    (row, commands, effects)
}

#[tokio::test]
async fn a_retitle_sends_one_rename_with_the_title_to_the_runs_thread() {
    let fixture = ChatFixture::start_ticketed().await;
    let (run, thread) = live_ticket_run(&fixture, "req-retitle").await;
    let before = run_record(&fixture, &run).await;

    assert_eq!(fixture.host.retitle(&run, TITLE).await, Ok(()));

    let sent = renames(&fixture);
    assert_eq!(sent.len(), 1, "{sent:?}");
    let rename = sent[0].as_object().unwrap();
    let mut fields: Vec<_> = rename.keys().map(String::as_str).collect();
    fields.sort_unstable();
    assert_eq!(fields, ["commandId", "threadId", "title", "type"]);
    assert_eq!(rename["threadId"], thread.as_str());
    assert_eq!(rename["title"], TITLE);
    assert!(rename["commandId"]
        .as_str()
        .unwrap()
        .starts_with("ticketry-retitle-"));
    let held = fixture.chat.threads.lock().unwrap()[&thread]["thread"]["title"].clone();
    assert_eq!(held, TITLE, "T3 holds the new title");
    assert_eq!(run_record(&fixture, &run).await, before, "nothing journalled");

    fixture.host.retitle(&run, TITLE).await.unwrap();
    let sent = renames(&fixture);
    assert_eq!(sent.len(), 2, "each call sends once");
    assert_ne!(sent[0]["commandId"], sent[1]["commandId"], "a fresh id each time");
}

#[tokio::test]
async fn a_refused_or_unknown_rename_is_an_error_that_leaves_the_run_untouched() {
    let fixture = ChatFixture::start_ticketed().await;
    let (run, _) = live_ticket_run(&fixture, "req-refused").await;
    let before = run_record(&fixture, &run).await;
    let retitle = &fixture.chat.retitle;

    retitle.refuse.store(true, Ordering::SeqCst);
    let refused = fixture.host.retitle(&run, TITLE).await;
    assert!(
        matches!(&refused, Err(RunHostError::Rejected { message }) if message.contains("locked")),
        "{refused:?}"
    );
    retitle.refuse.store(false, Ordering::SeqCst);

    retitle.unknown_command.store(true, Ordering::SeqCst);
    let unknown = fixture.host.retitle(&run, TITLE).await;
    assert!(
        matches!(unknown, Err(RunHostError::Rejected { .. })),
        "{unknown:?}"
    );
    retitle.unknown_command.store(false, Ordering::SeqCst);

    fixture.forget_threads();
    let gone = fixture.host.retitle(&run, TITLE).await;
    assert!(matches!(gone, Err(RunHostError::Rejected { .. })), "{gone:?}");

    assert_eq!(renames(&fixture).len(), 3, "each was sent once, never retried");
    assert_eq!(run_record(&fixture, &run).await, before);
}

#[tokio::test]
async fn a_rename_with_the_host_down_is_an_error_that_sends_nothing() {
    let fixture = ChatFixture::start_ticketed().await;
    let (run, _) = live_ticket_run(&fixture, "req-down").await;
    let before = run_record(&fixture, &run).await;
    fixture.host_went_down();

    assert_eq!(
        fixture.host.retitle(&run, TITLE).await,
        Err(RunHostError::Unavailable)
    );
    assert!(renames(&fixture).is_empty());
    assert_eq!(run_record(&fixture, &run).await, before);
}

#[tokio::test]
async fn a_rename_whose_run_cannot_be_read_is_a_storage_error_that_sends_nothing() {
    let fixture = ChatFixture::start_ticketed().await;
    let (run, _) = live_ticket_run(&fixture, "req-unreadable").await;
    // The run row reads, but its journalled create cannot.
    fixture
        .database
        .execute_unprepared("ALTER TABLE t3_thread_commands RENAME TO t3_thread_commands_gone")
        .await
        .unwrap();

    let unreadable = fixture.host.retitle(&run, TITLE).await;
    let Err(error @ RunHostError::Storage { .. }) = &unreadable else {
        panic!("{unreadable:?}");
    };
    assert!(renames(&fixture).is_empty());
    // The thread is read from the run, so the log names it unknown.
    assert_eq!(
        rename_failure(&run, None, error),
        format!("[chat-host] thread rename for run {run}, thread unknown: {error}")
    );
}

#[tokio::test]
async fn a_rename_whose_answer_is_lost_is_an_error_sent_once() {
    let fixture = ChatFixture::start_ticketed().await;
    let (run, _) = live_ticket_run(&fixture, "req-lost").await;
    let before = run_record(&fixture, &run).await;
    fixture.chat.retitle.drop_reply.store(true, Ordering::SeqCst);

    let lost = fixture.host.retitle(&run, TITLE).await;
    assert!(matches!(lost, Err(RunHostError::Pending { .. })), "{lost:?}");
    assert_eq!(renames(&fixture).len(), 1, "never resent");
    assert_eq!(run_record(&fixture, &run).await, before);
}

#[tokio::test]
async fn a_run_with_no_live_thread_sends_nothing() {
    let fixture = ChatFixture::start_ticketed().await;
    let (run, thread) = live_ticket_run(&fixture, "req-ended").await;
    fixture.end(&run).await;
    // Even with the host down, a run that is not live is left alone.
    fixture.host_went_down();

    assert_eq!(fixture.host.retitle(&run, TITLE).await, Ok(()));
    assert_eq!(fixture.host.retitle("no-such-run", TITLE).await, Ok(()));
    // A threadless run is hand-made; production names a ticket run's thread
    // at preparation (see the awaiting case below).
    crate::test_store::insert_chat_run(&fixture.database, "threadless-run", "env-a", None).await;
    assert_eq!(fixture.host.retitle("threadless-run", TITLE).await, Ok(()));
    assert!(renames(&fixture).is_empty());
    let held = fixture.chat.threads.lock().unwrap()[&thread]["thread"]["title"].clone();
    assert_ne!(held, TITLE, "the ended run's thread keeps its last title");
}

#[tokio::test]
async fn a_live_run_of_another_chat_server_sends_nothing() {
    let fixture = ChatFixture::start_ticketed().await;
    crate::test_store::insert_chat_run(
        &fixture.database,
        "elsewhere-run",
        "env-elsewhere",
        Some("thread-elsewhere"),
    )
    .await;

    assert_eq!(fixture.host.retitle("elsewhere-run", TITLE).await, Ok(()));
    assert!(renames(&fixture).is_empty());
}

#[tokio::test]
async fn a_prepared_ticket_run_awaits_its_thread_until_the_create_is_accepted() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-awaiting").await.unwrap();
    let run = prepared.effect.agent_run_id.clone();
    let thread = fixture
        .text(&format!(
            "SELECT t3_thread_id FROM agent_runs WHERE id = '{run}'"
        ))
        .await
        .expect("preparation names the thread before T3 creates it");

    // A move between preparation and the accepted create.
    assert_eq!(fixture.host.awaits_thread(&run).await, Ok(true));
    assert_eq!(fixture.host.retitle(&run, TITLE).await, Ok(()));
    assert!(renames(&fixture).is_empty(), "no rename to a thread T3 lacks");
    assert!(!fixture.chat.threads.lock().unwrap().contains_key(&thread));

    fixture.launch_ticket(&prepared).await.unwrap();
    assert_eq!(fixture.host.awaits_thread(&run).await, Ok(false));
    let launched = fixture.chat.threads.lock().unwrap()[&thread]["thread"]["title"].clone();
    assert_ne!(launched, TITLE, "the create carries the launch's title");

    // The caller's next pass renames the created thread.
    fixture.host.retitle(&run, TITLE).await.unwrap();
    assert_eq!(renames(&fixture).len(), 1);
    let held = fixture.chat.threads.lock().unwrap()[&thread]["thread"]["title"].clone();
    assert_eq!(held, TITLE);
}

#[tokio::test]
async fn a_run_whose_create_was_refused_neither_awaits_nor_renames() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-refused-create").await.unwrap();
    let run = prepared.effect.agent_run_id.clone();
    fixture
        .database
        .execute_unprepared(&format!(
            "UPDATE t3_thread_commands SET state = 'rejected' \
             WHERE agent_run_id = '{run}' AND kind = 'launch_thread'"
        ))
        .await
        .unwrap();

    assert_eq!(fixture.host.awaits_thread(&run).await, Ok(false));
    assert_eq!(fixture.host.retitle(&run, TITLE).await, Ok(()));
    assert!(renames(&fixture).is_empty());
}

#[tokio::test]
async fn ended_unknown_and_live_runs_do_not_await_a_thread() {
    let fixture = ChatFixture::start_ticketed().await;
    let (live, _) = live_ticket_run(&fixture, "req-live").await;
    let (ended, _) = live_ticket_run(&fixture, "req-ended-await").await;
    fixture.end(&ended).await;

    assert_eq!(fixture.host.awaits_thread(&live).await, Ok(false));
    assert_eq!(fixture.host.awaits_thread(&ended).await, Ok(false));
    assert_eq!(fixture.host.awaits_thread("no-such-run").await, Ok(false));
}

#[tokio::test]
async fn a_lost_create_reply_awaits_until_recovery_adopts_the_thread() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-lost-create").await.unwrap();
    let run = prepared.effect.agent_run_id.clone();
    let ticket = &fixture.chat.ticket;
    ticket.drop_create_reply.store(true, Ordering::SeqCst);
    let pending = fixture.launch_ticket(&prepared).await.unwrap_err();
    assert!(matches!(pending, RunHostError::Pending { .. }), "{pending:?}");
    ticket.drop_create_reply.store(false, Ordering::SeqCst);

    // T3 holds the thread, but its create is not settled: wait for recovery.
    assert_eq!(fixture.host.awaits_thread(&run).await, Ok(true));
    assert_eq!(fixture.host.retitle(&run, TITLE).await, Ok(()));
    assert!(renames(&fixture).is_empty());

    fixture.expire_leases().await;
    crate::launch_recovery::ChatLaunchRecovery::new(fixture.host.clone())
        .pass()
        .await;
    assert_eq!(fixture.effect_state(&prepared).await, "applied");
    assert_eq!(fixture.host.awaits_thread(&run).await, Ok(false));
    fixture.host.retitle(&run, TITLE).await.unwrap();
    assert_eq!(renames(&fixture).len(), 1);
}
