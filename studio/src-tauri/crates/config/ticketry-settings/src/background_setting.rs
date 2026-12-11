use std::sync::LazyLock;

use sea_orm::{ConnectionTrait, DatabaseTransaction, DbErr};

use crate::{entities::app_settings, host_boolean};

pub(crate) const KEY: &str = "keep_running_in_background";

static CHANGES: LazyLock<tokio::sync::watch::Sender<()>> =
    LazyLock::new(|| tokio::sync::watch::channel(()).0);

pub(crate) async fn read(
    database: &impl ConnectionTrait,
) -> Result<Option<app_settings::Model>, DbErr> {
    host_boolean::read(database, KEY).await
}

pub async fn load_background_setting(database: &impl ConnectionTrait) -> Result<bool, DbErr> {
    host_boolean::preference(database, KEY).await
}

/// Enables background operation in the same transaction that activates sharing.
pub async fn enable_background_for_board(transaction: &DatabaseTransaction) -> Result<(), DbErr> {
    host_boolean::save(transaction, KEY, true).await
}

/// Called only after committing a change to the host's setting.
pub fn notify_background_preference_changed() {
    CHANGES.send_replace(());
}

pub fn watch_background_preference() -> tokio::sync::watch::Receiver<()> {
    CHANGES.subscribe()
}
