//! The `agent_run` entity must default every column the store defaults, so a
//! table built from the entity (`Schema::create_table_from_entity`, used by
//! many fixtures) accepts the same inserts the real store accepts.

use std::collections::BTreeMap;

use sea_orm::{ConnectionTrait, Database, DatabaseConnection, DbBackend, Schema, Statement};
use ticketry_entities::agent_run;

/// Column name -> (NOT NULL, has a default).
async fn column_shapes(database: &DatabaseConnection, table: &str) -> BTreeMap<String, (bool, bool)> {
    database
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            format!("PRAGMA table_info({table})"),
        ))
        .await
        .unwrap()
        .into_iter()
        .map(|row| {
            let name: String = row.try_get("", "name").unwrap();
            let not_null: i32 = row.try_get("", "notnull").unwrap();
            let default: Option<String> = row.try_get("", "dflt_value").unwrap();
            (name, (not_null == 1, default.is_some()))
        })
        .collect()
}

#[tokio::test]
async fn the_entity_defaults_every_column_the_store_defaults() {
    let database = Database::connect("sqlite::memory:").await.unwrap();
    database.execute_unprepared(super::AGENT_RUN_SCHEMA).await.unwrap();
    database
        .execute(&Schema::new(DbBackend::Sqlite).create_table_from_entity(agent_run::Entity))
        .await
        .unwrap();
    let store = column_shapes(&database, "agent_runs__rust").await;
    let entity = column_shapes(&database, "agent_runs").await;

    let undefaulted: Vec<&String> = store
        .iter()
        .filter(|(_, (not_null, defaulted))| *not_null && *defaulted)
        .filter_map(|(name, _)| match entity.get(name) {
            Some((true, false)) => Some(name),
            _ => None,
        })
        .collect();
    assert!(
        undefaulted.is_empty(),
        "agent_run entity lacks the store's NOT NULL default for {undefaulted:?}"
    );
}

#[tokio::test]
async fn an_entity_built_table_accepts_a_run_that_leaves_store_defaults_unset() {
    let database = Database::connect("sqlite::memory:").await.unwrap();
    database
        .execute_unprepared(
            "CREATE TABLE worktracker_issue (id TEXT PRIMARY KEY);
             INSERT INTO worktracker_issue VALUES ('task');",
        )
        .await
        .unwrap();
    database
        .execute(&Schema::new(DbBackend::Sqlite).create_table_from_entity(agent_run::Entity))
        .await
        .unwrap();
    database
        .execute_unprepared(
            "INSERT INTO agent_runs (id, issue_id, status, started_at, scope)
             VALUES ('run', 'task', 'running', '2026-12-11T00:00:00Z', 'exec')",
        )
        .await
        .unwrap();
    let row = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT workflow_chat, launch_unattended, host FROM agent_runs".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap();
    assert!(!row.try_get::<bool>("", "workflow_chat").unwrap());
    assert!(!row.try_get::<bool>("", "launch_unattended").unwrap());
    assert_eq!(row.try_get::<String>("", "host").unwrap(), "terminal");
}
