use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};

use crate::change::Change;

pub(crate) async fn after<C: ConnectionTrait>(
    database: &C,
    cursor: i64,
    preferred_bytes: i64,
) -> Result<Vec<Change>, DbErr> {
    database
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            format!(
                "WITH next AS (
                     SELECT sequence, length(CAST(row_json AS BLOB)) AS bytes
                     FROM board_sync_changes WHERE sequence > ? ORDER BY sequence LIMIT 128
                 ), budget AS (
                     SELECT sequence, SUM(bytes) OVER (ORDER BY sequence) AS used,
                            ROW_NUMBER() OVER (ORDER BY sequence) AS item
                     FROM next
                 )
                 SELECT {PROJECTION} FROM board_sync_changes
                 WHERE sequence IN (SELECT sequence FROM budget WHERE used <= ? OR item = 1)
                 ORDER BY sequence"
            ),
            [cursor.into(), preferred_bytes.into()],
        ))
        .await?
        .into_iter()
        .map(decode)
        .collect()
}

pub(crate) const PROJECTION: &str = "sequence, change_id, mac_id, physical_ms, logical,
    table_name, row_id, fields, row_json, seen_json, present, author_json";

pub(crate) fn decode(row: sea_orm::QueryResult) -> Result<Change, DbErr> {
    let fields: String = row.try_get("", "fields")?;
    let row_json: String = row.try_get("", "row_json")?;
    let seen: String = row.try_get("", "seen_json")?;
    Ok(Change {
        sequence: row.try_get("", "sequence")?,
        change_id: row.try_get("", "change_id")?,
        mac_id: row.try_get("", "mac_id")?,
        author: row
            .try_get::<Option<String>>("", "author_json")?
            .map(|author| serde_json::from_str(&author).map_err(invalid))
            .transpose()?,
        physical_ms: row.try_get("", "physical_ms")?,
        logical: row.try_get("", "logical")?,
        table_name: row.try_get("", "table_name")?,
        present: row.try_get("", "present")?,
        row_id: row.try_get("", "row_id")?,
        seen: serde_json::from_str(&seen).map_err(invalid)?,
        fields: serde_json::from_str(&fields).map_err(invalid)?,
        row: serde_json::from_str(&row_json).map_err(invalid)?,
    })
}

fn invalid(error: serde_json::Error) -> DbErr {
    DbErr::Custom(format!("invalid durable board change: {error}"))
}
