//! Install the private Board Workflow operation journal.

use sea_orm::{ConnectionTrait, DbErr};

pub const BOARD_WORKFLOW_JOURNAL_MIGRATION_ID: &str = "20261210-0085-board-workflow-journal";

pub async fn install_board_workflow_journal(database: &impl ConnectionTrait) -> Result<(), DbErr> {
    database
        .execute_unprepared(
            "CREATE TABLE IF NOT EXISTS board_workflow_plans (
             issue_id TEXT NOT NULL,
             state_revision INTEGER NOT NULL,
             destination_id TEXT NOT NULL,
             workflow_revision INTEGER NOT NULL,
             plan TEXT NOT NULL,
             confirmed INTEGER NOT NULL DEFAULT 0 CHECK(confirmed IN (0,1)),
             occurrence_id TEXT,
             PRIMARY KEY (issue_id, state_revision, destination_id, workflow_revision)
         );
         CREATE TABLE IF NOT EXISTS board_workflow_handoff_claims (
             run_id TEXT NOT NULL,
             source_identity TEXT NOT NULL,
             delivery_key TEXT NOT NULL,
             PRIMARY KEY (run_id, source_identity)
         );",
        )
        .await?;
    Ok(())
}

pub const BOARD_WORKFLOW_END_RECEIPTS_MIGRATION_ID: &str =
    "20261210-0086-board-workflow-end-receipts";

pub async fn install_board_workflow_end_receipts(
    database: &impl ConnectionTrait,
) -> Result<(), DbErr> {
    database.execute_unprepared(
        "CREATE TABLE IF NOT EXISTS board_workflow_end_receipts (
            issue_id TEXT NOT NULL,
            state_revision INTEGER NOT NULL,
            destination_id TEXT NOT NULL,
            workflow_revision INTEGER NOT NULL,
            owner_id TEXT NOT NULL,
            run_id TEXT NOT NULL,
            PRIMARY KEY (issue_id, state_revision, destination_id, workflow_revision, owner_id, run_id)
         );
         CREATE INDEX IF NOT EXISTS board_workflow_end_receipts_owner
             ON board_workflow_end_receipts(owner_id, run_id);",
    ).await?;
    Ok(())
}
