//! A ticket launch against the fake T3: the steps, their order and payloads,
//! and every stop before `thread.create`.

use std::sync::atomic::Ordering;

use ticketry_launch::RunHost;

use super::*;
use crate::test_chat_fake::ChatFixture;

/// Runs `work` on the test's runtime from inside a fake T3 answer.
fn blocking(
    work: impl std::future::Future<Output = ()> + Send + 'static,
) -> Box<dyn FnOnce() + Send> {
    Box::new(move || {
        tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(work))
    })
}

#[tokio::test]
async fn one_ticket_launch_registers_one_server_creates_one_thread_and_sends_one_message() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-ticket").await.unwrap();
    fixture.launch_ticket(&prepared).await.unwrap();
    assert_eq!(fixture.effect_state(&prepared).await, "applied");
    let sent: Vec<String> = fixture
        .sent()
        .into_iter()
        .filter(|kind| {
            ["server.updateSettings", "thread.create", "message.dispatch"].contains(&kind.as_str())
        })
        .collect();
    assert_eq!(
        sent,
        ["server.updateSettings", "thread.create", "message.dispatch"]
    );
    let ticket = &fixture.chat.ticket;
    assert_eq!(ticket.registers.load(Ordering::SeqCst), 1);
    assert_eq!(ticket.creates.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.chat.dispatches.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.chat.launches.load(Ordering::SeqCst), 0);

    let requests = fixture.server.requests();
    let create = &requests
        .iter()
        .find(|(_, payload)| payload["type"] == "thread.create")
        .unwrap()
        .1;
    assert_eq!(create["title"], "CODING-7 · Title the thread · In Progress");
    assert_eq!(create["branch"], "ticketry-7");
    assert_eq!(create["worktreePath"], fixture.folder());
    assert_eq!(create["runtimeMode"], "auto");
    assert_eq!(create["toolOverrides"]["mcpServers"]["ticketry-r1"], true);
    assert_eq!(create["modelSelection"]["instanceId"], "claudeAgent");
    let dispatch = &requests
        .iter()
        .find(|(_, payload)| payload["type"] == "message.dispatch")
        .unwrap()
        .1;
    let text = dispatch["text"].as_str().unwrap();
    assert!(
        text.starts_with("Ticketry tools for this run are on the MCP server named ticketry-r1.")
    );
    assert!(text.ends_with("\n\nImplement this Story."));

    // The server is registered disabled, with the run's grant as a
    // sensitive value (the listener's check is the app tier's test).
    let server = ticket.servers.lock().unwrap()["ticketry-r1"].clone();
    assert_eq!(server["enabled"], false);
    let entry = &server["transport"]["env"][0];
    assert_eq!(entry["name"], "TICKETRY_MCP_AUTHORIZATION");
    assert_eq!(entry["sensitive"], true);
    assert!(entry["value"].as_str().unwrap().starts_with("Bearer "));
    assert_eq!(
        server["transport"]["args"],
        serde_json::json!([
            "mcp",
            "--data-dir",
            "/data",
            "--agent-run-id",
            prepared.effect.agent_run_id
        ])
    );
    // Both launch rows are settled, with their payloads saved.
    assert_eq!(
        fixture
            .count(
                "SELECT COUNT(*) FROM t3_thread_commands
                    WHERE launch_step > 0 AND state = 'accepted' AND payload IS NOT NULL"
            )
            .await,
        2
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stop_between_register_and_create_sends_nothing_more() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-stop").await.unwrap();
    let database = fixture.database.clone();
    let run = prepared.effect.agent_run_id.clone();
    *fixture.chat.ticket.on_register.lock().unwrap() = Some(blocking(async move {
        let ended = ticketry_runs::end_chat_run(
            &database,
            &run,
            ticketry_runs::EndOfLifeOrigin::PersonStopAction,
            None,
        )
        .await
        .unwrap();
        assert_eq!(ended.launch, ticketry_runs::EndedLaunch::LeftToHolder);
    }));
    let stopped = fixture.launch_ticket(&prepared).await.unwrap_err();
    assert!(matches!(stopped, RunHostError::Rejected { .. }));
    assert_eq!(fixture.chat.ticket.creates.load(Ordering::SeqCst), 0);
    assert_eq!(fixture.chat.dispatches.load(Ordering::SeqCst), 0);
    let (state, code) = fixture.effect_outcome(&prepared.effect.effect_id).await;
    assert_eq!(state, "failed");
    assert_eq!(code.as_deref(), Some(RUN_ENDED_CODE));
    assert_eq!(
        fixture
            .text(&format!(
                "SELECT status FROM agent_runs WHERE id = '{}'",
                prepared.effect.agent_run_id
            ))
            .await
            .as_deref(),
        Some("terminated")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_lost_lease_stops_the_sender_before_thread_create() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-lease").await.unwrap();
    let database = fixture.database.clone();
    *fixture.chat.ticket.on_register.lock().unwrap() = Some(blocking(async move {
        use sea_orm::ConnectionTrait;
        database
            .execute_unprepared(
                "UPDATE runs_launch_effects SET lease_expires_at = '2000-01-01 00:00:00'
                 WHERE state = 'leased'",
            )
            .await
            .unwrap();
    }));
    let stopped = fixture.launch_ticket(&prepared).await.unwrap_err();
    assert!(matches!(stopped, RunHostError::Pending { .. }));
    assert_eq!(fixture.chat.ticket.registers.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.chat.ticket.creates.load(Ordering::SeqCst), 0);
    assert_eq!(fixture.chat.dispatches.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn an_end_before_the_start_settles_the_launch_without_registering() {
    let fixture = ChatFixture::start_ticketed().await;
    let prepared = fixture.prepare_ticket("req-ended").await.unwrap();
    fixture.claim(&prepared).await;
    ticketry_runs::end_chat_run(
        &fixture.database,
        &prepared.effect.agent_run_id,
        ticketry_runs::EndOfLifeOrigin::PersonStopAction,
        None,
    )
    .await
    .unwrap();
    let stopped = RunHost::start(&*fixture.host, fixture.ticket_start(&prepared))
        .await
        .unwrap_err();
    assert!(matches!(stopped, RunHostError::Rejected { .. }));
    assert_eq!(fixture.chat.ticket.registers.load(Ordering::SeqCst), 0);
    let (state, code) = fixture.effect_outcome(&prepared.effect.effect_id).await;
    assert_eq!(
        (state.as_str(), code.as_deref()),
        ("failed", Some(RUN_ENDED_CODE))
    );
}

#[tokio::test]
async fn names_and_the_authority_gate_ticket_launches() {
    let fixture = ChatFixture::start_with(|database| {
        Some(crate::run_grant::TicketRunAuthority {
            run_authority: ticketry_runs::RunAuthority::new(database),
            operations: Vec::new(),
            hook_runner: "/hook".into(),
            data_directory: "/data".into(),
        })
    })
    .await;
    assert!(fixture.host.is_ready());
    assert!(!fixture.host.accepts_ticket_launches());
    let refused = fixture.prepare_ticket("req-early").await.unwrap_err();
    assert_eq!(
        refused.code(),
        ticketry_runs::RunsPersistenceErrorCode::ChatHostUnavailable
    );
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM runs_launch_effects")
            .await,
        0
    );
    assert_eq!(
        fixture.count("SELECT COUNT(*) FROM t3_run_servers").await,
        0
    );
    crate::ChatLaunchRecovery::new(fixture.host.clone())
        .pass()
        .await;
    assert!(fixture.host.accepts_ticket_launches());

    let bare = ChatFixture::start().await;
    bare.host.names.set();
    assert!(!bare.host.accepts_ticket_launches());
}

/// A grant the authority's store cannot save is not the run's end: the
/// launch stops before register, the run stays live and the lease is left.
#[tokio::test]
async fn a_grant_store_failure_leaves_a_live_launch_leased() {
    let grants = tempfile::tempdir().unwrap();
    let fixture = ChatFixture::start_ticketed_in(grants.path()).await;
    let prepared = fixture.prepare_ticket("req-grant-store").await.unwrap();
    ChatFixture::lock_grants(grants.path(), true);
    let stopped = fixture.launch_ticket(&prepared).await.unwrap_err();
    ChatFixture::lock_grants(grants.path(), false);
    assert!(
        matches!(stopped, RunHostError::Pending { .. }),
        "{stopped:?}"
    );
    assert_eq!(fixture.effect_state(&prepared).await, "leased");
    assert_eq!(fixture.chat.ticket.registers.load(Ordering::SeqCst), 0);
    let run = &prepared.effect.agent_run_id;
    assert_eq!(
        fixture
            .count(&format!(
                "SELECT COUNT(*) FROM agent_runs WHERE id = '{run}' AND ended_at IS NULL"
            ))
            .await,
        1
    );
}

/// CDN-3634: "already sent" is read from the rows this host journals, not a
/// copy of their shape. A ticket launch's first message (preamble, then the
/// prompt) and a queued follow-up both answer for their prompt, from a move
/// in the same second onwards; a later move hides them.
#[tokio::test]
async fn the_journal_answers_which_prompts_a_ticket_chat_was_sent_since_a_move() {
    use chrono::{DurationRound, TimeDelta, Utc};
    use ticketry_runs::chat_prompt_sent_since;

    let fixture = ChatFixture::start_ticketed().await;
    // A move's `committed_at` is stored at second precision.
    let moved = Utc::now().duration_trunc(TimeDelta::seconds(1)).unwrap();
    let prepared = fixture.prepare_ticket("req-ticket").await.unwrap();
    fixture.launch_ticket(&prepared).await.unwrap();
    let run = prepared.effect.agent_run_id.clone();
    let sent = |prompt: &'static str, since| {
        let database = fixture.database.clone();
        let run = run.clone();
        async move {
            chat_prompt_sent_since(&database, &run, since, prompt)
                .await
                .unwrap()
        }
    };

    assert!(sent("Implement this Story.", None).await, "first message");
    assert!(sent("Implement this Story.", Some(moved)).await);
    assert!(!sent("Review this Story.", Some(moved)).await);

    assert_eq!(
        fixture
            .host
            .queue(&run, "Review this Story.", "decision-1")
            .await,
        Ok(ticketry_launch::Delivery::Sent)
    );
    assert!(sent("Review this Story.", Some(moved)).await, "a follow-up");

    let later = Utc::now() + TimeDelta::seconds(2);
    assert!(!sent("Implement this Story.", Some(later)).await);
    assert!(!sent("Review this Story.", Some(later)).await);
}
