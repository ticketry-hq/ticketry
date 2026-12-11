//! `delete_attachment`: the restricted Attachment delete.
//!
//! Seaography's generated delete takes an optional filter that can remove many
//! rows and runs no hook inside its transaction, so it cannot bind one
//! identity or append the `attachments.changed` fact atomically with the
//! delete. This view keeps the generated mutators private and deletes one
//! concrete row through seaolim's restricted model write; the domain step
//! lives in `commands::attachments::prepare_delete`.

use sea_orm::{DatabaseTransaction, IntoActiveModel};
use seaography::{
    async_graphql::{dynamic::ResolverContext, Result},
    Builder, OperationType,
};
use seaolim::{
    register_restricted_model_mutation, string_argument, ModelWrite, PreparedModelWrite,
    RestrictedModelMutation, RestrictedMutationField, ViewSerializers, WritePermit,
};
use ticketry_entities::attachment;

use super::{command_error, require_command_database};
use crate::work_management::{
    commands::{attachments, status_facts::WorkFactRecorder},
    write_reservation::ReservedWrite,
};

struct DeleteAttachment;

#[sea_orm::prelude::async_trait::async_trait]
impl RestrictedModelMutation<attachment::Entity, attachment::ActiveModel> for DeleteAttachment {
    async fn prepare(
        &self,
        ctx: &ResolverContext<'_>,
        transaction: &DatabaseTransaction,
    ) -> Result<PreparedModelWrite<attachment::ActiveModel, attachment::Model>> {
        require_command_database(ctx)?;
        let facts = ctx.data_opt::<WorkFactRecorder>().cloned();
        let row = attachments::prepare_delete(
            transaction,
            ctx.args.try_get("id")?.string()?,
            facts.as_ref(),
        )
        .await
        .map_err(command_error)?;
        let write = match row {
            Some(model) => ModelWrite::Delete {
                active_model: model.clone().into_active_model(),
                model,
            },
            None => ModelWrite::Noop,
        };
        let permit: Box<dyn WritePermit> = match facts {
            Some(facts) => Box::new(facts),
            None => Box::new(()),
        };
        Ok(PreparedModelWrite { write, permit })
    }
}

pub(super) fn register(builder: &mut Builder) {
    register_restricted_model_mutation::<attachment::Entity, attachment::ActiveModel, _>(
        builder,
        RestrictedMutationField::new("delete_attachment", OperationType::Delete)
            .argument(string_argument("id"))
            .hook_owns_authorization()
            .returns_boolean(),
        ReservedWrite(DeleteAttachment),
        ViewSerializers::default(),
    );
}
