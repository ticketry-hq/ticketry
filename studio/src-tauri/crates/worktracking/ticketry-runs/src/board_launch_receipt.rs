//! Destination-side admission receipt. Neither the ledger nor local launch
//! effects are board data.

use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, DbErr, FromQueryResult, Statement};

pub const MIGRATION_ID: &str = "20261210-0081-board-launch-receipts";

#[derive(Clone, Debug, Eq, PartialEq, FromQueryResult)]
pub struct BoardLaunchReceipt {
    pub launch_key: String,
    pub source_mac_id: String,
    pub person_id: String,
    pub person_name: String,
    pub issue_id: String,
    pub requested_host: Option<String>,
    pub run_id: String,
    pub effect_id: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BoardLaunchStartRefusal {
    Retryable(&'static str),
    Permanent(&'static str),
}

impl BoardLaunchStartRefusal {
    pub fn code(self) -> &'static str {
        match self {
            Self::Retryable(code) | Self::Permanent(code) => code,
        }
    }
}

pub async fn install(database: &impl ConnectionTrait) -> Result<(), DbErr> {
    database
        .execute_unprepared(
            "CREATE TABLE IF NOT EXISTS board_launch_receipts (
            launch_key TEXT NOT NULL PRIMARY KEY,
            source_mac_id TEXT NOT NULL,
            person_id TEXT NOT NULL,
            person_name TEXT NOT NULL,
            issue_id TEXT NOT NULL,
            requested_host TEXT CHECK(requested_host IN ('terminal', 't3_thread')),
            run_id TEXT NOT NULL UNIQUE,
            effect_id TEXT NOT NULL UNIQUE
        )",
        )
        .await?;
    Ok(())
}

pub async fn find(
    database: &impl ConnectionTrait,
    key: &str,
) -> Result<Option<BoardLaunchReceipt>, DbErr> {
    BoardLaunchReceipt::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "SELECT launch_key, source_mac_id, person_id, person_name, issue_id, requested_host, run_id, effect_id
         FROM board_launch_receipts WHERE launch_key = ?",
        [key.into()],
    )).one(database).await
}

/// Launch-only installations and fixtures may not have the Board receipt ledger.
pub async fn installed(database: &impl ConnectionTrait) -> Result<bool, DbErr> {
    Ok(database
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'board_launch_receipts'",
        ))
        .await?
        .is_some())
}

/// Check permission before starting a provider for an existing receipt. A
/// local launch has no receipt and does not depend on Board membership.
pub async fn start_refusal(
    database: &impl ConnectionTrait,
    request_id: &str,
) -> Result<Option<BoardLaunchStartRefusal>, DbErr> {
    use BoardLaunchStartRefusal::{Permanent, Retryable};
    if let Some(refusal) = crate::board_chat_move::start_refusal(database, request_id).await? {
        return Ok(Some(refusal));
    }
    // BoardLaunchRequest derives a lowercase SHA-256 key. Ordinary launch
    // requests can skip the extra reads when their identity is shorter.
    if request_id.len() != 64 || !installed(database).await? {
        return Ok(None);
    }
    let Some(receipt) = find(database, request_id).await? else {
        return Ok(None);
    };
    let Some(local) = ticketry_settings::local_board_actor(database).await? else {
        return Ok(Some(Permanent("remote_launch_destination_unavailable")));
    };
    if local.mac_id == receipt.source_mac_id
        || ticketry_settings::has_departed(database, &local.mac_id).await?
        || ticketry_settings::has_departed(database, &receipt.source_mac_id).await?
    {
        return Ok(Some(Permanent("remote_launch_peer_unavailable")));
    }
    let Some(source) =
        ticketry_settings::board_actor_for_mac(database, &receipt.source_mac_id).await?
    else {
        return Ok(Some(Permanent("remote_launch_peer_unavailable")));
    };
    if source.person_id != receipt.person_id {
        return Ok(Some(Permanent("remote_launch_person_mismatch")));
    }
    Ok(ticketry_settings::require_remote_launch_consent(database)
        .await
        .err()
        .map(|error| Retryable(error.code())))
}

/// Called only after this writer transaction checks authorization and replays.
pub async fn insert(
    transaction: &DatabaseTransaction,
    receipt: &BoardLaunchReceipt,
) -> Result<(), DbErr> {
    transaction.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "INSERT INTO board_launch_receipts (
            launch_key, source_mac_id, person_id, person_name, issue_id, requested_host, run_id, effect_id
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        [
            receipt.launch_key.as_str().into(),
            receipt.source_mac_id.as_str().into(),
            receipt.person_id.as_str().into(),
            receipt.person_name.as_str().into(),
            receipt.issue_id.as_str().into(),
            receipt.requested_host.as_deref().into(),
            receipt.run_id.as_str().into(),
            receipt.effect_id.as_str().into(),
        ],
    )).await?;
    Ok(())
}
