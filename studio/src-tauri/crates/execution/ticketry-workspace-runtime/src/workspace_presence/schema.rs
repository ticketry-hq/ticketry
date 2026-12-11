use sea_orm::{ConnectionTrait, DatabaseConnection, DbErr};

pub const MIGRATION_ID: &str = "20261210-0073-board-workspace-presence";

pub async fn install(database: &DatabaseConnection) -> Result<(), DbErr> {
    database
        .execute_unprepared(
            "CREATE TABLE IF NOT EXISTS board_worktree_presence (
                board_mac_id TEXT NOT NULL,
                worktree_id TEXT NOT NULL,
                task_id TEXT NOT NULL,
                module_id TEXT,
                available BOOLEAN NOT NULL CHECK (available IN (0, 1)),
                branch TEXT,
                head_commit TEXT,
                origin TEXT CHECK (origin IN ('ticketry', 't3', 'unknown')),
                PRIMARY KEY (board_mac_id, worktree_id),
                CHECK ((available=1 AND head_commit IS NOT NULL AND origin IS NOT NULL)
                    OR (available=0 AND branch IS NULL AND head_commit IS NULL AND origin IS NULL))
            );
            CREATE INDEX IF NOT EXISTS board_worktree_presence_task
                ON board_worktree_presence(task_id, board_mac_id);
            CREATE TABLE IF NOT EXISTS board_module_folder_presence (
                board_mac_id TEXT NOT NULL,
                module_id TEXT NOT NULL,
                available BOOLEAN NOT NULL CHECK (available IN (0, 1)),
                repository_address TEXT,
                PRIMARY KEY (board_mac_id, module_id),
                CHECK (available=1 OR repository_address IS NULL)
            );
            CREATE INDEX IF NOT EXISTS board_module_folder_presence_module
                ON board_module_folder_presence(module_id, board_mac_id);",
        )
        .await?;
    Ok(())
}
