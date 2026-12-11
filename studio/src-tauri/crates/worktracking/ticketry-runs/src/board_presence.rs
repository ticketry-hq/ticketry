//! Board-safe observations of runs. Private runtime rows stay on their owner.

use sea_orm::{ConnectionTrait, DbErr};

pub const PEER_CONSENT_MIGRATION_ID: &str = "20261210-0078-board-peer-launch-consent";

pub const MIGRATION_ID: &str = "20261210-0075-board-run-presence";

pub async fn install(database: &impl ConnectionTrait) -> Result<(), DbErr> {
    database.execute_unprepared(
        "CREATE TABLE IF NOT EXISTS board_run_presence (
            board_mac_id TEXT NOT NULL,
            run_id TEXT NOT NULL,
            issue_id TEXT NOT NULL,
            host TEXT NOT NULL CHECK(host IN ('terminal', 't3_thread')),
            agent TEXT,
            launch_model TEXT,
            launch_state TEXT,
            workflow_chat INTEGER NOT NULL CHECK(workflow_chat IN (0, 1)),
            started_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            ended_at TEXT,
            closed_at TEXT,
            state TEXT NOT NULL,
            person_id TEXT,
            person_name TEXT,
            mac_name TEXT,
            t3_environment_id TEXT,
            t3_thread_id TEXT,
            PRIMARY KEY (board_mac_id, run_id),
            CHECK(host = 't3_thread' OR (t3_environment_id IS NULL AND t3_thread_id IS NULL))
        );
        CREATE INDEX IF NOT EXISTS board_run_presence_issue ON board_run_presence(issue_id, ended_at);
        CREATE TABLE IF NOT EXISTS board_run_reachability (
            board_mac_id TEXT NOT NULL PRIMARY KEY,
            reachable INTEGER NOT NULL CHECK(reachable IN (0, 1))
        );",
    ).await?;
    Ok(())
}

pub async fn install_peer_consent(database: &impl ConnectionTrait) -> Result<(), DbErr> {
    let installed = database.query_one_raw(sea_orm::Statement::from_string(
        sea_orm::DbBackend::Sqlite,
        "SELECT 1 FROM pragma_table_info('board_run_reachability') WHERE name = 'accepts_remote_launches'",
    )).await?.is_some();
    if !installed {
        database
            .execute_unprepared(
                "ALTER TABLE board_run_reachability ADD COLUMN accepts_remote_launches INTEGER
             CHECK(accepts_remote_launches IN (0, 1))",
            )
            .await?;
    }
    Ok(())
}

mod chat_route;
pub(crate) mod projection;
mod publication;
mod workflow_runs;
pub use chat_route::{board_chat_route, BoardChatRoute};
pub use workflow_runs::{board_workflow_runs, BoardWorkflowRun};

pub use publication::{
    mark_reachable_in as mark_board_run_reachability_in,
    peer_launch_status as board_peer_launch_status, publish as publish_board_run_in,
    BoardPeerLaunchStatus,
};

async fn installed(database: &impl ConnectionTrait) -> Result<bool, DbErr> {
    Ok(database
        .query_one_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'board_run_presence'",
        ))
        .await?
        .is_some())
}

pub async fn remote_workflow_mac(
    database: &impl ConnectionTrait,
    issue_id: &str,
) -> Result<Option<String>, DbErr> {
    if !installed(database).await? {
        return Ok(None);
    }
    let Some(mac) = ticketry_settings::local_board_mac_id(database).await? else {
        return Ok(None);
    };
    if ticketry_settings::has_departed(database, &mac).await? {
        return Ok(None);
    }
    let [hyphenated, compact] = crate::work_item_id_forms(issue_id);
    let has_end_receipts = database
        .query_one_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'board_workflow_end_receipts'",
        )).await?.is_some();
    let exclude_ended = if has_end_receipts {
        "AND NOT EXISTS (
            SELECT 1 FROM board_workflow_end_receipts receipt
            WHERE receipt.owner_id = board_run_presence.board_mac_id
              AND receipt.run_id = board_run_presence.run_id
        )"
    } else {
        ""
    };
    let owners = database
        .query_all_raw(sea_orm::Statement::from_sql_and_values(
            sea_orm::DbBackend::Sqlite,
            format!(
                "SELECT board_mac_id, COALESCE(mac_name, board_mac_id) AS mac FROM board_run_presence
                 WHERE board_mac_id != ? AND issue_id IN (?, ?) AND workflow_chat = 1
                   AND host = 't3_thread' AND ended_at IS NULL AND closed_at IS NULL
                   {exclude_ended}
                 ORDER BY board_mac_id, run_id"
            ),
            [mac.into(), hyphenated.into(), compact.into()],
        ))
        .await?;
    for owner in owners {
        let owner_id: String = owner.try_get("", "board_mac_id")?;
        if !ticketry_settings::has_departed(database, &owner_id).await? {
            return Ok(Some(owner.try_get("", "mac")?));
        }
    }
    Ok(None)
}
