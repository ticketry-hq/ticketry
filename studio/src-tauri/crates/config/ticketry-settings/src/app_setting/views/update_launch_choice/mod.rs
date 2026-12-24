use sea_orm::{
    prelude::DateTimeUtc, ActiveValue::Set, DatabaseTransaction, EntityTrait, IntoActiveModel,
};
use seaography::{
    async_graphql::{
        dynamic::{InputValue, ResolverContext, TypeRef},
        Error,
    },
    Builder, OperationType,
};
use seaolim::{
    register_restricted_model_mutation, ModelWrite, PreparedModelWrite, RestrictedModelMutation,
    RestrictedMutationField, ViewSerializers,
};

use crate::{entities::app_settings, launch_choices, schema::settings_error};

struct UpdateLaunchChoice;

#[sea_orm::prelude::async_trait::async_trait]
impl RestrictedModelMutation<app_settings::Entity, app_settings::ActiveModel>
    for UpdateLaunchChoice
{
    async fn prepare(
        &self,
        ctx: &ResolverContext<'_>,
        transaction: &DatabaseTransaction,
    ) -> seaography::async_graphql::Result<
        PreparedModelWrite<app_settings::ActiveModel, app_settings::Model>,
    > {
        let target = ctx.args.try_get("target")?.string()?.to_owned();
        let change = ctx
            .args
            .get("value")
            .map(|value| value.deserialize::<serde_json::Value>())
            .transpose()?
            .unwrap_or(serde_json::Value::Null);
        let (scope, key) = launch_choices::identity(transaction)
            .await
            .map_err(|error| settings_error(error, "The choice could not be saved."))?;
        let updated_at = DateTimeUtc::from(std::time::SystemTime::now()).to_rfc3339();
        let existing = app_settings::Entity::find_by_id((scope.clone(), key.clone()))
            .one(transaction)
            .await?;
        // One target changes; the choices saved for everything else stay.
        let value = existing
            .as_ref()
            .map(|row| launch_choices::decode(&row.value))
            .unwrap_or_default()
            .with(&target, change)
            .ok_or_else(|| Error::new("This choice of model and Mac is not valid."))?;
        let value = serde_json::to_string(&value)
            .map_err(|error| settings_error(error.into(), "The choice could not be saved."))?;
        let write = if let Some(existing) = existing {
            let mut active = existing.into_active_model();
            active.value = Set(value);
            active.updated_at = Set(updated_at);
            ModelWrite::Update(active)
        } else {
            ModelWrite::Insert(app_settings::ActiveModel {
                scope: Set(scope),
                key: Set(key),
                value: Set(value),
                updated_at: Set(updated_at),
            })
        };
        Ok(PreparedModelWrite::new(write, ()))
    }
}

pub(super) fn register(builder: &mut Builder) {
    register_restricted_model_mutation::<app_settings::Entity, app_settings::ActiveModel, _>(
        builder,
        RestrictedMutationField::new("update_launch_choice_setting", OperationType::Update)
            .argument(InputValue::new(
                "target",
                TypeRef::named_nn(TypeRef::STRING),
            ))
            .argument(InputValue::new(
                "value",
                TypeRef::named(builder.context.types.json_type.clone()),
            )),
        UpdateLaunchChoice,
        ViewSerializers::default(),
    );
}
