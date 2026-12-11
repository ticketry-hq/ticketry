//! Bounded payload reclamation for superseded preferences and Mac presence.

use std::collections::{BTreeMap, BTreeSet};

use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, DbErr, Statement};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    change::Change,
    change_log::{decode, PROJECTION},
};

mod floor;

pub(crate) use floor::ACTIVE_MEMBERS;

const LIMIT: usize = 32768;
const ROUND_LIMIT: usize = 32;

// These rows merge from materialized field stamps. Ticket deletes and History
// projections never inspect their original envelopes.
const RECLAIMABLE_TABLES: &str =
    "'app_settings', 'board_run_presence', 'board_worktree_presence', 'board_module_folder_presence'";

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct ReplayReceipt {
    pub id: String,
    pub hash: String,
}

impl ReplayReceipt {
    fn valid(&self) -> bool {
        uuid::Uuid::parse_str(&self.id).is_ok()
            && self.hash.len() == 64
            && self
                .hash
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }
}

pub(crate) async fn install(db: &impl ConnectionTrait) -> Result<(), DbErr> {
    db.execute_unprepared(&format!(
        "CREATE TABLE IF NOT EXISTS board_sync_replay_receipts (
             change_id TEXT NOT NULL PRIMARY KEY,
             content_hash TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS board_sync_reclaimed_cut (
             mac_id TEXT NOT NULL PRIMARY KEY,
             physical_ms INTEGER NOT NULL,
             logical INTEGER NOT NULL
         );
         DROP INDEX IF EXISTS board_sync_preferences_successor;
         CREATE INDEX IF NOT EXISTS board_sync_reclamation_successor
           ON board_sync_changes(table_name, row_id, mac_id, sequence)
           WHERE table_name IN ({RECLAIMABLE_TABLES}) AND present = 1",
    ))
    .await?;
    Ok(())
}

pub(crate) fn hash(change: &Change) -> Result<String, DbErr> {
    // Sequence numbers describe the forwarding stream. Everything authored
    // is stable across relays. The row schema here contains only scalar values.
    let mut authored = change.clone();
    authored.sequence = 0;
    let row = std::mem::take(&mut authored.row);
    authored.row = if change.table_name == "app_settings" {
        // Keep receipts stored by earlier versions valid.
        serde_json::json!([row["scope"], row["key"], row["value"], row["updated_at"]])
    } else {
        let ordered: BTreeMap<_, _> = row
            .as_object()
            .ok_or_else(|| DbErr::Custom("board replay row must be an object".into()))?
            .iter()
            .collect();
        serde_json::json!(ordered)
    };
    let bytes = serde_json::to_vec(&authored)
        .map_err(|error| DbErr::Custom(format!("invalid board replay receipt: {error}")))?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

pub(crate) async fn replayed(tx: &DatabaseTransaction, change: &Change) -> Result<bool, DbErr> {
    let Some(row) = tx
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT content_hash FROM board_sync_replay_receipts WHERE change_id = ?",
            [change.change_id.as_str().into()],
        ))
        .await?
    else {
        return Ok(false);
    };
    let saved: String = row.try_get("", "content_hash")?;
    if saved != hash(change)? {
        return Err(DbErr::Custom(
            "board replay receipt does not match the change".into(),
        ));
    }
    Ok(true)
}

pub(crate) async fn compact(tx: &DatabaseTransaction, local: &str) -> Result<(), DbErr> {
    let Some(floor) = floor::read(tx, local).await? else {
        return Ok(());
    };
    let count: i64 = tx
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT COUNT(*) AS receipts FROM board_sync_replay_receipts",
        ))
        .await?
        .ok_or_else(|| DbErr::Custom("board receipt count unavailable".into()))?
        .try_get("", "receipts")?;
    let remaining = LIMIT
        .saturating_sub(usize::try_from(count).unwrap_or(LIMIT))
        .min(ROUND_LIMIT);
    if remaining == 0 {
        return Ok(());
    }

    // Prune only an earlier same-author envelope whose later envelope
    // directly covers all of its fields and its full observed frontier.
    // Later local sequence ensures a cursor can never jump past the witness
    // by skipping the reclaimed record. A chain of candidates has a last
    // unpruned witness; the dominance relation is transitive.
    let rows = tx.query_all_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        format!(
        "SELECT {PROJECTION} FROM board_sync_changes AS old
          WHERE old.sequence <= ? AND old.table_name IN ({RECLAIMABLE_TABLES})
            AND old.present = 1 AND EXISTS (
             SELECT 1 FROM board_sync_changes AS newer
              WHERE newer.table_name IN ({RECLAIMABLE_TABLES}) AND newer.present = 1
                AND newer.table_name = old.table_name
                AND newer.row_id = old.row_id AND newer.mac_id = old.mac_id
                AND newer.sequence > old.sequence
                AND (newer.physical_ms,newer.logical) > (old.physical_ms,old.logical)
                AND NOT EXISTS (
                     SELECT 1 FROM json_each(old.fields) f
                      WHERE NOT EXISTS (SELECT 1 FROM json_each(newer.fields) n WHERE n.value = f.value)
                )
                AND EXISTS (
                     SELECT 1 FROM json_each(newer.seen_json) n WHERE n.key = old.mac_id
                       AND (json_extract(n.value,'$[0]'),json_extract(n.value,'$[1]'))
                           >= (old.physical_ms,old.logical)
                )
                AND NOT EXISTS (
                     SELECT 1 FROM json_each(old.seen_json) o
                      WHERE NOT EXISTS (SELECT 1 FROM json_each(newer.seen_json) n WHERE n.key = o.key
                        AND (json_extract(n.value,'$[0]'),json_extract(n.value,'$[1]'))
                            >= (json_extract(o.value,'$[0]'),json_extract(o.value,'$[1]')))
                )
            ) ORDER BY old.sequence LIMIT ?"
        ), [floor.into(), (remaining as i64).into()],
    )).await?;
    for stored in rows {
        let change = decode(stored)?;
        let receipt = ReplayReceipt {
            hash: hash(&change)?,
            id: change.change_id,
        };
        restore_receipts(tx, &[receipt]).await?;
        tx.execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "DELETE FROM board_sync_changes WHERE sequence = ?",
            [change.sequence.into()],
        ))
        .await?;
    }
    Ok(())
}

