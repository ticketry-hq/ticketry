//! The local join's durable source route and admission provenance.

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct JoinProvenance {
    pub source_mac: String,
    pub offer_generation: String,
}

pub(crate) struct Enrollment {
    pub provenance: JoinProvenance,
    pub completed: bool,
    pub lapsed: bool,
}

pub(crate) fn expired() -> DbErr {
    DbErr::Custom("This join expired. Join the board again.".into())
}

pub(crate) async fn install(db: &impl ConnectionTrait) -> Result<(), DbErr> {
    db.execute_unprepared(
        "CREATE TABLE IF NOT EXISTS board_sync_join_enrollment (
            singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
            source_mac TEXT NOT NULL,
            offer_generation TEXT NOT NULL,
            enrollment_sequence INTEGER,
            completed INTEGER NOT NULL DEFAULT 0,
            lapsed INTEGER NOT NULL DEFAULT 0
         )",
    )
    .await?;
    Ok(())
}

pub(crate) async fn record(
    db: &impl ConnectionTrait,
    source: &str,
    generation: &str,
) -> Result<(), DbErr> {
    db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "INSERT INTO board_sync_join_enrollment(singleton, source_mac, offer_generation) VALUES(1, ?, ?)",
        [source.into(), generation.into()],
    )).await?;
    Ok(())
}

pub(crate) async fn read(db: &impl ConnectionTrait) -> Result<Option<Enrollment>, DbErr> {
    db.query_one_raw(Statement::from_string(
        DbBackend::Sqlite,
        "SELECT source_mac, offer_generation, completed, lapsed
         FROM board_sync_join_enrollment WHERE singleton = 1",
    ))
    .await?
    .map(|row| {
        Ok(Enrollment {
            provenance: JoinProvenance {
                source_mac: row.try_get("", "source_mac")?,
                offer_generation: row.try_get("", "offer_generation")?,
            },
            completed: row.try_get("", "completed")?,
            lapsed: row.try_get("", "lapsed")?,
        })
    })
    .transpose()
}

pub(crate) async fn require_route(
    db: &impl ConnectionTrait,
    peer: &str,
) -> Result<Option<Enrollment>, DbErr> {
    let enrollment = read(db).await?;
    if let Some(join) = enrollment.as_ref() {
        if join.lapsed {
            return Err(expired());
        }
        let source = &join.provenance.source_mac;
        if !join.completed && peer != source {
            let name = crate::session::board_mac_label(db, source, "the source Mac").await?;
            return Err(DbErr::Custom(format!(
                "Finish joining through {name} first"
            )));
        }
    }
    Ok(enrollment)
}

pub(crate) async fn complete_if_acknowledged(
    db: &impl ConnectionTrait,
    local: &str,
    peer: &str,
    received_through: i64,
) -> Result<(), DbErr> {
    db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "UPDATE board_sync_join_enrollment
         SET enrollment_sequence = (
             SELECT MIN(sequence) FROM board_sync_changes
             WHERE table_name = 'board_macs' AND row_id = ?1 AND mac_id = ?1 AND present = 1
         )
         WHERE singleton = 1 AND source_mac = ?2 AND completed = 0 AND lapsed = 0
           AND enrollment_sequence IS NULL",
        [local.into(), peer.into()],
    ))
    .await?;
    db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "UPDATE board_sync_join_enrollment SET completed = 1
         WHERE singleton = 1 AND source_mac = ?1 AND completed = 0 AND lapsed = 0
           AND enrollment_sequence <= ?2",
        [peer.into(), received_through.into()],
    ))
    .await?;
    Ok(())
}

pub(crate) async fn mark_lapsed(
    db: &impl ConnectionTrait,
    join: &JoinProvenance,
) -> Result<(), DbErr> {
    db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "UPDATE board_sync_join_enrollment SET lapsed = 1
         WHERE singleton = 1 AND source_mac = ? AND offer_generation = ? AND completed = 0",
        [
            join.source_mac.as_str().into(),
            join.offer_generation.as_str().into(),
        ],
    ))
    .await?;
    Ok(())
}

/// Whether this Mac's installed join was refused by its authenticated source.
pub async fn board_join_lapsed(db: &impl ConnectionTrait) -> Result<bool, DbErr> {
    Ok(read(db).await?.is_some_and(|join| join.lapsed))
}
