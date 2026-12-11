//! Adopt existing ticket numbers without renumbering a WorkItem.

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, DbErr, Statement,
    TransactionTrait,
};

pub const MIGRATION_ID: &str = "20261210-0072-exact-ticket-numbers";

/// Encode a legacy number as `TicketNumber` persists it: the decimal digits,
/// leading zeros trimmed, prefixed by their ten-digit length. Only integers
/// and bare-digit text are legacy; any other value, including text a
/// `TicketNumber` writer stored before this step ran, is kept unchanged.
const ENCODE_LEGACY_NUMBERS: &str = "
    UPDATE worktracker_issue SET sequence_id = CASE
        WHEN typeof(sequence_id_legacy) = 'integer' AND sequence_id_legacy >= 0
            THEN printf('%010d:%d', length(CAST(sequence_id_legacy AS TEXT)), sequence_id_legacy)
        WHEN typeof(sequence_id_legacy) = 'text' AND sequence_id_legacy <> ''
             AND sequence_id_legacy NOT GLOB '*[^0-9]*'
            THEN printf('%010d:%s',
                length(coalesce(nullif(ltrim(sequence_id_legacy, '0'), ''), '0')),
                coalesce(nullif(ltrim(sequence_id_legacy, '0'), ''), '0'))
        ELSE sequence_id_legacy
    END;";

pub async fn install(database: &DatabaseConnection) -> Result<(), DbErr> {
    let transaction = database.begin().await?;
    let column = transaction
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT type FROM pragma_table_info('worktracker_issue') WHERE name = 'sequence_id'"
                .to_owned(),
        ))
        .await?;
    if let Some(column) = column {
        if !column
            .try_get::<String>("", "type")?
            .eq_ignore_ascii_case("text")
        {
            convert_legacy_column(&transaction).await?;
        }
    }
    if transaction
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='worktracker_issue'"
                .to_owned(),
        ))
        .await?
        .is_some()
    {
        transaction
            .execute_unprepared(
                "CREATE TRIGGER IF NOT EXISTS board_ticket_number_immutable
               BEFORE UPDATE OF sequence_id ON worktracker_issue
               WHEN NEW.sequence_id != OLD.sequence_id
               BEGIN SELECT RAISE(ABORT, 'an issued ticket number is immutable'); END;",
            )
            .await?;
    }
    crate::work_management::number_reserves::install(&transaction).await?;
    transaction.commit().await
}

/// Replace the legacy column with a TEXT one. SQLite refuses to drop a column
/// a trigger or view still names, and the rename would point them at the
/// legacy column, so they are set aside and restored with their original SQL.
async fn convert_legacy_column(transaction: &DatabaseTransaction) -> Result<(), DbErr> {
    let dependents = transaction
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT type, name, sql FROM sqlite_schema
             WHERE type IN ('trigger', 'view') AND sql LIKE '%sequence_id%'
             ORDER BY rowid"
                .to_owned(),
        ))
        .await?
        .into_iter()
        .map(|row| {
            Ok((
                row.try_get::<String>("", "type")?,
                row.try_get::<String>("", "name")?,
                row.try_get::<String>("", "sql")?,
            ))
        })
        .collect::<Result<Vec<_>, DbErr>>()?;
    for (kind, name, _) in dependents.iter().rev() {
        transaction
            .execute_unprepared(&format!(
                "DROP {} IF EXISTS \"{}\"",
                kind.to_uppercase(),
                name.replace('"', "\"\"")
            ))
            .await?;
    }
    transaction
        .execute_unprepared(
            "DROP INDEX IF EXISTS worktracker_issue_project_id_sequence_id_55f38730_uniq;
             ALTER TABLE worktracker_issue RENAME COLUMN sequence_id TO sequence_id_legacy;
             ALTER TABLE worktracker_issue ADD COLUMN sequence_id TEXT NOT NULL DEFAULT '0000000001:0';",
        )
        .await?;
    transaction
        .execute_unprepared(ENCODE_LEGACY_NUMBERS)
        .await?;
    transaction
        .execute_unprepared(
            "ALTER TABLE worktracker_issue DROP COLUMN sequence_id_legacy;
             CREATE UNIQUE INDEX worktracker_issue_project_id_sequence_id_55f38730_uniq
               ON worktracker_issue(project_id, sequence_id);",
        )
        .await?;
    for (_, _, sql) in &dependents {
        transaction.execute_unprepared(sql).await?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "ticket_number_migration_tests.rs"]
mod tests;
