//! A T3-ended ticket agent does not create a new automation decision.

use super::{count, ConnectionTrait, Moves, BUILD, CHAT_RUN, PROJECT, TASK};
use ticketry_runs::end_live_chat_for_settlement;

#[tokio::test]
async fn t3_settlement_does_not_relaunch_a_ticket_in_an_auto_start_stage() {
    let moves = Moves::with_chat(false).await;
    ticketry_agent_execution::ensure_adopted(moves.directory.path())
        .await
        .unwrap();
    moves.host.answer([Ok(ticketry_launch::Delivery::Sent)]);
    moves.move_to(BUILD).await;
    moves.pass().await;
    assert!(moves.attempt_continued().await);
    assert_eq!(moves.sent().len(), 1);
    let ticket_runs = format!("SELECT COUNT(*) AS count FROM agent_runs WHERE issue_id = '{TASK}'");
    let runs_before = count(&moves.database, &ticket_runs).await;

    moves
        .database
        .execute_unprepared(&format!(
            "UPDATE agent_runs SET t3_environment_id = 't3-env' WHERE id = '{CHAT_RUN}';
         INSERT INTO runs_launch_effects
            (effect_id, agent_run_id, request_id, project_id, issue_id, scope, provider,
             target_kind, target_id, host, state, applied_at)
         VALUES ('close-effect', '{CHAT_RUN}', 'close-request', '{PROJECT}', '{TASK}', 'task',
                 'codex', 'module', '{TASK}', 't3_thread', 'applied', CURRENT_TIMESTAMP);",
        ))
        .await
        .unwrap();
    assert!(end_live_chat_for_settlement(
        &moves.database,
        CHAT_RUN,
        "t3-env",
        "thread-1",
        Some("2026-12-09T20:20:00Z"),
    )
    .await
    .unwrap());

    let events = moves.reconciliation.reconcile_agent_run(CHAT_RUN).await;
    assert!(
        events.diagnostics.is_empty() && events.roots.is_empty(),
        "{events:?}"
    );
    for _ in 0..2 {
        let report = moves.reconciliation.reconcile_automation(128).await;
        assert!(report.automation_failures.is_empty(), "{report:?}");
        assert_eq!(report.automation_decisions, 0);
    }
    assert!(moves.host.started().is_empty());
    assert_eq!(moves.sent().len(), 1);
    assert_eq!(count(&moves.database, &ticket_runs).await, runs_before);
    assert_eq!(count(
        &moves.database,
        &format!("SELECT COUNT(*) AS count FROM worktracker_issue WHERE id = '{TASK}' AND state_id = '{BUILD}'"),
    ).await, 1);
    assert!(moves.attempt_continued().await);
}
