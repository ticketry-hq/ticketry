use sea_orm::{ConnectionTrait, DatabaseTransaction, DbErr};

use crate::host_boolean;

pub(crate) const KEY: &str = "accepts_remote_launches";

pub async fn accepts_remote_launches(database: &impl ConnectionTrait) -> Result<bool, DbErr> {
    host_boolean::preference(database, KEY).await
}

pub async fn set_remote_launch_preference_in(
    transaction: &DatabaseTransaction,
    enabled: bool,
) -> Result<(), DbErr> {
    host_boolean::save(transaction, KEY, enabled).await
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RemoteLaunchRefusal {
    NotAccepted,
    PreferenceUnavailable,
}

impl RemoteLaunchRefusal {
    pub fn code(self) -> &'static str {
        match self {
            Self::NotAccepted => "remote_launch_not_accepted",
            Self::PreferenceUnavailable => "remote_launch_preference_unavailable",
        }
    }
}

/// Destination-side admission for a new remote launch only.
pub async fn require_remote_launch_consent(
    database: &impl ConnectionTrait,
) -> Result<(), RemoteLaunchRefusal> {
    match accepts_remote_launches(database).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(RemoteLaunchRefusal::NotAccepted),
        Err(_) => Err(RemoteLaunchRefusal::PreferenceUnavailable),
    }
}
