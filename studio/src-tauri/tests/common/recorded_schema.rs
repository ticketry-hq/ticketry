//! Create a Django-owned table exactly as a first launch creates it.
//!
//! `ticketry_installation::provision` replays the checked recorded schema, and
//! every adopted installation reaches the same fingerprint, so production
//! always holds these tables. A fixture that writes only part of the schema
//! by hand replays the recorded statements for any further table a command
//! or final-schema migration touches, instead of copying the DDL. The
//! Rust-owned columns then come from the production migrations, as they do
//! in an installation.
#![allow(dead_code)]

use sea_orm::ConnectionTrait;

const RECORDED_SCHEMA: &str =
    include_str!("../../crates/execution/ticketry-installation/src/adoption/provisioning.v1.sql");

/// Create `table` and its recorded indexes from the first-launch schema.
pub async fn install_recorded_table(database: &impl ConnectionTrait, table: &str) {
    let created = format!("CREATE TABLE \"{table}\" (");
    let indexed = format!(" ON \"{table}\" (");
    let statements: Vec<&str> = RECORDED_SCHEMA
        .lines()
        .filter(|line| {
            line.starts_with(&created)
                || (line.starts_with("CREATE ")
                    && line.contains(" INDEX ")
                    && line.contains(&indexed))
        })
        .collect();
    assert!(
        statements
            .first()
            .is_some_and(|line| line.starts_with(&created)),
        "the recorded first-launch schema does not create {table}"
    );
    for statement in statements {
        database
            .execute_unprepared(statement)
            .await
            .unwrap_or_else(|error| panic!("replay the recorded {table} statement: {error}"));
    }
}
