//! Transactional return of positively unused ordinary numbers on connected leave.

use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, DbErr, Statement};
use serde::{Deserialize, Serialize};

use super::{
    ranges::{OrdinaryRange, set_remainder},
    return_range::transfer_range,
    storage::{exec, invalid, row},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardLeaveReceipt {
    id: String,
    donor: String,
    recipient: String,
    ranges: Vec<OrdinaryRange>,
    remainders: Vec<Remainder>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Remainder {
    project_id: String,
    next: i32,
}

pub(crate) async fn prepare(
    tx: &DatabaseTransaction,
    id: &str,
    donor: &str,
    recipient: &str,
) -> Result<BoardLeaveReceipt, DbErr> {
    let key = receipt_key(id)?;
    if let Some(saved) = load(tx, &key).await? {
        saved.check(donor, recipient)?;
        return Ok(saved);
    }
    if ticketry_settings::has_departed(tx, donor).await?
        || ticketry_settings::has_departed(tx, recipient).await?
        || donor == recipient
    {
        return Err(invalid("leave membership"));
    }
    let ranges = tx
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT project_id, next_number, last_number FROM board_number_ranges
          WHERE owner_mac = ? AND next_number <= last_number ORDER BY project_id, next_number",
            [donor.into()],
        ))
        .await?
        .into_iter()
        .map(|stored| {
            Ok(OrdinaryRange {
                project_id: stored.try_get("", "project_id")?,
                first: stored.try_get("", "next_number")?,
                last: stored.try_get("", "last_number")?,
            })
        })
        .collect::<Result<Vec<_>, DbErr>>()?;
    let remainders = tx
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT project_id, next_number FROM board_number_remainders
          WHERE owner_mac = ? ORDER BY project_id",
            [donor.into()],
        ))
        .await?
        .into_iter()
        .map(|stored| {
            Ok(Remainder {
                project_id: stored.try_get("", "project_id")?,
                next: stored.try_get("", "next_number")?,
            })
        })
        .collect::<Result<Vec<_>, DbErr>>()?;

    let receipt = BoardLeaveReceipt {
        id: id.into(),
        donor: donor.into(),
        recipient: recipient.into(),
        ranges,
        remainders,
    };
    receive_numbers(tx, donor, recipient, &receipt).await?;
    store(tx, &key, &receipt).await?;
    Ok(receipt)
}

/// The caller already authenticated the donor and holds the only writer.
pub(crate) async fn receive(
    tx: &DatabaseTransaction,
    donor: &str,
    recipient: &str,
    receipt: &BoardLeaveReceipt,
) -> Result<bool, DbErr> {
    receipt.check(donor, recipient)?;
    let key = receipt_key(&receipt.id)?;
    if let Some(saved) = load(tx, &key).await? {
        return if saved == *receipt {
            Ok(false)
        } else {
            Err(invalid("leave receipt identity"))
        };
    }
    if ticketry_settings::has_departed(tx, donor).await?
        || ticketry_settings::has_departed(tx, recipient).await?
    {
        return Err(invalid("leave membership"));
    }
    receive_numbers(tx, donor, recipient, receipt).await?;
    store(tx, &key, receipt).await?;
    Ok(true)
}

async fn receive_numbers(
    tx: &DatabaseTransaction,
    donor: &str,
    recipient: &str,
    receipt: &BoardLeaveReceipt,
) -> Result<(), DbErr> {
    for range in &receipt.ranges {
        transfer_range(tx, donor, recipient, range).await?;
    }
    for tail in &receipt.remainders {
        if row(
            tx,
            "SELECT 1 FROM worktracker_project WHERE id = ?",
            [tail.project_id.as_str().into()],
        )
        .await?
        .is_none()
        {
            return Err(invalid("leave remainder project"));
        }
        if let Some(local) = row(
            tx,
            "SELECT owner_mac, next_number FROM board_number_remainders WHERE project_id = ?",
            [tail.project_id.as_str().into()],
        )
        .await?
        {
            let owned: String = local.try_get("", "owner_mac")?;
            let known: i32 = local.try_get("", "next_number")?;
            if owned != donor || known > tail.next {
                return Err(invalid("leave remainder ownership"));
            }
        }
        if row(
            tx,
            "SELECT 1 FROM board_number_ranges WHERE project_id = ? AND last_number >= ? LIMIT 1",
            [tail.project_id.as_str().into(), tail.next.into()],
        )
        .await?
        .is_some()
        {
            return Err(invalid("leave remainder overlaps a known range"));
        }
        set_remainder(tx, recipient, &tail.project_id, tail.next).await?;
    }
    Ok(())
}

impl BoardLeaveReceipt {
    pub fn recipient(&self) -> &str {
        &self.recipient
    }

    fn check(&self, sender: &str, recipient: &str) -> Result<(), DbErr> {
        if sender == recipient || self.donor != sender || self.recipient != recipient {
            return Err(invalid("leave receipt participants"));
        }
        Ok(())
    }
}

fn receipt_key(id: &str) -> Result<String, DbErr> {
    uuid::Uuid::parse_str(id)
        .map(|id| format!("leave:{}", id.simple()))
        .map_err(|_| invalid("leave receipt identity"))
}

async fn load(tx: &impl ConnectionTrait, key: &str) -> Result<Option<BoardLeaveReceipt>, DbErr> {
    row(
        tx,
        "SELECT payload FROM board_number_grants WHERE grant_id = ?",
        [key.into()],
    )
    .await?
    .map(|result| {
        let value: String = result.try_get("", "payload")?;
        serde_json::from_str(&value).map_err(|_| invalid("leave receipt encoding"))
    })
    .transpose()
}

/// Reloads the donor's private receipt and whether its only recipient acknowledged it.
pub(crate) async fn delivery(
    db: &impl ConnectionTrait,
    id: &str,
    donor: &str,
) -> Result<Option<(BoardLeaveReceipt, bool)>, DbErr> {
    let Some(receipt) = load(db, &receipt_key(id)?).await? else {
        return Ok(None);
    };
    receipt.check(donor, receipt.recipient())?;
    let acknowledged = row(
        db,
        "SELECT 1 FROM board_number_grants WHERE grant_id = ?",
        [acknowledgement_key(id)?.into()],
    )
    .await?
    .is_some();
    Ok(Some((receipt, acknowledged)))
}

pub(crate) async fn acknowledge(
    tx: &DatabaseTransaction,
    id: &str,
    donor: &str,
    recipient: &str,
) -> Result<(), DbErr> {
    let receipt = load(tx, &receipt_key(id)?)
        .await?
        .ok_or_else(|| invalid("leave receipt identity"))?;
    receipt.check(donor, recipient)?;
    exec(
        tx,
        "INSERT OR IGNORE INTO board_number_grants(grant_id, payload) VALUES (?, 'true')",
        [acknowledgement_key(id)?.into()],
    )
    .await
}

fn acknowledgement_key(id: &str) -> Result<String, DbErr> {
    Ok(format!("ack:{}", receipt_key(id)?))
}

async fn store(
    tx: &DatabaseTransaction,
    key: &str,
    receipt: &BoardLeaveReceipt,
) -> Result<(), DbErr> {
    let body = serde_json::to_string(receipt).map_err(|_| invalid("leave receipt encoding"))?;
    exec(
        tx,
        "INSERT INTO board_number_grants(grant_id, payload) VALUES (?, ?)",
        [key.into(), body.into()],
    )
    .await
}
