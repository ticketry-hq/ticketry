use sea_orm::{
    ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, DbErr, Statement,
    TransactionTrait,
};

/// Install opt-in replication metadata on this backend. Existing identity is
/// never silently replaced, including when a process restarts.
pub async fn install(database: &DatabaseConnection, mac_id: &str) -> Result<(), DbErr> {
    let transaction = database.begin().await?;
    install_in(&transaction, mac_id).await?;
    transaction.commit().await
}

/// Install capture in the transaction that assigned the board's identity and
/// number authority. Used when a previously independent board starts sharing.
pub async fn install_in(transaction: &DatabaseTransaction, mac_id: &str) -> Result<(), DbErr> {
    crate::number_authority::require(transaction, mac_id).await?;
    initialize_clock_in(transaction, mac_id).await?;
    crate::identity::install(transaction).await?;
    crate::identity::rekey_changes(transaction).await?;
    crate::apply::discard_legacy_stamps(transaction).await?;
    crate::capture::install(transaction).await
}

/// Refresh established capture only after the entire startup migration chain.
pub async fn refresh_after_migrations(database: &DatabaseConnection) -> Result<(), DbErr> {
    let installed = database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_schema WHERE type = 'trigger'
             AND name = 'board_sync_worktracker_issue_INSERT'",
        ))
        .await?
        .is_some();
    if !installed {
        return Ok(());
    }
    let mac = ticketry_settings::local_board_mac_id(database)
        .await?
        .ok_or_else(|| DbErr::Custom("installed board capture requires a Board Mac".into()))?;
    install(database, &mac).await
}

/// Initialize the backend clock without turning on change capture.
pub async fn initialize_clock(database: &DatabaseConnection, mac_id: &str) -> Result<(), DbErr> {
    let transaction = database.begin().await?;
    initialize_clock_in(&transaction, mac_id).await?;
    transaction.commit().await
}

pub(crate) async fn initialize_clock_in(
    transaction: &DatabaseTransaction,
    mac_id: &str,
) -> Result<(), DbErr> {
    ticketry_settings::initialize_board_mac_identity(transaction, mac_id).await?;
    transaction
        .execute_unprepared(
            "CREATE TABLE IF NOT EXISTS board_sync_changes (
            sequence INTEGER PRIMARY KEY AUTOINCREMENT,
            change_id TEXT NOT NULL UNIQUE,
            mac_id TEXT NOT NULL,
            physical_ms INTEGER NOT NULL,
            logical INTEGER NOT NULL,
            table_name TEXT NOT NULL,
            row_id TEXT NOT NULL,
            fields TEXT NOT NULL CHECK(json_valid(fields)),
            row_json TEXT NOT NULL CHECK(json_valid(row_json)),
            seen_json TEXT NOT NULL CHECK(json_valid(seen_json)),
            present INTEGER NOT NULL DEFAULT 1 CHECK (present IN (0, 1)),
            author_json TEXT CHECK (author_json IS NULL OR json_valid(author_json))
        );
        CREATE TABLE IF NOT EXISTS board_sync_frontier (
            mac_id TEXT PRIMARY KEY,
            physical_ms INTEGER NOT NULL,
            logical INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS board_sync_peers (
            peer_id TEXT PRIMARY KEY,
            received_through INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS board_sync_field_stamps (
            table_name TEXT NOT NULL,
            row_id TEXT NOT NULL,
            field TEXT NOT NULL,
            physical_ms INTEGER NOT NULL,
            logical INTEGER NOT NULL,
            mac_id TEXT NOT NULL,
            PRIMARY KEY(table_name, row_id, field)
        );",
        )
        .await?;
    crate::acknowledgement::install(transaction).await?;
    crate::join_pin::install(transaction).await?;
    crate::join_enrollment::install(transaction).await?;
    upgrade_tracer(transaction).await?;
    crate::journal_retention::install(transaction).await?;
    let legacy_slots = transaction
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_schema WHERE type = 'trigger'
         AND name = 'board_sync_worktracker_launchbinding_IDENTITY'
         AND sql LIKE '%randomblob%'"
                .to_owned(),
        ))
        .await?
        .is_some();
    if legacy_slots {
        crate::identity::install(transaction).await?;
        crate::identity::rekey_changes(transaction).await?;
        crate::capture::install(transaction).await?;
    }
    transaction
        .execute_unprepared(
            "CREATE INDEX IF NOT EXISTS board_sync_changes_row_stamp
         ON board_sync_changes(table_name, row_id, physical_ms, logical, mac_id)",
        )
        .await?;
    Ok(())
}

