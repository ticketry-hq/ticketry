use sea_orm::DatabaseTransaction;
use seaography::{
    async_graphql::dynamic::{InputValue, ResolverContext, TypeRef},
    Builder, OperationType,
};
use seaolim::{
    register_restricted_model_mutation, PreparedModelWrite, RestrictedModelMutation,
    RestrictedMutationField, ViewSerializers,
};

use crate::{entities::app_settings, host_boolean, remote_launch_setting};

struct UpdateRemoteLaunch;

#[sea_orm::prelude::async_trait::async_trait]
impl RestrictedModelMutation<app_settings::Entity, app_settings::ActiveModel>
    for UpdateRemoteLaunch
{
    async fn prepare(
        &self,
        ctx: &ResolverContext<'_>,
        transaction: &DatabaseTransaction,
    ) -> seaography::async_graphql::Result<
        PreparedModelWrite<app_settings::ActiveModel, app_settings::Model>,
    > {
        let enabled = ctx.args.try_get("enabled")?.boolean()?;
        let write = host_boolean::prepare(transaction, remote_launch_setting::KEY, enabled).await?;
        Ok(PreparedModelWrite::new(write, ()))
    }
}

pub(super) fn register(builder: &mut Builder) {
    register_restricted_model_mutation::<app_settings::Entity, app_settings::ActiveModel, _>(
        builder,
        RestrictedMutationField::new("update_remote_launch_setting", OperationType::Update)
            .argument(InputValue::new(
                "enabled",
                TypeRef::named_nn(TypeRef::BOOLEAN),
            )),
        UpdateRemoteLaunch,
        ViewSerializers::default(),
    );
}
