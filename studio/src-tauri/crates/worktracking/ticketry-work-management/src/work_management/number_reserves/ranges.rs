use sea_orm::{ConnectionTrait, DbErr};
use serde::{Deserialize, Serialize};
use ticketry_entities::TICKET_NUMBER_OVERFLOW;

use super::storage::{exec, invalid, row, RESERVE};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct OrdinaryRange {
    pub(super) project_id: String,
    pub(super) first: i32,
    pub(super) last: i32,
}

pub(super) async fn take_remainder(
    db: &impl ConnectionTrait,
    owner: &str,
    project_id: &str,
) -> Result<Option<(i32, i32)>, DbErr> {
    let Some(record) = row(
        db,
        "SELECT next_number FROM board_number_remainders
        WHERE project_id=? AND owner_mac=? AND next_number < 100000",
        [project_id.into(), owner.into()],
    )
    .await?
    else {
        return Ok(None);
    };
    let first: i32 = record.try_get("", "next_number")?;
    let last = (first + RESERVE - 1).min(TICKET_NUMBER_OVERFLOW - 1);
    set_remainder(db, owner, project_id, last + 1).await?;
    Ok(Some((first, last)))
}

pub(super) async fn set_remainder(
    db: &impl ConnectionTrait,
    owner: &str,
    project_id: &str,
    next: i32,
) -> Result<(), DbErr> {
    exec(db, "INSERT INTO board_number_remainders(project_id, owner_mac, next_number) VALUES (?, ?, ?)
        ON CONFLICT(project_id) DO UPDATE SET owner_mac=excluded.owner_mac, next_number=excluded.next_number",
        [project_id.into(), owner.into(), next.into()]).await
}

pub(super) async fn grant_range(
    db: &impl ConnectionTrait,
    donor: &str,
    recipient: &str,
    project_id: &str,
) -> Result<Option<OrdinaryRange>, DbErr> {
    let range = match take_remainder(db, donor, project_id).await? {
        Some(range) => range,
        None => {
            // Split only the unused suffix of one owned range. Its issued
            // prefix remains reserved even if the donor's cursor is exhausted.
            let Some(record) = row(db, "SELECT first_number,next_number,last_number FROM board_number_ranges
                WHERE project_id=? AND owner_mac=? AND next_number<=last_number ORDER BY first_number DESC LIMIT 1",
                [project_id.into(), donor.into()]).await? else { return Ok(None); };
            let first: i32 = record.try_get("", "first_number")?;
            let next: i32 = record.try_get("", "next_number")?;
            let last: i32 = record.try_get("", "last_number")?;
            if first == next {
                exec(
                    db,
                    "DELETE FROM board_number_ranges WHERE project_id=? AND first_number=?",
                    [project_id.into(), first.into()],
                )
                .await?;
            } else {
                exec(db, "UPDATE board_number_ranges SET last_number=? WHERE project_id=? AND first_number=?",
                    [(next-1).into(), project_id.into(), first.into()]).await?;
            }
            (next, last)
        }
    };
    store_range(db, project_id, recipient, range.0, range.1).await?;
    Ok(Some(OrdinaryRange {
        project_id: project_id.into(),
        first: range.0,
        last: range.1,
    }))
}

pub(super) async fn store_range(
    db: &impl ConnectionTrait,
    project_id: &str,
    owner: &str,
    first: i32,
    last: i32,
) -> Result<(), DbErr> {
    if row(db, "SELECT 1 FROM board_number_ranges WHERE project_id=? AND first_number<=? AND last_number>=?",
        [project_id.into(), last.into(), first.into()]).await?.is_some() {
        return Err(invalid("overlapping ordinary ranges"));
    }
    exec(db, "INSERT INTO board_number_ranges(project_id,first_number,last_number,owner_mac,next_number) VALUES (?, ?, ?, ?, ?)",
        [project_id.into(), first.into(), last.into(), owner.into(), first.into()]).await
}

// Grant 200 when enough is available, while retaining the
// donor's own 200. The last partial ordinary tail can still be granted.
pub(super) async fn reserve_for_peer(
    db: &impl ConnectionTrait,
    donor: &str,
    recipient: &str,
    project_id: &str,
) -> Result<Option<OrdinaryRange>, DbErr> {
    if let Some((first, last)) = take_remainder(db, donor, project_id).await? {
        store_range(db, project_id, recipient, first, last).await?;
        return Ok(Some(OrdinaryRange {
            project_id: project_id.to_owned(),
            first,
            last,
        }));
    }
    let available = available_reserve(db, donor, project_id).await?;
    if available < i64::from(RESERVE * 2) {
        return Ok(None);
    }
    let Some(owned) = row(
        db,
        "SELECT first_number, last_number FROM board_number_ranges
         WHERE project_id=? AND owner_mac=? AND last_number-next_number+1>=?
         ORDER BY last_number DESC LIMIT 1",
        [project_id.into(), donor.into(), RESERVE.into()],
    )
    .await?
    else {
        return Ok(None);
    };
    let range_first: i32 = owned.try_get("", "first_number")?;
    let last: i32 = owned.try_get("", "last_number")?;
    let first = last - RESERVE + 1;
    if first == range_first {
        exec(
            db,
            "DELETE FROM board_number_ranges WHERE project_id=? AND first_number=?",
            [project_id.into(), range_first.into()],
        )
        .await?;
    } else {
        exec(
            db,
            "UPDATE board_number_ranges SET last_number=? WHERE project_id=? AND first_number=?",
            [(first - 1).into(), project_id.into(), range_first.into()],
        )
        .await?;
    }
    store_range(db, project_id, recipient, first, last).await?;
    Ok(Some(OrdinaryRange {
        project_id: project_id.to_owned(),
        first,
        last,
    }))
}

pub(super) async fn available_reserve(
    db: &impl ConnectionTrait,
    owner: &str,
    project_id: &str,
) -> Result<i64, DbErr> {
    Ok(row(
        db,
        "SELECT COALESCE(SUM(max(0,last_number-next_number+1)),0) AS available
         FROM board_number_ranges WHERE project_id=? AND owner_mac=?",
        [project_id.into(), owner.into()],
    )
    .await?
    .ok_or_else(|| invalid("range counter"))?
    .try_get("", "available")?)
}
