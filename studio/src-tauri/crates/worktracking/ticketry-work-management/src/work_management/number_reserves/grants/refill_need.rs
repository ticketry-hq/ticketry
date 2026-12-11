//! Whether this Mac should ask a peer for more ordinary numbers.

use sea_orm::{DatabaseConnection, DbErr};

use super::{
    super::{
        ranges::available_reserve,
        storage::{local_mac, RESERVE},
    },
    project_key,
};

/// The board link can request a refill without making ticket creation wait.
pub async fn number_refill_needed(
    db: &DatabaseConnection,
    project_id: &str,
) -> Result<bool, DbErr> {
    let Some(mac) = local_mac(db).await? else {
        return Ok(false);
    };
    let available = available_reserve(db, &mac, &project_key(project_id)).await?;
    Ok(available <= i64::from(RESERVE / 2))
}
