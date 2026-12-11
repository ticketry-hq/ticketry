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

    async fn board() -> sea_orm::DatabaseConnection {
        let db = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
        super::super::install(&db).await.unwrap();
        db.execute_unprepared(
            "CREATE TABLE board_macs (id TEXT PRIMARY KEY);
             CREATE TABLE board_mac_departures (id TEXT PRIMARY KEY, target_mac_id TEXT NOT NULL);
             CREATE TABLE agent_runs (id TEXT PRIMARY KEY);
             INSERT INTO board_macs VALUES ('mini'), ('gone');
             INSERT INTO board_run_presence (board_mac_id, run_id, issue_id, host, workflow_chat,
                 started_at, updated_at, state, t3_environment_id, t3_thread_id, closed_at)
             VALUES
                 ('mini', 'chat', 't', 't3_thread', 1, 'now', 'now', 'working', 'env-mini', 'thread-1', NULL),
                 ('mini', 'closed', 't', 't3_thread', 0, 'now', 'now', 'ended', 'env-mini', 'thread-2', 'now'),
                 ('mini', 'shell', 't', 'terminal', 0, 'now', 'now', 'working', NULL, NULL, NULL),
                 ('gone', 'chat', 't', 't3_thread', 0, 'now', 'now', 'working', 'env-gone', 'thread-3', NULL),
                 ('stranger', 'chat', 't', 't3_thread', 0, 'now', 'now', 'working', 'env-x', 'thread-4', NULL);",
        )
        .await
        .unwrap();
        db
    }

    /// CDN-3689: only a live chat recorded by a current, other Board Mac routes.
    #[tokio::test]
    async fn routes_only_a_live_chat_owned_by_a_current_other_board_mac() {
        let db = board().await;
        assert_eq!(
            board_chat_route(&db, "book", "board:mini:chat").await.unwrap(),
            Some(BoardChatRoute {
                owner_mac_id: "mini".into(),
                environment_id: "env-mini".into(),
                thread_id: "thread-1".into(),
            })
        );
        for (local, run) in [
            // This Mac's own runs are never remote routes.
            ("mini", "board:mini:chat"),
            // Not a board identity.
            ("book", "chat"),
            // A closed run, a terminal run, and an unknown Board Mac.
            ("book", "board:mini:closed"),
            ("book", "board:mini:shell"),
            ("book", "board:stranger:chat"),
        ] {
            assert_eq!(board_chat_route(&db, local, run).await.unwrap(), None, "{run}");
        }
        // A departed owner no longer routes.
        assert!(board_chat_route(&db, "book", "board:gone:chat").await.unwrap().is_some());
        db.execute_unprepared("INSERT INTO board_mac_departures VALUES ('d1', 'gone')")
            .await
            .unwrap();
        assert_eq!(board_chat_route(&db, "book", "board:gone:chat").await.unwrap(), None);
        // A local run with the same identity shadows the remote route.
        db.execute_unprepared("INSERT INTO agent_runs VALUES ('board:mini:chat')")
            .await
            .unwrap();
        assert_eq!(board_chat_route(&db, "book", "board:mini:chat").await.unwrap(), None);
    }
}
