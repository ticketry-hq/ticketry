//! Marks the complete row set of an existing integer-order command. Capture
//! gives those row positions one stamp and includes unchanged positions.

use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, DbErr, Statement};

use crate::clock::WALL_MILLIS;

/// An integer order that an existing command rewrites as a complete list.
#[derive(Clone, Copy)]
pub enum IntegerOrder {
    States,
    IssueTypes,
    SprintGoals,
}

pub(crate) fn position_column(table: &str) -> Option<&'static str> {
    match table {
        "worktracker_state" | "worktracker_issuetype" => Some("sort_order"),
        "worktracker_sprint_goal" => Some("position"),
        _ => None,
    }
}

/// Stamp the next full set of position writes in the current command transaction.
/// Sharing is opt-in; an unshared backend has no order capture table.
pub async fn stage_integer_order(
    transaction: &DatabaseTransaction,
    order: IntegerOrder,
    rows: usize,
) -> Result<(), DbErr> {
    if rows == 0
        || transaction
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT 1 FROM sqlite_schema WHERE name = 'board_sync_order_group'".to_owned(),
            ))
            .await?
            .is_none()
    {
        return Ok(());
    }
    // Leave keeps the schema and local board. Its capture triggers no longer
    // consume order groups, so never stage one for a departed Mac.
    let Some(mac) = ticketry_settings::local_board_mac_id(transaction).await? else {
        return Ok(());
    };
    if ticketry_settings::has_departed(transaction, &mac).await? {
        return Ok(());
    }
    let table = match order {
        IntegerOrder::States => "worktracker_state",
        IntegerOrder::IssueTypes => "worktracker_issuetype",
        IntegerOrder::SprintGoals => "worktracker_sprint_goal",
    };
    let rows = i64::try_from(rows).map_err(|error| DbErr::Custom(error.to_string()))?;
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO board_sync_order_group(table_name, remaining) VALUES (?, ?)",
            [table.into(), rows.into()],
        ))
        .await?;
    transaction
        .execute_unprepared(&format!(
            "UPDATE board_sync_clock
             SET logical = CASE WHEN {WALL_MILLIS} > physical_ms THEN 0 ELSE logical + 1 END,
                 physical_ms = MAX(physical_ms, {WALL_MILLIS})
             WHERE singleton = 1"
        ))
        .await?;
    Ok(())
}

pub(crate) async fn install(database: &impl ConnectionTrait) -> Result<(), DbErr> {
    database
        .execute_unprepared(
            "CREATE TABLE IF NOT EXISTS board_sync_order_group (
                table_name TEXT PRIMARY KEY,
                remaining INTEGER NOT NULL CHECK (remaining > 0)
             );",
        )
        .await?;
    Ok(())
}
