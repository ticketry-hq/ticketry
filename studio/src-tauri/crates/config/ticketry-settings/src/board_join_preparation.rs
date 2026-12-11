//! One installation-local join identity. This host setting is excluded from
//! replicated Person preferences and survives an interrupted join.

use sea_orm::{ConnectionTrait, DatabaseTransaction, DbErr};
use serde::{Deserialize, Serialize};

use crate::{app_settings::put_row, host_boolean};

const KEY: &str = "prepared_board_join_identity";

#[derive(Deserialize, Serialize)]
struct Preparation {
    source_mac_id: String,
    joining_mac_id: String,
}

pub async fn prepared_board_join_identity(
    database: &impl ConnectionTrait,
    source_mac_id: &str,
) -> Result<Option<String>, DbErr> {
    let Some(row) = host_boolean::read(database, KEY).await? else {
        return Ok(None);
    };
    let preparation: Preparation = serde_json::from_str(&row.value)
        .map_err(|_| DbErr::Custom("invalid prepared Board join identity".into()))?;
    Ok((preparation.source_mac_id == source_mac_id).then_some(preparation.joining_mac_id))
}

pub async fn save_prepared_board_join_identity_in(
    transaction: &DatabaseTransaction,
    source_mac_id: &str,
    joining_mac_id: &str,
) -> Result<(), DbErr> {
    let value = serde_json::to_string(&Preparation {
        source_mac_id: source_mac_id.to_owned(),
        joining_mac_id: joining_mac_id.to_owned(),
    })
    .map_err(|_| DbErr::Custom("could not save prepared Board join identity".into()))?;
    put_row(
        transaction,
        host_boolean::SCOPE,
        KEY,
        &value,
        &host_boolean::now(),
    )
    .await
}
