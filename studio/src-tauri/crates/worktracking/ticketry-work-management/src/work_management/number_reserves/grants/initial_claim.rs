//! The first sharing Mac claims the whole number space for itself.

use sea_orm::{DatabaseConnection, DatabaseTransaction, DbErr};

use crate::work_management::database::begin_write;

use super::super::{
    initial_overflow,
    progression::{self, Band},
    storage::{capture_mac, exec, invalid, local_mac, row, set_local_mac},
};

/// First sharing Mac. Existing project high-water counters already include
/// every ordinary key issued by this installation, including deleted keys.
pub async fn claim_initial_number_reserves(
    db: &DatabaseConnection,
    mac: &str,
) -> Result<(), DbErr> {
    let tx = begin_write(db).await?;
    claim_initial_number_reserves_in(&tx, mac).await?;
    tx.commit().await
}

pub(crate) async fn claim_initial_number_reserves_in(
    tx: &DatabaseTransaction,
    mac: &str,
) -> Result<(), DbErr> {
    if local_mac(tx).await?.is_some() {
        return set_local_mac(tx, mac).await;
    }
    if capture_mac(tx).await?.is_some() {
        return Err(invalid("sharing already started without number authority"));
    }
    let highest = row(
        tx,
        "SELECT COALESCE(MAX(seq_counter), 0) AS highest FROM worktracker_project",
        [],
    )
    .await?
    .ok_or_else(|| invalid("initial counters"))?
    .try_get("", "highest")?;
    set_local_mac(tx, mac).await?;
    progression::store(tx, mac, &Band::new(initial_overflow(highest), 1_u32.into())).await?;
    exec(
        tx,
        "INSERT INTO board_number_remainders(project_id, owner_mac, next_number)
        SELECT id, ?, min(CAST(seq_counter AS INTEGER) + 1, 100000) FROM worktracker_project",
        [mac.into()],
    )
    .await
}
