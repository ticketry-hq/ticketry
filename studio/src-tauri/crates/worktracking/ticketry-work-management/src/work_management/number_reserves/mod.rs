//! WorkItem number allocation under the existing SQLite create transaction.

mod grants;
pub(crate) mod number_return;
mod progression;
mod ranges;
mod refill;
mod return_range;
mod storage;
mod snapshot_counters;

use num_bigint::BigUint;
use sea_orm::{ConnectionTrait, DatabaseTransaction, DbErr, TryGetable, Value};
use ticketry_entities::{TicketNumber, TICKET_NUMBER_OVERFLOW};

pub use grants::{
    accept_number_grant, claim_initial_number_reserves, grant_join_numbers, grant_number_refill,
    grant_number_remainder, number_refill_needed, BoardNumberGrant,
};
pub(crate) use grants::{
    accept_number_grant_in, claim_initial_number_reserves_in, grant_join_numbers_in,
    join_backup_recorded, prior_join, remember_join_backup,
};
pub(crate) use storage::install;
pub(crate) use snapshot_counters::{repair_joined_project_counters, restore_project_counters};
use storage::{capture_mac, exec, local_mac, row};

pub(crate) async fn allocate(
    transaction: &DatabaseTransaction,
    project_id: &str,
) -> Result<Option<TicketNumber>, DbErr> {
    let owner = local_mac(transaction).await?;
    if let Some(capture) = capture_mac(transaction).await? {
        if owner.as_deref() != Some(capture.as_str()) {
            return Err(storage::invalid(
                "sharing requires number authority for this Mac",
            ));
        }
    }
    let Some(mac) = owner else {
        return Ok(None);
    };
    let detached = ticketry_settings::has_departed(transaction, &mac).await?;
    if detached
        && row(
            transaction,
            "SELECT 1 FROM worktracker_project WHERE id = ? AND seq_counter < 99999",
            [project_id.into()],
        )
        .await?
        .is_some()
    {
        // Independent copies continue at their own ordinary high-water mark.
        return Ok(None);
    }
    // Read the owner's band before allocating ordinary numbers too. A partial
    // or copied authority record must not enable issuance.
    let band = progression::read(transaction, &mac).await?;
    if !detached {
        if let Some(ordinary) = ordinary(transaction, project_id, &mac).await? {
            return Ok(Some(ordinary.into()));
        }
    }

    let previous = row(
        transaction,
        "SELECT next_number FROM board_number_overflow_cursors WHERE project_id = ?",
        [project_id.into()],
    )
    .await?
    .map(|result| String::try_get(&result, "", "next_number"))
    .transpose()?;
    let number = band.next_at_or_after(previous.as_deref().map(progression::parse).transpose()?);
    let following = &number + &band.step;
    exec(transaction, "INSERT INTO board_number_overflow_cursors(project_id, next_number)
                      VALUES (?, ?) ON CONFLICT(project_id) DO UPDATE SET next_number=excluded.next_number",
        [project_id.into(), following.to_string().into()]).await?;
    if following > band.high_water {
        exec(
            transaction,
            "UPDATE board_number_bands SET high_water = ? WHERE owner_mac = ?",
            [following.to_string().into(), mac.into()],
        )
        .await?;
    }
    Ok(Some(
        number
            .to_string()
            .parse()
            .map_err(|_| storage::invalid("ticket number"))?,
    ))
}

async fn ordinary(
    db: &DatabaseTransaction,
    project_id: &str,
    mac: &str,
) -> Result<Option<i32>, DbErr> {
    let ready = row(db, "SELECT first_number, next_number FROM board_number_ranges
        WHERE project_id = ? AND owner_mac = ? AND next_number <= last_number ORDER BY first_number LIMIT 1",
        [project_id.into(), mac.into()]).await?;
    let Some(ready) = ready else {
        let Some((first, last)) = ranges::take_remainder(db, mac, project_id).await? else {
            return Ok(None);
        };
        ranges::store_range(db, project_id, mac, first, last).await?;
        bump_range(db, project_id, first, first).await?;
        return Ok(Some(first));
    };
    let first = ready.try_get("", "first_number")?;
    let next = ready.try_get("", "next_number")?;
    bump_range(db, project_id, first, next).await?;
    Ok(Some(next))
}

async fn bump_range(
    db: &impl ConnectionTrait,
    project_id: &str,
    first: i32,
    next: i32,
) -> Result<(), DbErr> {
    exec(
        db,
        "UPDATE board_number_ranges SET next_number = ? WHERE project_id = ? AND first_number = ?",
        [(next + 1).into(), project_id.into(), first.into()],
    )
    .await
}

/// Only the writer that created a new project can originate its first remainder.
pub(crate) async fn record_new_project(
    db: &DatabaseTransaction,
    project_id: &str,
) -> Result<(), DbErr> {
    if let Some(mac) = local_mac(db).await? {
        exec(db, "INSERT INTO board_number_remainders(project_id, owner_mac, next_number) VALUES (?, ?, 1)",
            [Value::from(project_id), mac.into()]).await?;
    }
    Ok(())
}

fn initial_overflow(highest_existing: i32) -> BigUint {
    BigUint::from(
        u32::try_from(highest_existing.max(TICKET_NUMBER_OVERFLOW - 1)).expect("positive number"),
    ) + 1_u32
}

pub use refill::{
    install_number_refill_schema, synchronize_board_with_number_refills, NUMBER_REFILL_MIGRATION_ID,
};
