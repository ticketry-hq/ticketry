//! Preserve local numeric identifiers while assigning a board identity to
//! mutable relations that need to keep the same record across edits.

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};
use serde_json::Value;

const SLOTS: [(&str, &[&str]); 2] = [
    (
        "worktracker_issuetypetransition",
        &["issue_type_id", "from_state_id", "to_state_id"],
    ),
    ("worktracker_launchbinding", &["issue_type_id", "state_id"]),
];

pub(crate) fn slot_columns(table: &str) -> Option<&'static [&'static str]> {
    SLOTS
        .iter()
        .find(|(name, _)| *name == table)
        .map(|(_, fields)| *fields)
}

pub(crate) fn capture_key(table: &str) -> Option<String> {
    slot_columns(table).map(|fields| {
        let parts = fields
            .iter()
            .map(|key| format!("NEW.{key}"))
            .collect::<Vec<_>>();
        format!("printf('%s', json_array({}))", parts.join(", "))
    })
}

pub(crate) async fn install(database: &impl ConnectionTrait) -> Result<(), DbErr> {
    let mut ready = 0;
    for (table, columns) in SLOTS {
        let exists = database
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?",
                [table.into()],
            ))
            .await?
            .is_some();
        if !exists {
            continue;
        }
        ready += 1;
        let field = database
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name = 'board_sync_id'"),
            ))
            .await?;
        if field.is_none() {
            database
                .execute_unprepared(&format!(
                    "ALTER TABLE \"{table}\" ADD COLUMN board_sync_id TEXT;
                 CREATE UNIQUE INDEX board_sync_{table}_id ON \"{table}\"(board_sync_id);"
                ))
                .await?;
        }
        // The older capture trigger chose random identities for new rows.
        // Remove it before converting identities in the model and log.
        let slot = format!("json_array({})", columns.join(", "));
        database
            .execute_unprepared(&format!(
                "DROP TRIGGER IF EXISTS board_sync_{table}_IDENTITY;
                 DROP TRIGGER IF EXISTS board_sync_{table}_UPDATE;
                 UPDATE \"{table}\" SET board_sync_id = {slot}
                 WHERE board_sync_id IS NOT {slot};"
            ))
            .await?;
    }
    if ready == SLOTS.len() {
        database
            .execute_unprepared(
                "CREATE TABLE IF NOT EXISTS board_sync_relation_identity_schema (
                 singleton INTEGER PRIMARY KEY CHECK(singleton = 1)
             );
             INSERT OR IGNORE INTO board_sync_relation_identity_schema(singleton) VALUES (1);",
            )
            .await?;
    }
    Ok(())
}

pub(crate) async fn upgrade_prompt_changes(database: &impl ConnectionTrait) -> Result<(), DbErr> {
    for row in database.query_all_raw(Statement::from_string(
        DbBackend::Sqlite,
        "SELECT sequence, row_id, row_json FROM board_sync_changes WHERE table_name = 'worktracker_launchbinding'",
    )).await? {
        let sequence: i64 = row.try_get("", "sequence")?;
        let legacy: String = row.try_get("", "row_id")?;
        let snapshot: String = row.try_get("", "row_json")?;
        let mut snapshot: Value = serde_json::from_str(&snapshot).map_err(|error| DbErr::Custom(error.to_string()))?;
        let issue_type = snapshot["issue_type_id"].as_str().ok_or_else(|| DbErr::Custom("legacy prompt is missing its issue type".into()))?;
        let state = snapshot["state_id"].as_str().ok_or_else(|| DbErr::Custom("legacy prompt is missing its state".into()))?;
        let key = serde_json::json!([issue_type, state]).to_string();
        // These fields were outside the V2 capture projection. They have no
        // stamp in this historical change and leave an existing peer row alone.
        snapshot["board_sync_id"] = serde_json::json!(key);
        snapshot["auto_start"] = serde_json::json!(0);
        snapshot["subtree_run_enabled"] = serde_json::json!(0);
        snapshot["required_skills"] = serde_json::json!("[]");
        snapshot["stage_skills"] = serde_json::json!("[]");
        snapshot["model_id"] = Value::Null;
        snapshot["reasoning_id"] = Value::Null;
        snapshot["pipeline"] = Value::Null;
        database.execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE board_sync_changes SET row_id = ?, row_json = ? WHERE sequence = ?",
            [key.clone().into(), snapshot.to_string().into(), sequence.into()],
        )).await?;
        database.execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE board_sync_field_stamps SET row_id = ? WHERE table_name = 'worktracker_launchbinding' AND row_id = ?",
            [key.into(), legacy.into()],
        )).await?;
    }
    Ok(())
}

pub(crate) async fn rekey_changes(database: &impl ConnectionTrait) -> Result<(), DbErr> {
    for (table, columns) in SLOTS {
        let values = columns
            .iter()
            .map(|column| format!("json_extract(row_json, '$.{column}')"))
            .collect::<Vec<_>>();
        let slot = format!("printf('%s', json_array({}))", values.join(", "));
        let migrated = database
            .execute_unprepared(&format!(
                "UPDATE board_sync_changes
             SET row_id = {slot}, row_json = json_set(row_json, '$.board_sync_id', {slot})
             WHERE table_name = '{table}'
               AND (row_id IS NOT {slot} OR json_type(row_json, '$.board_sync_id') IS NOT 'text')"
            ))
            .await?;
        if migrated.rows_affected() == 0 {
            continue;
        }
        database.execute_unprepared(&format!(
            "DELETE FROM board_sync_field_stamps WHERE table_name = '{table}';
             INSERT INTO board_sync_field_stamps (table_name, row_id, field, physical_ms, logical, mac_id)
             SELECT table_name, row_id, field, physical_ms, logical, mac_id FROM (
                 SELECT table_name, row_id, value AS field, physical_ms, logical, mac_id,
                     ROW_NUMBER() OVER (PARTITION BY row_id, value ORDER BY physical_ms DESC, logical DESC, mac_id DESC) AS newest
                 FROM board_sync_changes, json_each(fields)
                 WHERE table_name = '{table}'
             ) WHERE newest = 1;"
        )).await?;
    }
    Ok(())
}
