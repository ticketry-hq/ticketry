//! A transition can prepare workflow delivery while runs are already live.

use sea_orm::ConnectionTrait;
use ticketry_work_management::prepare_pending_auto_starts;

use super::{fixture, PROJECT, STATE, TASK, TYPE};

fn hyphenated(id: &str) -> String {
    uuid::Uuid::parse_str(id).unwrap().hyphenated().to_string()
}

pub(super) fn occurrence(id: &str, revision: u32) -> String {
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
async fn a_live_chat_agent_allows_the_state_move_to_prepare_its_replacement() {
    let (_directory, database, resolver) = fixture().await;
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
    assert_eq!(decisions.len(), 1);
    assert_eq!(
        decisions[0].idempotency_key,
        "10101010101010101010101010101010"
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
