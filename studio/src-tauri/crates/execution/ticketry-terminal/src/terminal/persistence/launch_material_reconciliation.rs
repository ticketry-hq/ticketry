//! Per-column reconcile for `terminal_launch_material`.
//!
//! Each column this build reads but an older store lacks gets its own
//! `ALTER TABLE … ADD COLUMN`, in list order. There is no early return on the
//! first column present: a store that already gained `profile` still gains
//! `host`. The definitions are the exact text of the install DDL, so a fresh
//! store and an upgraded store validate identically.

use std::collections::BTreeSet;

pub(crate) const LAUNCH_MATERIAL_RECONCILED_COLUMNS: &[(&str, &str)] = &[
    ("profile", "varchar(255) NULL"),
    ("host", "varchar(16) NOT NULL DEFAULT 'terminal'"),
];

/// The `ALTER TABLE` statements that bring an installed table up to the
/// current column set, in list order. A store without the table has nothing
/// to reconcile; it is created at the current shape. The caller runs them, so
/// raw SQL stays in the schema module the aggregate audit records.
pub(crate) fn missing_column_statements(installed: &BTreeSet<String>) -> Vec<String> {
    if installed.is_empty() {
        return Vec::new();
    }
    LAUNCH_MATERIAL_RECONCILED_COLUMNS
        .iter()
        .filter(|(column, _)| !installed.contains(*column))
        .map(|(column, definition)| {
            format!("ALTER TABLE terminal_launch_material ADD COLUMN {column} {definition};")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use sea_orm::{ConnectionTrait, Database, DatabaseConnection, DbBackend, Statement};

    use crate::terminal::persistence::schema::{columns, reconcile_launch_material_columns};

    async fn store(columns: &str) -> DatabaseConnection {
        let database = Database::connect("sqlite::memory:").await.unwrap();
        database
            .execute_unprepared(&format!(
                "CREATE TABLE terminal_launch_material (effect_id char(32) PRIMARY KEY{columns});\n\
                 INSERT INTO terminal_launch_material (effect_id) VALUES ('effect-1');"
            ))
            .await
            .unwrap();
        database
    }

    async fn names(database: &DatabaseConnection) -> Vec<String> {
        database
            .query_all_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT name FROM pragma_table_info('terminal_launch_material') ORDER BY cid"
                    .to_owned(),
            ))
            .await
            .unwrap()
            .into_iter()
            .map(|row| row.try_get::<String>("", "name").unwrap())
            .collect()
    }

    async fn host(database: &DatabaseConnection) -> String {
        database
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT host FROM terminal_launch_material".to_owned(),
            ))
            .await
            .unwrap()
            .unwrap()
            .try_get::<String>("", "host")
            .unwrap()
    }

    #[tokio::test]
    async fn launch_material_reconciliation_adds_host_to_a_store_that_has_profile() {
        let database = store(", profile varchar(255) NULL").await;
        reconcile_launch_material_columns(&database).await.unwrap();
        assert_eq!(names(&database).await, ["effect_id", "profile", "host"]);
        assert_eq!(host(&database).await, "terminal");
    }

    #[tokio::test]
    async fn launch_material_reconciliation_adds_both_columns_in_order() {
        let database = store("").await;
        reconcile_launch_material_columns(&database).await.unwrap();
        assert_eq!(names(&database).await, ["effect_id", "profile", "host"]);
        assert_eq!(host(&database).await, "terminal");
    }

    #[tokio::test]
    async fn launch_material_reconciliation_runs_nothing_on_a_current_store() {
        let database =
            store(", profile varchar(255) NULL, host varchar(16) NOT NULL DEFAULT 'terminal'")
                .await;
        let before = columns(&database, "terminal_launch_material")
            .await
            .unwrap();
        reconcile_launch_material_columns(&database).await.unwrap();
        assert_eq!(
            columns(&database, "terminal_launch_material")
                .await
                .unwrap(),
            before
        );
        let empty = Database::connect("sqlite::memory:").await.unwrap();
        reconcile_launch_material_columns(&empty).await.unwrap();
        assert!(columns(&empty, "terminal_launch_material")
            .await
            .unwrap()
            .is_empty());
    }
}
