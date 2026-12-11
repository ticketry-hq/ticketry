use std::time::{SystemTime, UNIX_EPOCH};

use sea_orm::{ActiveValue::Set, DatabaseTransaction, EntityTrait, IntoActiveModel};
use seaography::{
    async_graphql::{
        dynamic::{InputValue, ResolverContext, TypeRef},
        Error, ErrorExtensions,
    },
    Builder, OperationType,
};
use seaolim::{
    register_restricted_model_mutation, ModelWrite, PreparedModelWrite, RestrictedModelMutation,
    RestrictedMutationField, ViewSerializers,
};

use crate::{
    entities::app_settings,
    instant_launch::{self, InstantLaunchSettings, MAX_INITIAL_PROMPT_CHARACTERS},
    schema::settings_error,
    SettingsPersistenceError,
};

struct UpdateInstantLaunch;

#[sea_orm::prelude::async_trait::async_trait]
impl RestrictedModelMutation<app_settings::Entity, app_settings::ActiveModel>
    for UpdateInstantLaunch
{
    async fn prepare(
        &self,
        ctx: &ResolverContext<'_>,
        transaction: &DatabaseTransaction,
    ) -> seaography::async_graphql::Result<
        PreparedModelWrite<app_settings::ActiveModel, app_settings::Model>,
    > {
        let initial_prompt = ctx.args.try_get("initial_prompt")?.string()?.to_owned();
        let auto_close = ctx.args.try_get("auto_close")?.boolean()?;
        if initial_prompt.chars().count() > MAX_INITIAL_PROMPT_CHARACTERS {
            return Err(invalid(
                "initial_prompt",
                format!(
                    "The Instant initial prompt must be at most {MAX_INITIAL_PROMPT_CHARACTERS} characters."
                ),
            ));
        }
        let requested_host = requested_default_host(ctx)?;
        let (scope, key) = instant_launch::fixed_identity(transaction)
            .await
            .map_err(|error| settings_error(error, "Instant settings could not be saved."))?;
        let existing =
            app_settings::Entity::find_by_id((scope.as_str().to_owned(), key.as_str().to_owned()))
                .one(transaction)
                .await
                .map_err(|error| {
                    settings_error(
                        SettingsPersistenceError::from(error),
                        "Instant settings could not be saved.",
                    )
                })?;
        // An omitted host keeps the stored one, so a prompt save never moves it.
        let default_host = requested_host.unwrap_or_else(|| {
            existing
                .as_ref()
                .and_then(|row| instant_launch::decode(&row.value))
                .unwrap_or_default()
                .default_host
        });
        let settings = InstantLaunchSettings::new(initial_prompt, auto_close, default_host)
            .ok_or_else(|| {
                invalid(
                    "default_host",
                    "The default host must be terminal or t3_thread.".to_owned(),
                )
            })?;
        let encoded = serde_json::to_string(&settings).map_err(|error| {
            settings_error(
                SettingsPersistenceError::from(error),
                "Instant settings could not be saved.",
            )
        })?;
        let updated_at = now();
        let write = match existing {
            Some(model) => {
                let mut active = model.into_active_model();
                active.value = Set(encoded);
                active.updated_at = Set(updated_at);
                ModelWrite::Update(active)
            }
            None => ModelWrite::Insert(app_settings::ActiveModel {
                scope: Set(scope.as_str().to_owned()),
                key: Set(key.as_str().to_owned()),
                value: Set(encoded),
                updated_at: Set(updated_at),
            }),
        };
        Ok(PreparedModelWrite::new(write, ()))
    }
}

pub(super) fn register(builder: &mut Builder) {
    register_restricted_model_mutation::<app_settings::Entity, app_settings::ActiveModel, _>(
        builder,
        RestrictedMutationField::new("update_instant_launch_setting", OperationType::Update)
            .argument(InputValue::new(
                "initial_prompt",
                TypeRef::named_nn(TypeRef::STRING),
            ))
            .argument(InputValue::new(
                "auto_close",
                TypeRef::named_nn(TypeRef::BOOLEAN),
            ))
            // Optional: omitted keeps the stored host; an explicit null is refused.
            .argument(InputValue::new(
                "default_host",
                TypeRef::named(TypeRef::STRING),
            )),
        UpdateInstantLaunch,
        ViewSerializers::default(),
    );
}

/// The host the caller asked for: `None` when omitted, an error for null.
fn requested_default_host(
    ctx: &ResolverContext<'_>,
) -> seaography::async_graphql::Result<Option<String>> {
    let Some(value) = ctx.args.get("default_host") else {
        return Ok(None);
    };
    if value.is_null() {
        return Err(invalid(
            "default_host",
            "The default host cannot be null; omit it to keep the saved host.".to_owned(),
        ));
    }
    Ok(Some(value.string()?.to_owned()))
}

fn invalid(field: &'static str, message: String) -> Error {
    Error::new(message)
        .extend_with(|_, extension| extension.set("code", "instant_launch_setting_invalid"))
        .extend_with(move |_, extension| extension.set("field", field))
}

fn now() -> String {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("the system clock predates the Unix epoch");
    sea_orm::prelude::DateTimeUtc::from_timestamp(elapsed.as_secs() as i64, elapsed.subsec_nanos())
        .expect("the system clock is outside SQLite's datetime range")
        .to_rfc3339()
}
