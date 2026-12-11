//! The durable grant record: one row per grant identity, holding its payload.

use sea_orm::{ConnectionTrait, DbErr};

use super::{
    super::storage::{exec, invalid, row},
    BoardNumberGrant,
};

pub(super) async fn persisted(
    db: &impl ConnectionTrait,
    id: &str,
) -> Result<Option<BoardNumberGrant>, DbErr> {
    row(
        db,
        "SELECT payload FROM board_number_grants WHERE grant_id=?",
        [id.into()],
    )
    .await?
    .map(|record| {
        let json: String = record.try_get("", "payload")?;
        serde_json::from_str(&json).map_err(|_| invalid("grant encoding"))
    })
    .transpose()
}

pub(super) async fn remember(
    db: &impl ConnectionTrait,
    grant: &BoardNumberGrant,
) -> Result<(), DbErr> {
    exec(
        db,
        "INSERT INTO board_number_grants(grant_id, payload) VALUES (?, ?)",
        [
            grant.id.as_str().into(),
            serde_json::to_string(grant)
                .map_err(|_| invalid("grant encoding"))?
                .into(),
        ],
    )
    .await
}
