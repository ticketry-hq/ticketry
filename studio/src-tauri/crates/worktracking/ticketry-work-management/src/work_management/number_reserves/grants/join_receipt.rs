//! A committed join records the receiver's backup on its grant. The receipt
//! lets a retry of the same join return the original result, and proves
//! whether a replacement committed.

use sea_orm::{ConnectionTrait, DatabaseTransaction, DbErr};

use super::{
    super::storage::{exec, has_join_backup_column, invalid, local_mac, row},
    record::persisted,
    validate_envelope, BoardNumberGrant, GrantPurpose,
};

/// The backup filename of an already committed join, or `None` when this
/// Mac may still run the join.
pub(crate) async fn prior_join(
    tx: &DatabaseTransaction,
    mac: &str,
    sender: &str,
    grant: &BoardNumberGrant,
) -> Result<Option<String>, DbErr> {
    validate_envelope(grant, sender, mac)?;
    if grant.purpose != GrantPurpose::Join || !grant.payload_matches_purpose() {
        return Err(invalid("join payload"));
    }
    let recorded = persisted(tx, &grant.id).await?;
    if recorded.as_ref().is_some_and(|prior| prior != grant) {
        return Err(invalid("grant identity"));
    }
    let Some(owner) = local_mac(tx).await? else {
        if recorded.is_some() {
            return Err(invalid("join grant was already consumed"));
        }
        return Ok(None);
    };
    if owner != mac && recorded.is_none() && ticketry_settings::has_departed(tx, &owner).await? {
        return Ok(None);
    }
    if owner != mac || recorded.is_none() {
        return Err(invalid("this Mac already shares a board"));
    }
    recorded_backup(tx, grant)
        .await?
        .map(Some)
        .ok_or_else(|| invalid("join receipt"))
}

pub(crate) async fn remember_join_backup(
    tx: &DatabaseTransaction,
    grant: &BoardNumberGrant,
    backup: &str,
) -> Result<(), DbErr> {
    exec(
        tx,
        "UPDATE board_number_grants SET join_backup=? WHERE grant_id=?",
        [backup.into(), grant.id.as_str().into()],
    )
    .await
}

/// Whether a committed join recorded `backup` as its receipt.
pub(crate) async fn join_backup_recorded(
    db: &impl ConnectionTrait,
    grant: &BoardNumberGrant,
    backup: &str,
) -> Result<bool, DbErr> {
    Ok(has_join_backup_column(db).await?
        && recorded_backup(db, grant).await?.as_deref() == Some(backup))
}

async fn recorded_backup(
    db: &impl ConnectionTrait,
    grant: &BoardNumberGrant,
) -> Result<Option<String>, DbErr> {
    row(
        db,
        "SELECT join_backup FROM board_number_grants WHERE grant_id=?",
        [grant.id.as_str().into()],
    )
    .await?
    .map(|receipt| receipt.try_get::<Option<String>>("", "join_backup"))
    .transpose()
    .map(Option::flatten)
}
