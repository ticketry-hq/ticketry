//! Durable Board Mac revocation at the already-authenticated stream boundary.

use sea_orm::{ConnectionTrait, DbErr};
use serde_json::Value;

pub(crate) const TABLE: &str = "board_mac_departures";

pub(crate) async fn require_active(
    db: &impl ConnectionTrait,
    local: &str,
    peer: &str,
) -> Result<(), DbErr> {
    if ticketry_settings::has_departed(db, local).await?
        || ticketry_settings::has_departed(db, peer).await?
    {
        return Err(DbErr::Custom("Board Mac membership was revoked".into()));
    }
    Ok(())
}

pub(crate) fn valid_identity(identity: &[&str], row: &Value) -> bool {
    let ([id], Some(target), Some(author), Some(kind)) = (
        identity,
        row["target_mac_id"].as_str(),
        row["author_mac_id"].as_str(),
        row["kind"].as_str(),
    ) else {
        return false;
    };
    if target.is_empty()
        || author.is_empty()
        || target.len() > 128
        || author.len() > 128
        || !matches!(
            (kind, target == author),
            ("leave", true) | ("remove", false)
        )
    {
        return false;
    }
    let key = serde_json::json!(["board-mac-departure", author, target, kind]);
    let expected = uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_OID, key.to_string().as_bytes());
    *id == expected.simple().to_string()
}