pub(crate) async fn read_receipts(db: &impl ConnectionTrait) -> Result<Vec<ReplayReceipt>, DbErr> {
    db.query_all_raw(Statement::from_string(
        DbBackend::Sqlite,
        "SELECT change_id,content_hash FROM board_sync_replay_receipts ORDER BY change_id",
    ))
    .await?
    .into_iter()
    .map(|row| {
        Ok(ReplayReceipt {
            id: row.try_get("", "change_id")?,
            hash: row.try_get("", "content_hash")?,
        })
    })
    .collect()
}

pub(crate) fn validate_receipts(
    receipts: &[ReplayReceipt],
    journal: &[Change],
) -> Result<(), DbErr> {
    let valid = receipts.len() <= LIMIT
        && receipts.windows(2).all(|pair| pair[0].id < pair[1].id)
        && receipts.iter().all(ReplayReceipt::valid);
    if !valid {
        return Err(DbErr::Custom(
            "invalid board snapshot replay receipts".into(),
        ));
    }
    let ids: BTreeSet<_> = receipts.iter().map(|receipt| receipt.id.as_str()).collect();
    if journal
        .iter()
        .any(|change| ids.contains(change.change_id.as_str()))
    {
        return Err(DbErr::Custom(
            "board snapshot repeats a reclaimed change".into(),
        ));
    }
    Ok(())
}

pub(crate) async fn restore_receipts(
    db: &impl ConnectionTrait,
    receipts: &[ReplayReceipt],
) -> Result<(), DbErr> {
    for receipt in receipts {
        db.execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO board_sync_replay_receipts(change_id,content_hash) VALUES (?,?)",
            [receipt.id.as_str().into(), receipt.hash.as_str().into()],
        ))
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use sea_orm::TransactionTrait;

    use super::*;

    #[tokio::test]
    async fn exact_replay_ignores_forwarding_sequence_and_rejects_modified_body() {
        let db = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
        db.execute_unprepared("CREATE TABLE board_sync_changes (row_id TEXT, mac_id TEXT, sequence INTEGER, table_name TEXT, present INTEGER)")
            .await.unwrap();
        install(&db).await.unwrap();
        let tx = db.begin().await.unwrap();
        for (table, row_id, field, row, receipt_id) in [
            (
                "app_settings",
                r#"["person","setting"]"#,
                "value",
                serde_json::json!({"scope":"person","key":"setting","value":"{}","updated_at":"2026-12-08T01:02:03Z"}),
                "8713d8b434744cd993a2580e41f2dd30",
            ),
            (
                "board_module_folder_presence",
                r#"["author","module"]"#,
                "available",
                serde_json::json!({"board_mac_id":"author","module_id":"module","available":false,"repository_address":null}),
                "8713d8b434744cd993a2580e41f2dd31",
            ),
        ] {
            let mut change = Change {
                sequence: 10,
                change_id: receipt_id.to_owned(),
                mac_id: "author".into(),
                physical_ms: 100,
                logical: 1,
                author: None,
                table_name: table.into(),
                row_id: row_id.into(),
                fields: vec![field.into()],
                present: true,
                seen: Default::default(),
                row,
            };
            let receipt = ReplayReceipt {
                id: change.change_id.clone(),
                hash: hash(&change).unwrap(),
            };
            if table == "app_settings" {
                assert_eq!(
                    receipt.hash,
                    "7e8cf246054bbee32665034edbb860be2bde53ddc8f7b359696ae45bb0ef3231"
                );
            }
            assert!(validate_receipts(
                std::slice::from_ref(&receipt),
                std::slice::from_ref(&change)
            )
            .is_err());
            restore_receipts(&tx, &[receipt]).await.unwrap();
            change.sequence = 140;
            assert!(replayed(&tx, &change).await.unwrap());
            change.row[field] = serde_json::json!("modified");
            assert!(replayed(&tx, &change).await.is_err());
        }
    }
}
