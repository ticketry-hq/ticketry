//! Startup reconciliation meeting a chat host that is installed but not yet
//! taking ticket launches (D-34). An automated decision is left pending, not
//! spent, so the next pass delivers it once the host is Ready; the wait is
//! bounded by the time since the host was installed, after which the
//! refusal is spent as before.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use sea_orm::ConnectionTrait;
use ticketry_launch::ChatHostSlot;
use ticketry_runs::RunHostKind;
use ticketry_work_management::{pending, record, CallerScope, LaunchPolicyDecision};

use super::chat_delivery::ChatDelivery;
use super::chat_host_fake::{down_slot, FakeChatRunHost};
use super::launch_delivery::execution_legacy_fixture::CLAIMED_CHILD;
use super::launch_delivery::{count, decision};

const ATTEMPT: &str = "a5000000000000000000000000000001";
const TRANSITION: &str = "b5000000000000000000000000000001";

/// A Chat-default store, a starting host, and an auto-start decision with
/// its pending root Automation Attempt, as a restart finds them.
async fn auto_start() -> (ChatDelivery, LaunchPolicyDecision) {
    auto_start_in(down_slot()).await
}

/// As [`auto_start`], with `chat` as the launch service's chat slot.
async fn auto_start_in(
    chat: (ChatHostSlot, Arc<FakeChatRunHost>),
) -> (ChatDelivery, LaunchPolicyDecision) {
    let chat = ChatDelivery::with(chat).await;
    chat.default_host("t3_thread").await;
    let state = decision().state_id;
    chat.database
        .execute_unprepared(&format!(
            "INSERT INTO automation_attempts (id,transition_id,issue_id,from_state_id,\
             to_state_id,workflow_revision,status,retryable,retry_of_id,root_attempt_id,\
             created_at,updated_at) VALUES ('{ATTEMPT}','{TRANSITION}','{CLAIMED_CHILD}',\
             '{state}','{state}',0,'pending',1,NULL,NULL,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP)"
        ))
        .await
        .unwrap();
    let decision = record(
        &chat.database,
        &LaunchPolicyDecision {
            chat_environment_id: None,
            decision_id: "decision-startup".to_owned(),
            caller_scope: CallerScope::AutoStart,
            idempotency_key: TRANSITION.to_owned(),
            ..decision()
        },
    )
    .await
    .unwrap();
    (chat, decision)
}

async fn is_pending(chat: &ChatDelivery, decision: &LaunchPolicyDecision) -> bool {
    pending(&chat.database, 100)
        .await
        .unwrap()
        .iter()
        .any(|candidate| candidate.decision_id == decision.decision_id)
}

async fn attempt_is(chat: &ChatDelivery, status: &str, extra: &str) -> bool {
    count(
        &chat.database,
        &format!(
            "SELECT COUNT(*) AS count FROM automation_attempts \
             WHERE id = '{ATTEMPT}' AND status = '{status}' {extra}"
        ),
    )
    .await
        == 1
}

#[tokio::test]
async fn an_auto_start_waits_for_a_starting_host_then_runs_once_it_is_ready() {
    let (chat, decision) = auto_start().await;

    assert_eq!(
        chat.deliver(&decision).await,
        Err("chat_host_unavailable".to_owned())
    );
    assert!(is_pending(&chat, &decision).await, "left for the next pass");
    assert!(attempt_is(&chat, "pending", "").await, "not settled failed");
    assert_eq!(
        count(
            &chat.database,
            "SELECT COUNT(*) AS count FROM runs_launch_effects"
        )
        .await,
        0
    );

    chat.host.ready.store(true, Ordering::SeqCst);
    let launched = chat.deliver(&decision).await.unwrap();

    assert_eq!(launched.host, RunHostKind::T3Thread);
    assert_eq!(chat.host.started().len(), 1);
    assert!(!is_pending(&chat, &decision).await);
}

#[tokio::test]
async fn a_host_still_not_accepting_after_the_grace_spends_the_auto_start() {
    let (chat, decision) = auto_start().await;
    chat.launch
        .chat_host()
        .backdate_install(Duration::from_secs(121));

    assert_eq!(
        chat.deliver(&decision).await,
        Err("chat_host_unavailable".to_owned())
    );

    assert!(!is_pending(&chat, &decision).await, "spent once");
    assert!(attempt_is(&chat, "failed", "AND retryable = 1").await);
    assert!(chat.host.started().is_empty());
}

/// The desktop checks an installed release before any host exists (D-37);
/// startup reconciliation in that window must wait, neither spending the
/// decision nor starting the Chat default in a terminal.
#[tokio::test]
async fn an_auto_start_waits_while_the_installed_release_is_still_checked() {
    let slot = ChatHostSlot::new();
    slot.expect_host();
    let (chat, decision) = auto_start_in((slot, Arc::new(FakeChatRunHost::default()))).await;

    assert_eq!(
        chat.deliver(&decision).await,
        Err("chat_host_unavailable".to_owned())
    );
    assert!(is_pending(&chat, &decision).await, "left for the next pass");
    assert!(attempt_is(&chat, "pending", "").await, "not settled failed");

    assert!(chat.host.started().is_empty());

    // A damaged install withdraws the host: the default then runs in a
    // terminal, as with no install at all.
    chat.launch.chat_host().withdraw_expected_host();
    let launched = chat.deliver(&decision).await.unwrap();
    assert_eq!(launched.host, RunHostKind::Terminal);
    assert!(!is_pending(&chat, &decision).await);
}
