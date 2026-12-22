use futures_util::StreamExt;
use sea_orm::ConnectionTrait;
use serde_json::json;
use ticketry_runs::{open_status_stream, RunStatusFrame, StatusStreamRequest};

use super::{fetch_snapshot, live_runs, ChatEndpoint, WatchPass, Watcher};
use crate::test_chat_fake::ChatFixture;

const SETTLED_AT: &str = "2026-12-09T20:10:36.123Z";

async fn launch_ticket(fixture: &ChatFixture, request: &str) -> (String, String) {
    let prepared = fixture.prepare_ticket(request).await.unwrap();
    fixture.launch_ticket(&prepared).await.unwrap();
    let run = prepared.effect.agent_run_id;
    let thread = fixture
        .text(&format!(
            "SELECT t3_thread_id FROM agent_runs WHERE id = '{run}'"
        ))
        .await
        .unwrap();
    (run, thread)
}

fn settle(fixture: &ChatFixture, thread: &str) {
    fixture.chat.complete_turn(thread);
    fixture.chat.edit_thread(thread, |projection| {
        projection["thread"]["settledOverride"] = json!("settled");
        projection["thread"]["settledAt"] = json!(SETTLED_AT);
    });
}

#[tokio::test]
async fn a_t3_settled_live_ticket_chat_ends_and_closes_once_at_the_same_host_time() {
    let fixture = ChatFixture::start_ticketed().await;
    let (run, thread) = launch_ticket(&fixture, "settle-ticket").await;
    let watcher = Watcher::new(fixture.host.clone());
    let mut stream = Box::pin(open_status_stream(
        fixture.host.runs.stream(),
        StatusStreamRequest {
            project_id: crate::test_store::PROJECT.to_owned(),
            after_cursor: None,
        },
    ));
    assert!(matches!(
        stream.next().await,
        Some(RunStatusFrame::RunStatusSnapshot(_))
    ));
    assert!(matches!(
        stream.next().await,
        Some(RunStatusFrame::RunStatusCaughtUp(_))
    ));
    settle(&fixture, &thread);

    fixture
        .database
        .execute_unprepared(
            "CREATE TRIGGER refuse_settled_close BEFORE INSERT ON t3_thread_settle_journal
         BEGIN SELECT RAISE(ABORT, 'closed journal unavailable'); END",
        )
        .await
        .unwrap();
    assert_eq!(watcher.reconcile_once().await.ended, 0);
    assert_eq!(fixture.count(&format!(
        "SELECT COUNT(*) FROM agent_runs WHERE id = '{run}' AND ended_at IS NULL AND closed_at IS NULL"
    )).await, 1, "a failed close rolls back the end too");
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM t3_cleanup_journal")
            .await,
        0
    );
    fixture
        .database
        .execute_unprepared("DROP TRIGGER refuse_settled_close")
        .await
        .unwrap();

    assert_eq!(watcher.reconcile_once().await.ended, 1);
    assert_eq!(watcher.reconcile_once().await.ended, 0);
    let stamp = ticketry_runs::normalize_timestamp(SETTLED_AT).unwrap();
    assert_eq!(
        fixture
            .count(&format!(
                "SELECT COUNT(*) FROM agent_runs WHERE id = '{run}' AND ended_at = '{stamp}'
               AND closed_at = '{stamp}' AND closed_by = 't3' AND status = 'terminated'"
            ))
            .await,
        1
    );
    assert_eq!(
        fixture
            .text("SELECT state FROM t3_cleanup_journal")
            .await
            .as_deref(),
        Some("pending")
    );
    assert_eq!(
        fixture
            .text("SELECT state FROM t3_thread_settle_journal")
            .await
            .as_deref(),
        Some("settled")
    );

    let frame = tokio::time::timeout(std::time::Duration::from_secs(3), async {
        while let Some(RunStatusFrame::RunStatusEvent(event)) = stream.next().await {
            if event.agent_run_id.as_deref() == Some(run.as_str())
                && event.event_kind == "agent_run.terminal_activity"
                && event.payload.0["type"] == "closed"
            {
                return event;
            }
        }
        panic!("expected the closed frame on the open status stream");
    })
    .await
    .unwrap();
    assert_eq!(frame.payload.0["at"], stamp);
    assert_eq!(
        fixture
            .count(&format!(
                "SELECT COUNT(*) FROM runs_status_events WHERE agent_run_id = '{run}'
         AND event_kind = 'agent_run.terminal'"
            ))
            .await,
        1
    );

    fixture.chat.apply_external_settlement(&thread, false);
    watcher.poll_ended().await;
    assert_eq!(
        fixture
            .count(&format!(
                "SELECT COUNT(*) FROM agent_runs WHERE id = '{run}' AND ended_at = '{stamp}'
         AND closed_at IS NULL AND reopened_at IS NOT NULL AND status = 'terminated'"
            ))
            .await,
        1
    );
}