async fn upgrade_tracer(database: &impl ConnectionTrait) -> Result<(), DbErr> {
    let columns = database
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT name FROM pragma_table_info('board_sync_changes')",
        ))
        .await?
        .into_iter()
        .map(|row| row.try_get::<String>("", "name"))
        .collect::<Result<Vec<_>, _>>()?;
    let need_presence = !columns.iter().any(|name| name == "present");
    let need_author = !columns.iter().any(|name| name == "author_json");
    if !need_presence && !need_author {
        return Ok(());
    }

    let had_capture = database.query_one_raw(Statement::from_string(
        DbBackend::Sqlite,
        "SELECT 1 FROM sqlite_schema WHERE type = 'trigger' AND name GLOB 'board_sync_*' LIMIT 1",
    )).await?.is_some();

    if need_presence {
        if !columns.iter().any(|name| name == "table_name") {
            upgrade_v1(database).await?;
        }
        database.execute_unprepared(
            "ALTER TABLE board_sync_changes ADD COLUMN present INTEGER NOT NULL DEFAULT 1 CHECK (present IN (0, 1))"
        ).await?;
        crate::identity::install(database).await?;
        crate::identity::upgrade_prompt_changes(database).await?;
    }
    if need_author {
        database.execute_unprepared(
            "ALTER TABLE board_sync_changes ADD COLUMN author_json TEXT CHECK (author_json IS NULL OR json_valid(author_json))"
        ).await?;
        database.execute_unprepared(
            "UPDATE board_sync_changes
             SET row_json = json_set(row_json, '$.winning_mac_name', NULL, '$.replaced_mac_name', NULL)
             WHERE table_name = 'worktracker_ticket_history'
               AND json_type(row_json, '$.winning_mac_name') IS NULL"
        ).await?;
    }
    if had_capture {
        crate::capture::install(database).await?;
    }
    Ok(())
}

async fn upgrade_v1(database: &impl ConnectionTrait) -> Result<(), DbErr> {
    database.execute_unprepared(
        "DROP TRIGGER IF EXISTS board_sync_issue_INSERT;
         DROP TRIGGER IF EXISTS board_sync_issue_UPDATE;
         ALTER TABLE board_sync_changes ADD COLUMN table_name TEXT NOT NULL DEFAULT 'worktracker_issue';
         ALTER TABLE board_sync_changes ADD COLUMN seen_json TEXT NOT NULL DEFAULT '{}' CHECK(json_valid(seen_json));
         INSERT INTO board_sync_frontier(mac_id, physical_ms, logical)
         SELECT mac_id, physical_ms, logical FROM (
             SELECT mac_id, physical_ms, logical,
                    ROW_NUMBER() OVER (PARTITION BY mac_id ORDER BY physical_ms DESC, logical DESC) AS latest
             FROM board_sync_changes
         ) WHERE latest = 1;
         ALTER TABLE board_sync_field_stamps RENAME TO board_sync_field_stamps_v1;
         CREATE TABLE board_sync_field_stamps (
             table_name TEXT NOT NULL,
             row_id TEXT NOT NULL,
             field TEXT NOT NULL,
             physical_ms INTEGER NOT NULL,
             logical INTEGER NOT NULL,
             mac_id TEXT NOT NULL,
             PRIMARY KEY(table_name, row_id, field)
         );
         INSERT INTO board_sync_field_stamps
         SELECT 'worktracker_issue', row_id, field, physical_ms, logical, mac_id
         FROM board_sync_field_stamps_v1;
         DROP TABLE board_sync_field_stamps_v1;",
    ).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::initialize_clock;
    use sea_orm::{ConnectionTrait, Database, DbBackend, Statement};

    #[tokio::test]
    async fn tracer_history_upgrades_to_table_keyed_stamps_and_retains_the_frontier() {
        let database = Database::connect("sqlite::memory:").await.unwrap();
        database
            .execute_unprepared(
                "CREATE TABLE board_sync_changes (
                    sequence INTEGER PRIMARY KEY AUTOINCREMENT, change_id TEXT NOT NULL UNIQUE,
                    mac_id TEXT NOT NULL, physical_ms INTEGER NOT NULL, logical INTEGER NOT NULL,
                    row_id TEXT NOT NULL, fields TEXT NOT NULL, row_json TEXT NOT NULL
                 );
                 CREATE TABLE board_sync_field_stamps (
                    row_id TEXT NOT NULL, field TEXT NOT NULL, physical_ms INTEGER NOT NULL,
                    logical INTEGER NOT NULL, mac_id TEXT NOT NULL, PRIMARY KEY(row_id, field)
                 );
                 INSERT INTO board_sync_changes(change_id, mac_id, physical_ms, logical, row_id, fields, row_json)
                 VALUES ('first','remote',7,2,'issue','[\"name\"]','{}'), ('last','remote',7,3,'issue','[\"name\"]','{}');
                 INSERT INTO board_sync_field_stamps VALUES ('issue','name',7,3,'remote');",
            )
            .await
            .unwrap();

        initialize_clock(&database, "local").await.unwrap();
        initialize_clock(&database, "local").await.unwrap();
        let row = database
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT c.table_name, c.seen_json, s.logical, f.logical AS observed
                 FROM board_sync_changes c
                 JOIN board_sync_field_stamps s USING(table_name, row_id)
                 JOIN board_sync_frontier f ON f.mac_id = s.mac_id
                 WHERE c.change_id = 'last'",
            ))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            row.try_get::<String>("", "table_name").unwrap(),
            "worktracker_issue"
        );
        assert_eq!(row.try_get::<String>("", "seen_json").unwrap(), "{}");
        assert_eq!(row.try_get::<i64>("", "logical").unwrap(), 3);
        assert_eq!(row.try_get::<i64>("", "observed").unwrap(), 3);
    }
}
