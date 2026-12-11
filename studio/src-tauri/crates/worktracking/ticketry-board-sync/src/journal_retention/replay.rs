//! Decide whether an arriving change is new, a duplicate, or a contradiction
//! of a change this Mac already reclaimed.
//!
//! Receipts written by earlier versions stay valid and travel in snapshots,
//! but reclamation writes no new ones: a reclaimed change is strictly below
//! its author's frontier, so the frontier recognizes every later copy.

use std::collections::{BTreeMap, BTreeSet};

use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::change::Change;

/// The fail-stop refusal's stable prefix. The desktop's peer health matches it.
const PROTECTED_DELETED_WORK: &str = "Sync stopped to protect deleted work";

/// Snapshot validation bound for legacy receipts, which never grow again.
const LIMIT: usize = 32768;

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

pub(super) async fn install(db: &impl ConnectionTrait) -> Result<(), DbErr> {
    db.execute_unprepared(
        "CREATE TABLE IF NOT EXISTS board_sync_replay_receipts (
             change_id TEXT NOT NULL PRIMARY KEY,
             content_hash TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS board_sync_reclaimed_cut (
             mac_id TEXT NOT NULL PRIMARY KEY,
             physical_ms INTEGER NOT NULL,
             logical INTEGER NOT NULL
         )",
    )
    .await?;
    Ok(())
}

/// Returns whether `change` is new. Checks run in a fixed order: a legacy
/// receipt, a held envelope, then the author's frontier, and only for a
/// change that passed all three, the reclaimed cut of every other origin.
pub(crate) async fn admit_change(
    db: &impl ConnectionTrait,
    change: &Change,
) -> Result<bool, DbErr> {
    if replayed(db, change).await? {
        return Ok(false);
    }
    if db
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT 1 FROM board_sync_changes WHERE change_id = ?",
            [change.change_id.as_str().into()],
        ))
        .await?
        .is_some()
    {
        return Ok(false);
    }
    // Strict: the rest of an order group shares the stamp that already
    // advanced the frontier at its first row.
    if let Some(frontier) = db
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT physical_ms, logical FROM board_sync_frontier WHERE mac_id = ?",
            [change.mac_id.as_str().into()],
        ))
        .await?
    {
        let frontier: [i64; 2] = [
            frontier.try_get("", "physical_ms")?,
            frontier.try_get("", "logical")?,
        ];
        if [change.physical_ms, change.logical] < frontier {
            return Ok(false);
        }
    }
    for cut in db
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT mac_id, physical_ms, logical FROM board_sync_reclaimed_cut WHERE mac_id <> ?",
            [change.mac_id.as_str().into()],
        ))
        .await?
    {
        let origin: String = cut.try_get("", "mac_id")?;
        let cut: [i64; 2] = [cut.try_get("", "physical_ms")?, cut.try_get("", "logical")?];
        if change.seen.get(&origin).copied().unwrap_or([0, 0]) < cut {
            let name = crate::session::board_mac_label(db, &change.mac_id, &change.mac_id).await?;
            return Err(DbErr::Custom(format!(
                "{PROTECTED_DELETED_WORK}: a change from {name} contradicts work this Mac already released."
            )));
        }
    }
    Ok(true)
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

async fn replayed(db: &impl ConnectionTrait, change: &Change) -> Result<bool, DbErr> {
    let Some(row) = db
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
        db.execute_unprepared("CREATE TABLE board_sync_changes (row_id TEXT, mac_id TEXT, sequence INTEGER, table_name TEXT, present INTEGER, row_json TEXT)")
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

    async fn admission_db() -> sea_orm::DatabaseConnection {
        let db = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
        db.execute_unprepared(
            "CREATE TABLE board_sync_changes (change_id TEXT);
             CREATE TABLE board_sync_frontier (mac_id TEXT PRIMARY KEY, physical_ms INTEGER, logical INTEGER);
             CREATE TABLE board_macs (id TEXT PRIMARY KEY, name TEXT, person_id TEXT);
             INSERT INTO board_macs VALUES ('author', 'Office Mac', 'p');
             INSERT INTO board_sync_frontier VALUES ('author', 100, 1), ('other', 50, 0);",
        )
        .await
        .unwrap();
        install(&db).await.unwrap();
        db
    }

    fn change(id: &str, stamp: [i64; 2], seen: &[(&str, [i64; 2])]) -> Change {
        Change {
            sequence: 1,
            change_id: id.into(),
            mac_id: "author".into(),
            physical_ms: stamp[0],
            logical: stamp[1],
            author: None,
            table_name: "app_settings".into(),
            row_id: "row".into(),
            fields: vec![],
            present: true,
            seen: seen.iter().map(|(mac, at)| (mac.to_string(), *at)).collect(),
            row: serde_json::json!({}),
        }
    }

    #[tokio::test]
    async fn the_rest_of_an_order_group_at_the_frontier_stamp_is_new() {
        let db = admission_db().await;
        assert!(admit_change(&db, &change("group-tail", [100, 1], &[])).await.unwrap());
        assert!(!admit_change(&db, &change("older", [100, 0], &[])).await.unwrap());
        db.execute_unprepared("INSERT INTO board_sync_changes VALUES ('held')")
            .await
            .unwrap();
        assert!(!admit_change(&db, &change("held", [200, 0], &[])).await.unwrap());
    }

    #[tokio::test]
    async fn a_change_must_have_seen_every_other_origin_this_mac_released() {
        let db = admission_db().await;
        db.execute_unprepared(
            "INSERT INTO board_sync_reclaimed_cut VALUES ('author', 99, 0), ('other', 40, 0)",
        )
        .await
        .unwrap();
        // Its own origin's cut is covered by the frontier check.
        assert!(admit_change(&db, &change("saw", [101, 0], &[("other", [40, 0])]))
            .await
            .unwrap());
        let refused = admit_change(&db, &change("unseen", [102, 0], &[])).await;
        let Err(DbErr::Custom(message)) = refused else {
            panic!("{refused:?}")
        };
        assert_eq!(
            message,
            "Sync stopped to protect deleted work: a change from Office Mac contradicts work this Mac already released."
        );
        assert!(admit_change(&db, &change("behind", [103, 0], &[("other", [39, 9])]))
            .await
            .is_err());
    }
}
