use sea_orm::{ConnectionTrait, DbBackend, DbErr, QueryResult, Statement, Value};

pub(super) const RESERVE: i32 = 200;

pub(crate) async fn install(db: &impl ConnectionTrait) -> Result<(), DbErr> {
    db.execute_unprepared(
        "CREATE TABLE IF NOT EXISTS board_number_local(
            singleton INTEGER PRIMARY KEY CHECK(singleton=1), mac_id TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS board_number_remainders(
            project_id TEXT PRIMARY KEY, owner_mac TEXT NOT NULL, next_number INTEGER NOT NULL
              CHECK(next_number BETWEEN 1 AND 100000));
         CREATE TABLE IF NOT EXISTS board_number_ranges(
            project_id TEXT NOT NULL, first_number INTEGER NOT NULL, last_number INTEGER NOT NULL,
            owner_mac TEXT NOT NULL, next_number INTEGER NOT NULL,
            PRIMARY KEY(project_id, first_number),
            CHECK(first_number BETWEEN 1 AND 99999 AND last_number BETWEEN first_number AND 99999),
            CHECK(next_number BETWEEN first_number AND last_number + 1));
         CREATE TABLE IF NOT EXISTS board_number_bands(
            owner_mac TEXT PRIMARY KEY, first_number TEXT NOT NULL, step TEXT NOT NULL, high_water TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS board_number_overflow_cursors(
            project_id TEXT PRIMARY KEY, next_number TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS board_number_grants(
            grant_id TEXT PRIMARY KEY, payload TEXT NOT NULL CHECK(json_valid(payload)),
            join_backup TEXT);",
    )
    .await?;
    if !has_join_backup_column(db).await? {
        db.execute_unprepared("ALTER TABLE board_number_grants ADD COLUMN join_backup TEXT")
            .await?;
    }
    Ok(())
}

/// Whether grants can carry a join receipt. Standalone and pre-Board stores
/// may lack the grant table, or a grant table from before the receipt.
pub(super) async fn has_join_backup_column(db: &impl ConnectionTrait) -> Result<bool, DbErr> {
    Ok(row(
        db,
        "SELECT 1 FROM pragma_table_info('board_number_grants') WHERE name = 'join_backup'",
        [],
    )
    .await?
    .is_some())
}

pub(super) fn invalid(kind: &str) -> DbErr {
    DbErr::Custom(format!("Invalid board number {kind}"))
}

pub(super) async fn exec(
    db: &impl ConnectionTrait,
    sql: &str,
    values: impl IntoIterator<Item = Value>,
) -> Result<(), DbErr> {
    db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        sql,
        values,
    ))
    .await?;
    Ok(())
}

pub(super) async fn row(
    db: &impl ConnectionTrait,
    sql: &str,
    values: impl IntoIterator<Item = Value>,
) -> Result<Option<QueryResult>, DbErr> {
    db.query_one_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        sql,
        values,
    ))
    .await
}

pub(super) async fn local_mac(db: &impl ConnectionTrait) -> Result<Option<String>, DbErr> {
    // Bare command fixtures and databases predating adoption retain the
    // legacy allocator until the number schema explicitly enables sharing.
    if row(
        db,
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='board_number_local'",
        [],
    )
    .await?
    .is_none()
    {
        return Ok(None);
    }
    row(
        db,
        "SELECT mac_id FROM board_number_local WHERE singleton=1",
        [],
    )
    .await?
    .map(|result| result.try_get("", "mac_id"))
    .transpose()
}

/// Clock metadata alone is installed before a board joins. The capture
/// trigger distinguishes a board that could have issued numbers to a peer.
pub(super) async fn capture_mac(db: &impl ConnectionTrait) -> Result<Option<String>, DbErr> {
    if row(
        db,
        "SELECT 1 FROM sqlite_schema WHERE type='trigger'
         AND name IN ('board_sync_worktracker_issue_INSERT', 'board_sync_issue_INSERT')",
        [],
    )
    .await?
    .is_none()
    {
        return Ok(None);
    }
    let mac = ticketry_settings::local_board_mac_id(db)
        .await?
        .ok_or_else(|| invalid("capture identity"))?;
    Ok(Some(mac))
}

pub(super) async fn set_local_mac(db: &impl ConnectionTrait, mac: &str) -> Result<(), DbErr> {
    match local_mac(db).await? {
        Some(current) if current != mac => Err(invalid("local identity")),
        Some(_) => Ok(()),
        None => {
            exec(
                db,
                "INSERT INTO board_number_local(singleton, mac_id) VALUES (1, ?)",
                [mac.into()],
            )
            .await
        }
    }
}
