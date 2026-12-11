use sea_orm::{
    prelude::DateTimeUtc, ActiveValue::Set, ConnectionTrait, DatabaseTransaction, DbErr,
    EntityTrait, IntoActiveModel,
};
use seaolim::ModelWrite;

use crate::{app_settings::put_row, entities::app_settings};

pub(crate) const SCOPE: &str = "host";

pub(crate) async fn read(
    database: &impl ConnectionTrait,
    key: &str,
) -> Result<Option<app_settings::Model>, DbErr> {
    app_settings::Entity::find_by_id((SCOPE.to_owned(), key.to_owned()))
        .one(database)
        .await
}

pub(crate) async fn preference(database: &impl ConnectionTrait, key: &str) -> Result<bool, DbErr> {
    Ok(read(database, key)
        .await?
        .and_then(|row| serde_json::from_str::<bool>(&row.value).ok())
        .unwrap_or(false))
}

pub(crate) async fn save(
    transaction: &DatabaseTransaction,
    key: &str,
    value: bool,
) -> Result<(), DbErr> {
    put_row(transaction, SCOPE, key, &value.to_string(), &now()).await
}

pub(crate) async fn prepare(
    transaction: &DatabaseTransaction,
    key: &str,
    value: bool,
) -> Result<ModelWrite<app_settings::ActiveModel, app_settings::Model>, DbErr> {
    let updated_at = now();
    Ok(if let Some(current) = read(transaction, key).await? {
        let mut active = current.into_active_model();
        active.value = Set(value.to_string());
        active.updated_at = Set(updated_at);
        ModelWrite::Update(active)
    } else {
        ModelWrite::Insert(app_settings::ActiveModel {
            scope: Set(SCOPE.to_owned()),
            key: Set(key.to_owned()),
            value: Set(value.to_string()),
            updated_at: Set(updated_at),
        })
    })
}

pub(crate) fn now() -> String {
    DateTimeUtc::from(std::time::SystemTime::now()).to_rfc3339()
}
