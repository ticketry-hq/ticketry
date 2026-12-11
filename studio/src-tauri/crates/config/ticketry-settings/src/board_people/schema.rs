//! Board identity and preferences. A preference belongs to one Person and
//! can outlive every Board Mac that once used it.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbErr, TransactionTrait};

pub async fn install(database: &DatabaseConnection) -> Result<(), DbErr> {
    let transaction = database.begin().await?;
    transaction
        .execute_unprepared(
            "CREATE TABLE IF NOT EXISTS board_people (
                id TEXT NOT NULL PRIMARY KEY,
                name TEXT NOT NULL CHECK(length(trim(name)) BETWEEN 1 AND 120)
            );
            CREATE TABLE IF NOT EXISTS board_macs (
                id TEXT NOT NULL PRIMARY KEY,
                name TEXT NOT NULL CHECK(length(trim(name)) BETWEEN 1 AND 120),
                person_id TEXT NOT NULL REFERENCES board_people(id)
            );
            CREATE INDEX IF NOT EXISTS board_macs_person ON board_macs(person_id);",
        )
        .await?;
    transaction.commit().await
}