#[tokio::test]
async fn an_old_live_read_cannot_overwrite_a_concurrent_person_end_or_close() {
    let fixture = ChatFixture::start_ticketed().await;
    for (request, person_closed) in [("person-end", false), ("person-close", true)] {
        let (run_id, thread) = launch_ticket(&fixture, request).await;
        let endpoint = fixture.host.ready_endpoint().unwrap();
        let observed_live = live_runs(&fixture.database, endpoint.environment_id())
            .await
            .unwrap()
            .into_iter()
            .find(|run| run.id == run_id)
            .unwrap();
        settle(&fixture, &thread);
        let observed_settled =
            fetch_snapshot(endpoint.origin(), &endpoint.bearer_token(), &thread).await;

        if person_closed {
            ticketry_runs::close_chat_run(&fixture.database, &run_id)
                .await
                .unwrap();
        } else {
            fixture.end(&run_id).await;
        }
        let original_end = fixture
            .text(&format!(
                "SELECT ended_at FROM agent_runs WHERE id = '{run_id}'"
            ))
            .await;
        let watcher = Watcher::new(fixture.host.clone());
        let mut pass = WatchPass::default();
        watcher
            .follow(&endpoint, &observed_live, observed_settled, &mut pass)
            .await
            .unwrap();
        assert_eq!(pass.ended, 0);
        assert_eq!(
            fixture
                .text(&format!(
                    "SELECT ended_at FROM agent_runs WHERE id = '{run_id}'"
                ))
                .await,
            original_end
        );
        let close = fixture
            .text(&format!(
                "SELECT closed_by FROM agent_runs WHERE id = '{run_id}'"
            ))
            .await;
        assert_eq!(close.as_deref(), person_closed.then_some("person"));
        let state = fixture
            .text(&format!(
                "SELECT state FROM t3_thread_settle_journal WHERE agent_run_id = '{run_id}'"
            ))
            .await;
        assert_eq!(state.as_deref(), person_closed.then_some("owed"));
    }
}

#[tokio::test]
async fn a_settlement_on_an_archived_thread_is_still_handled_as_archive() {
    let fixture = ChatFixture::start_ticketed().await;
    let (run, thread) = launch_ticket(&fixture, "archived").await;
    settle(&fixture, &thread);
    fixture.chat.edit_thread(&thread, |projection| {
        projection["thread"]["archivedAt"] = json!("2026-12-09T20:27:00Z");
    });

    let watcher = Watcher::new(fixture.host.clone());
    assert_eq!(watcher.reconcile_once().await.ended, 1);
    let stamp = ticketry_runs::normalize_timestamp("2026-12-09T20:27:00Z").unwrap();
    assert_eq!(
        fixture
            .count(&format!(
                "SELECT COUNT(*) FROM agent_runs WHERE id = '{run}' AND ended_at = '{stamp}'
         AND closed_at IS NULL AND status = 'terminated'"
            ))
            .await,
        1
    );
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM t3_thread_settle_journal")
            .await,
        0
    );
}

#[tokio::test]
async fn a_thread_cannot_end_a_run_with_an_unfinished_launch_or_in_another_environment() {
    let fixture = ChatFixture::start_ticketed().await;
    let (run, thread) = launch_ticket(&fixture, "pending").await;
    settle(&fixture, &thread);
    let watcher = Watcher::new(fixture.host.clone());
    fixture
        .database
        .execute_unprepared(
            "UPDATE runs_launch_effects SET state = 'cleanup_pending', applied_at = NULL",
        )
        .await
        .unwrap();
    assert_eq!(watcher.reconcile_once().await.ended, 0);

    fixture
        .database
        .execute_unprepared(
            "UPDATE runs_launch_effects SET state = 'applied', applied_at = CURRENT_TIMESTAMP;
         UPDATE agent_runs SET t3_environment_id = 'other-environment'",
        )
        .await
        .unwrap();
    assert_eq!(watcher.reconcile_once().await.ended, 0);
    assert_eq!(fixture.count(&format!(
        "SELECT COUNT(*) FROM agent_runs WHERE id = '{run}' AND ended_at IS NULL AND closed_at IS NULL"
    )).await, 1);
}
