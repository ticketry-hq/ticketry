use sea_orm::DatabaseTransaction;
use seaography::{
    async_graphql::dynamic::{InputValue, ResolverContext, TypeRef},
    Builder, OperationType,
};
use seaolim::{
    register_restricted_model_mutation, PreparedModelWrite, RestrictedModelMutation,
    RestrictedMutationField, ViewSerializers, WritePermit,
};

use crate::{background_setting, entities::app_settings, host_boolean};

struct UpdateBackground;
struct NotifyDesktop;

impl WritePermit for NotifyDesktop {
    fn committed(self: Box<Self>) {
        background_setting::notify_background_preference_changed();
    }
}

#[sea_orm::prelude::async_trait::async_trait]
impl RestrictedModelMutation<app_settings::Entity, app_settings::ActiveModel> for UpdateBackground {
    async fn prepare(
        &self,
        ctx: &ResolverContext<'_>,
        transaction: &DatabaseTransaction,
    ) -> seaography::async_graphql::Result<
        PreparedModelWrite<app_settings::ActiveModel, app_settings::Model>,
    > {
        let enabled = ctx.args.try_get("enabled")?.boolean()?;
        let write = host_boolean::prepare(transaction, background_setting::KEY, enabled).await?;
        Ok(PreparedModelWrite::new(write, NotifyDesktop))
    }
}

pub(super) fn register(builder: &mut Builder) {
    register_restricted_model_mutation::<app_settings::Entity, app_settings::ActiveModel, _>(
        builder,
        RestrictedMutationField::new("update_background_setting", OperationType::Update).argument(
            InputValue::new("enabled", TypeRef::named_nn(TypeRef::BOOLEAN)),
        ),
        UpdateBackground,
        ViewSerializers::default(),
    );
}
