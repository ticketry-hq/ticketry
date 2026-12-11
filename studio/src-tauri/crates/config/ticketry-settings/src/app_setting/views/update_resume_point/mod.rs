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

use crate::{entities::app_settings, resume_point, schema::settings_error};

struct UpdateResumePoint;

#[sea_orm::prelude::async_trait::async_trait]
impl RestrictedModelMutation<app_settings::Entity, app_settings::ActiveModel>
    for UpdateResumePoint
{
    async fn prepare(
        &self,
        ctx: &ResolverContext<'_>,
        transaction: &DatabaseTransaction,
    ) -> seaography::async_graphql::Result<
        PreparedModelWrite<app_settings::ActiveModel, app_settings::Model>,
    > {
        let value = ctx
            .args
            .try_get("value")?
            .deserialize::<serde_json::Value>()?;
        if !resume_point::valid(&value) {
            return Err(Error::new("The Resume point contains invalid navigation."));
        }
        let (scope, key) = resume_point::identity(transaction)
            .await
            .map_err(|error| settings_error(error, "The Resume point could not be saved."))?;
        let updated_at = DateTimeUtc::from(std::time::SystemTime::now()).to_rfc3339();
        let value = value.to_string();
        let write = if let Some(existing) =
            app_settings::Entity::find_by_id((scope.clone(), key.clone()))
                .one(transaction)
                .await?
        {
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
        RestrictedMutationField::new("update_resume_point_setting", OperationType::Update)
            .argument(InputValue::new(
                "value",
                TypeRef::named_nn(builder.context.types.json_type.clone()),
            )),
        UpdateResumePoint,
        ViewSerializers::default(),
    );
}
