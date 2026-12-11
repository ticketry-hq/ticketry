//! Accepting a grant sent by an authenticated peer, exactly once.

use sea_orm::{DatabaseConnection, DatabaseTransaction, DbErr};
use ticketry_entities::TICKET_NUMBER_OVERFLOW;

use crate::work_management::database::begin_write;

use super::{
    super::{
        progression::{self, Band},
        ranges::{set_remainder, store_range},
        storage::{invalid, local_mac, set_local_mac},
    },
    owner,
    record::{persisted, remember},
    validate_envelope, BoardNumberGrant,
};

/// Apply an authenticated grant once. A bare refill never enables sharing.
pub async fn accept_number_grant(
    db: &DatabaseConnection,
    mac: &str,
    sender: &str,
    grant: &BoardNumberGrant,
) -> Result<(), DbErr> {
    let tx = begin_write(db).await?;
    accept_number_grant_in(&tx, mac, sender, grant).await?;
    tx.commit().await
}

pub(crate) async fn accept_number_grant_in(
    tx: &DatabaseTransaction,
    mac: &str,
    sender: &str,
    grant: &BoardNumberGrant,
) -> Result<(), DbErr> {
    validate_envelope(grant, sender, mac)?;
    if ticketry_settings::has_departed(tx, sender).await? {
        return Err(invalid("departed Mac cannot grant shared authority"));
    }
    if !grant.payload_matches_purpose() {
        return Err(invalid("grant payload"));
    }
    if let Some(previous) = persisted(tx, &grant.id).await? {
        if previous == *grant {
            return Ok(());
        }
        return Err(invalid("grant identity"));
    }

    if let Some(overflow) = &grant.overflow {
        if local_mac(tx).await?.is_some() {
            return Err(invalid("second overflow ownership"));
        }
        let first = progression::parse(&overflow.first)?;
        let step = progression::parse(&overflow.step)?;
        if first < u32::try_from(TICKET_NUMBER_OVERFLOW).unwrap().into()
            || step == num_bigint::BigUint::ZERO
        {
            return Err(invalid("overflow grant"));
        }
        set_local_mac(tx, mac).await?;
        progression::store(tx, mac, &Band::new(first, step)).await?;
    } else if owner(tx).await? != mac {
        return Err(invalid("recipient"));
    }

    for range in &grant.ranges {
        store_range(tx, &range.project_id, mac, range.first, range.last).await?;
    }
    if let Some(remainder) = &grant.remainder {
        set_remainder(tx, mac, &remainder.project_id, remainder.next).await?;
    }
    remember(tx, grant).await
}
