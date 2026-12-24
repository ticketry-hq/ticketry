//! Bind existing AppSettings keys to the Person of this Mac. The client
//! supplies only the preference value, through its existing fixed-key write.

use sea_orm::ConnectionTrait;

use crate::{SettingKey, SettingScope, SettingsPersistenceError};

use super::actor::local_board_actor;

pub(crate) const KEYBINDINGS: &str = "keybindings";
pub(crate) const INSTANT_LAUNCH: &str = "instant_launch";
pub(crate) const PROVIDER_ACTIVATION: &str = "provider_activation";
pub(crate) const GLOBAL_LAUNCH_DEFAULT: &str = "global_launch_default";
pub(crate) const LAUNCH_CHOICES: &str = "launch_choices";
pub(crate) const RESUME_POINT: &str = "resume_point";

/// The transport uses this allowlist for both capture and apply. Every other
/// AppSettings key remains private to the backend that stores it.
pub const PERSONAL_PREFERENCE_KEYS: &[&str] = &[
    KEYBINDINGS,
    INSTANT_LAUNCH,
    PROVIDER_ACTIVATION,
    GLOBAL_LAUNCH_DEFAULT,
    RESUME_POINT,
    LAUNCH_CHOICES,
];

pub(crate) async fn owner_scope(
    database: &impl ConnectionTrait,
) -> Result<Option<SettingScope>, SettingsPersistenceError> {
    local_board_actor(database)
        .await?
        .map(|actor| scope_for(&actor.person_id))
        .transpose()
}

pub(super) fn scope_for(person_id: &str) -> Result<SettingScope, SettingsPersistenceError> {
    SettingScope::new(format!("person:{person_id}"))
}

pub(crate) async fn fixed_identity(
    database: &impl ConnectionTrait,
    legacy_scope: &str,
    key: &str,
) -> Result<(SettingScope, SettingKey), SettingsPersistenceError> {
    let scope = owner_scope(database)
        .await?
        .unwrap_or(SettingScope::new(legacy_scope)?);
    Ok((scope, SettingKey::new(key)?))
}
