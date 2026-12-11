//! A migrated store that lost migration 0074's cleanup trigger gets it back.
//!
//! An earlier Story build rebuilt `agent_runs` during Runs adoption without its
//! triggers. By then 0074 had removed the suggestion's foreign key, so the
//! trigger has to be restored on the next startup pass, not only at the rebuild.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};
use ticketry_installation::install_final_schema_migrations;

#[path = "../../../../tests/final_schema_migration_chain/support.rs"]
mod support;
#[path = "../../../../tests/final_schema_migration_chain/runs_rebuild_triggers.rs"]
mod runs_rebuild_triggers;

const PROJECT: &str = "00000000000000000000000000001001";
const TASK: &str = "00000000000000000000000000001006";

async fn suggestions(database: &DatabaseConnection) -> i64 {
    database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT COUNT(*) AS count FROM worktracker_sprint_suggestion".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<i64>("", "count")
        .unwrap()
}

#[tokio::test]
async fn a_dropped_cleanup_trigger_is_restored_and_removes_a_deleted_runs_suggestions() {
    let (_directory, database) = support::fixture().await;
    install_final_schema_migrations(&database).await.unwrap();
    runs_rebuild_triggers::assert_sprint_suggestion_cleanup_survives_runs_adoption(&database)
        .await;

    database
        .execute_unprepared("DROP TRIGGER worktracker_sprint_suggestion_cleanup_local_source")
        .await
        .unwrap();
    install_final_schema_migrations(&database)
        .await
        .expect("rerun installation on the migrated store");
    runs_rebuild_triggers::assert_sprint_suggestion_cleanup_survives_runs_adoption(&database)
        .await;

    database
        .execute_unprepared(&format!(
            "INSERT INTO agent_runs (id, issue_id, status, started_at, scope)
                VALUES ('local-run', '{TASK}', 'completed', '2026-12-01', 'task');
             INSERT INTO worktracker_sprint (id, project_id, name, status, created_at, updated_at)
                VALUES ('sprint', '{PROJECT}', 'Sprint', 'planned', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);
             INSERT INTO worktracker_sprint_goal (id, sprint_id, position, text, created_at, updated_at)
                VALUES ('goal', 'sprint', 0, 'Ship', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);
             INSERT INTO worktracker_sprint_suggestion
                (id, sprint_id, goal_id, issue_id, reason, status, run_id, created_at)
             VALUES
                ('local', 'sprint', 'goal', '{TASK}', 'Local', 'waiting', 'local-run', CURRENT_TIMESTAMP),
                ('remote', 'sprint', 'goal', '{TASK}', 'Remote', 'waiting', 'other-mac-run', CURRENT_TIMESTAMP);"
        ))
        .await
        .unwrap();
    assert_eq!(suggestions(&database).await, 2);

    database
        .execute_unprepared("DELETE FROM agent_runs WHERE id = 'local-run'")
        .await
        .unwrap();
    assert_eq!(
        suggestions(&database).await,
        1,
        "deleting the local source run removes only its suggestion"
    );
}
