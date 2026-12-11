//! The remote thread recorded by a run's owning Board Mac.

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};

use crate::RunHostKind;

#[derive(Debug, Eq, PartialEq)]
pub struct BoardChatRoute {
    pub owner_mac_id: String,
    pub environment_id: String,
    pub thread_id: String,
}

pub async fn board_chat_route(
    database: &impl ConnectionTrait,
    local_mac: &str,
    run_id: &str,
) -> Result<Option<BoardChatRoute>, DbErr> {
    let Some((owner_mac_id, source_run_id)) = remote_identity(run_id) else {
        return Ok(None);
    };
    if owner_mac_id == local_mac {
        return Ok(None);
    }
    if !super::installed(database).await? {
        return Ok(None);
    }
    let row = database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT t3_environment_id, t3_thread_id FROM board_run_presence
         WHERE run_id = ? AND board_mac_id = ? AND host = ? AND closed_at IS NULL
           AND t3_environment_id IS NOT NULL AND t3_thread_id IS NOT NULL
           AND EXISTS (SELECT 1 FROM board_macs WHERE id = board_run_presence.board_mac_id)
           AND NOT EXISTS (SELECT 1 FROM agent_runs WHERE id = ?)",
            [
                source_run_id.into(),
                owner_mac_id.into(),
                RunHostKind::T3_THREAD.into(),
                run_id.into(),
            ],
        ))
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    if ticketry_settings::has_departed(database, owner_mac_id).await? {
        return Ok(None);
    }
    Ok(Some(BoardChatRoute {
        owner_mac_id: owner_mac_id.to_owned(),
        environment_id: row.try_get("", "t3_environment_id")?,
        thread_id: row.try_get("", "t3_thread_id")?,
    }))
}

fn remote_identity(run_id: &str) -> Option<(&str, &str)> {
    let (owner, source) = run_id.strip_prefix("board:")?.split_once(':')?;
    (!owner.is_empty() && !source.is_empty()).then_some((owner, source))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_board_holding_names_an_exact_mac_and_opaque_source_run() {
        assert_eq!(
            remote_identity("board:mini:local:42"),
            Some(("mini", "local:42"))
        );
        assert_eq!(remote_identity("local:42"), None);
        assert_eq!(remote_identity("board::local"), None);
    }
}
