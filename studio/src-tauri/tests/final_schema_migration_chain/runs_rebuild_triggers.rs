//! Triggers the startup chain attaches before Runs adoption rebuilds `agent_runs`.
//!
//! A fresh installation records the merged Django Runs leaf, so Runs adoption
//! copies `agent_runs` into a new table after the first chain pass, and must
//! keep the cleanup trigger migration 0074 attached to it. Every 0074 pass also
//! restores the trigger when it is missing, which repairs stores an earlier
//! build rebuilt without it.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};

pub async fn assert_sprint_suggestion_cleanup_survives_runs_adoption(
    database: &DatabaseConnection,
) {
    let trigger = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT tbl_name FROM sqlite_schema WHERE type = 'trigger'
             AND name = 'worktracker_sprint_suggestion_cleanup_local_source'"
                .to_owned(),
        ))
        .await
        .unwrap()
        .expect("Runs adoption kept migration 0074's agent_runs cleanup trigger");
    assert_eq!(
        trigger.try_get::<String>("", "tbl_name").unwrap(),
        "agent_runs"
    );
}
