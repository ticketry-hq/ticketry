//! A person's transition leaves a live chat agent alone, as it does a live
//! terminal session; after Stop, with the chat cleanup still pending, the
//! transition is not skipped and replacement takes the cleanup up.

use sea_orm::ConnectionTrait;
use ticketry_work_management::prepare_pending_auto_starts;

use super::{fixture, PROJECT, STATE, TASK, TYPE};

fn hyphenated(id: &str) -> String {
    uuid::Uuid::parse_str(id).unwrap().hyphenated().to_string()
}

fn occurrence(id: &str, revision: u32) -> String {
    format!(
        "INSERT INTO worktracker_transitionoccurrence (
            occurrence_id, version, issue_id, project_id, issue_type_id,
            from_state_id, to_state_id, from_group, to_group,
            work_item_revision, workflow_revision, destination_auto_start, handoff, origin
        ) VALUES ('{id}', 1, '{TASK}', '{PROJECT}', '{TYPE}',
                  '{STATE}', '{STATE}', 'started', 'started', {revision}, 17, 1, 0, 'human');"
    )
}

#[tokio::test]
async fn a_live_chat_agent_skips_a_persons_transition_until_it_is_stopped() {
    let (_directory, database, resolver) = fixture().await;
    // The chat run recorded the hyphenated id; a terminal run's row on the
    // same Work Item is not a second live agent.
    database
        .execute_unprepared(&format!(
            "INSERT INTO agent_runs (id, scope, issue_id, host) VALUES
                ('chat-run', 'task', '{}', 't3_thread'),
                ('terminal-run', 'task', '{TASK}', 'terminal');
             {}",
            hyphenated(TASK),
            occurrence("10101010101010101010101010101010", 1),
        ))
        .await
        .unwrap();

    let decisions = prepare_pending_auto_starts(&database, &resolver, 10)
        .await
        .unwrap();
    assert!(decisions.is_empty());
    let skipped = database
        .query_one_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            "SELECT status, error_details FROM automation_attempts \
             WHERE transition_id = '10101010101010101010101010101010'"
                .to_owned(),
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(skipped.try_get::<String>("", "status").unwrap(), "skipped");
    assert!(skipped
        .try_get::<String>("", "error_details")
        .unwrap()
        .contains("live_agent_present"));

    // Stop records the end; the T3 cleanup may still be pending.
    database
        .execute_unprepared(&format!(
            "UPDATE agent_runs SET ended_at = CURRENT_TIMESTAMP WHERE id = 'chat-run';
             {}",
            occurrence("20202020202020202020202020202020", 2),
        ))
        .await
        .unwrap();
    let decisions = prepare_pending_auto_starts(&database, &resolver, 10)
        .await
        .unwrap();
    assert_eq!(decisions.len(), 1);
    assert_eq!(
        decisions[0].idempotency_key,
        "20202020202020202020202020202020"
    );
}

#[tokio::test]
async fn a_terminal_runs_row_alone_does_not_skip_the_transition() {
    let (_directory, database, resolver) = fixture().await;
    database
        .execute_unprepared(&format!(
            "INSERT INTO agent_runs (id, scope, issue_id, host) VALUES
                ('terminal-run', 'task', '{TASK}', 'terminal');
             {}",
            occurrence("30303030303030303030303030303030", 1),
        ))
        .await
        .unwrap();
    let decisions = prepare_pending_auto_starts(&database, &resolver, 10)
        .await
        .unwrap();
    assert_eq!(decisions.len(), 1);
}
