//! A join snapshot omits local counters and carries the recipient's authority separately.

use sea_orm::{ConnectionTrait, DbErr};
use ticketry_entities::TICKET_NUMBER_OVERFLOW;

use super::storage::{exec, has_join_backup_column, row};

pub(crate) async fn restore_project_counters(db: &impl ConnectionTrait) -> Result<(), DbErr> {
    // Recover only ordinary numbers in canonical TicketNumber storage. Preserve
    // the high-water mark and leave every reserve and overflow cursor intact.
    exec(
        db,
        "UPDATE worktracker_project AS project
         SET seq_counter = issued.highest
         FROM (
             SELECT project_id, MAX(CAST(substr(sequence_id, 12) AS INTEGER)) AS highest
             FROM worktracker_issue
             WHERE length(sequence_id) BETWEEN 12 AND 16
               AND sequence_id = printf('%010d:%d', length(sequence_id) - 11,
                                        CAST(substr(sequence_id, 12) AS INTEGER))
             GROUP BY project_id
         ) AS issued
         WHERE project.id = issued.project_id AND project.seq_counter < issued.highest
           AND issued.highest < ?",
        [TICKET_NUMBER_OVERFLOW.into()],
    )
    .await
}

pub(crate) async fn repair_joined_project_counters(db: &impl ConnectionTrait) -> Result<(), DbErr> {
    // A successful snapshot replacement records the receiver's backup on its
    // number grant. Standalone, activating, and pre-Board stores lack this receipt.
    if has_join_backup_column(db).await?
        && row(
            db,
            "SELECT 1 FROM board_number_grants WHERE join_backup IS NOT NULL LIMIT 1",
            [],
        )
        .await?
        .is_some()
    {
        restore_project_counters(db).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use sea_orm::{Database, DatabaseConnection};

    use super::*;

    async fn counter(db: &DatabaseConnection, project: &str) -> i64 {
        row(
            db,
            "SELECT seq_counter FROM worktracker_project WHERE id = ?",
            [project.into()],
        )
        .await
        .unwrap()
        .unwrap()
        .try_get("", "seq_counter")
        .unwrap()
    }

    #[tokio::test]
    async fn a_committed_join_restores_only_canonical_ordinary_keys() {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        db.execute_unprepared(
            "CREATE TABLE worktracker_project (id TEXT PRIMARY KEY, seq_counter INTEGER);
             CREATE TABLE worktracker_issue (project_id TEXT, sequence_id TEXT);
             CREATE TABLE board_number_grants (join_backup TEXT);
             INSERT INTO worktracker_project VALUES ('joined', 2), ('ahead', 18);
             INSERT INTO worktracker_issue VALUES
                ('joined', '0000000001:4'), ('joined', '0000000006:100001'),
                ('joined', '0000000002:05'), ('ahead', '0000000001:1');
             INSERT INTO board_number_grants VALUES (NULL);",
        )
        .await
        .unwrap();

        repair_joined_project_counters(&db).await.unwrap();
        assert_eq!(counter(&db, "joined").await, 2);

        db.execute_unprepared(
            "INSERT INTO board_number_grants VALUES ('board-before-join.sqlite3')",
        )
        .await
        .unwrap();
        repair_joined_project_counters(&db).await.unwrap();
        repair_joined_project_counters(&db).await.unwrap();
        assert_eq!(counter(&db, "joined").await, 4);
        assert_eq!(counter(&db, "ahead").await, 18);
    }
}
