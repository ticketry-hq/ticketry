//! Which host takes a ticket stage run: one start in the task's worktree when
//! the host takes it; a host that cannot take it, or material it cannot run,
//! leaves the incumbent live; an incumbent that will not end settles the
//! destination unsent. The decision is delivered exactly once on every path.

use std::sync::Arc;

use ticketry_runs::RunHostKind;
use ticketry_work_management::{record, LaunchPolicyDecision};

use super::{count, decision, down_slot, ready_slot, ChatDelivery, INCUMBENT};

#[tokio::test]
async fn a_chat_run_starts_once_in_the_task_worktree() {
    let chat = ChatDelivery::with(ready_slot()).await;
    let decision = chat.recorded(Some("t3_thread"), None).await;

    let launched = chat.deliver(&decision).await.unwrap();

    assert_eq!(launched.host, RunHostKind::T3Thread);
    assert_eq!(launched.provider.as_deref(), Some("codex"));
    let starts = chat.host.started();
    assert_eq!(starts.len(), 1);
    let ticket = starts[0].ticket.clone().expect("a ticket start");
    // The host titles the thread '<KEY> · <state>' from these.
    assert_eq!(
        (ticket.key.as_str(), ticket.state_name.as_str()),
        ("T893-893", "Todo")
    );
    assert_eq!(
        starts[0].worktree_path,
        chat.worktree
            .path()
            .canonicalize()
            .unwrap()
            .display()
            .to_string()
    );
    assert!(chat.delivered(&decision).await);
}

#[tokio::test]
async fn the_stored_default_sends_a_run_to_a_ready_chat_host() {
    let chat = ChatDelivery::with(ready_slot()).await;
    chat.default_host("t3_thread").await;
    let decision = chat.recorded(None, None).await;

    let launched = chat.deliver(&decision).await.unwrap();

    assert_eq!(launched.host, RunHostKind::T3Thread);
    assert_eq!(chat.host.started().len(), 1);
}

#[tokio::test]
async fn a_host_that_cannot_take_it_or_a_profile_leaves_the_incumbent_live() {
    for (slot, profile, code) in [
        (down_slot(), None, "chat_host_unavailable"),
        (ready_slot(), Some("fast"), "chat_profile_unsupported"),
    ] {
        let chat = ChatDelivery::with(slot).await;
        chat.incumbent().await;
        let decision = chat.recorded(Some("t3_thread"), profile).await;

        assert_eq!(chat.deliver(&decision).await, Err(code.to_owned()));

        assert!(!chat.ended(INCUMBENT).await, "{code}: incumbent still live");
        assert!(chat.host.ended().is_empty() && chat.host.started().is_empty());
        assert!(chat.delivered(&decision).await, "{code}: delivered once");
        // A replay finds it delivered: the reconciler never retries it.
        assert_eq!(
            count(
                &chat.database,
                "SELECT COUNT(*) AS count FROM runs_launch_effects"
            )
            .await,
            0,
            "{code}: nothing prepared"
        );
    }
}

#[tokio::test]
async fn an_incumbent_that_does_not_end_settles_the_destination_unsent() {
    let chat = ChatDelivery::with(ready_slot()).await;
    chat.incumbent().await;
    chat.host.hold(INCUMBENT);
    let decision = LaunchPolicyDecision {
        chat_environment_id: None,
        caller_scope: ticketry_work_management::CallerScope::Subtree,
        host: Some("t3_thread".to_owned()),
        ..decision()
    };
    let decision = record(&chat.database, &decision).await.unwrap();

    assert_eq!(
        chat.deliver(&decision).await,
        Err("previous_run_unconfirmed".to_owned())
    );

    assert!(chat.host.started().is_empty(), "nothing sent");
    assert!(chat.delivered(&decision).await);
    assert_eq!(
        count(
            &chat.database,
            "SELECT COUNT(*) AS count FROM runs_launch_effects \
             WHERE state IN ('prepared', 'leased')"
        )
        .await,
        0,
        "the destination is settled, so recovery never starts it"
    );
}

/// An incumbent whose end takes as long as an idle wait (110 s in the gate;
/// a held end here): the lease outlasts it and the destination starts once.
#[tokio::test]
async fn a_slow_incumbent_is_replaced_and_the_destination_starts_once() {
    let chat = Arc::new(ChatDelivery::with(ready_slot()).await);
    chat.incumbent().await;
    let (entered, release) = chat.host.gate_next_end();
    let decision = LaunchPolicyDecision {
        chat_environment_id: None,
        caller_scope: ticketry_work_management::CallerScope::Subtree,
        host: Some("t3_thread".to_owned()),
        ..decision()
    };
    let decision = record(&chat.database, &decision).await.unwrap();

    let delivering = {
        let chat = chat.clone();
        let decision = decision.clone();
        tokio::spawn(async move { chat.deliver(&decision).await })
    };
    entered.notified().await;
    assert!(chat.host.started().is_empty(), "no start before the end");
    release.notify_one();
    let launched = delivering.await.unwrap().unwrap();

    assert_eq!(launched.host, RunHostKind::T3Thread);
    assert_eq!(chat.host.ended(), [INCUMBENT]);
    assert_eq!(chat.host.started().len(), 1);
    assert!(chat.ended(INCUMBENT).await);
    assert!(chat.delivered(&decision).await);
}
