use sea_orm::{ActiveValue::Set, DatabaseTransaction, EntityTrait, IntoActiveModel};
use seaography::{
    async_graphql::{dynamic::ResolverContext, Error},
    Builder, OperationType,
};
use seaolim::{
    register_restricted_model_mutation, string_argument, ModelWrite, PreparedModelWrite,
    RestrictedModelMutation, RestrictedMutationField, ViewSerializers,
};
use ticketry_entities::{PersonActiveModel, PersonEntity, PersonModel};

use super::assignment::{checked_name, person_identity};

struct UpdatePerson;

#[sea_orm::prelude::async_trait::async_trait]
impl RestrictedModelMutation<PersonEntity, PersonActiveModel> for UpdatePerson {
    async fn prepare(
        &self,
        ctx: &ResolverContext<'_>,
        transaction: &DatabaseTransaction,
    ) -> seaography::async_graphql::Result<PreparedModelWrite<PersonActiveModel, PersonModel>> {
        let id = person_identity(ctx.args.try_get("id")?.string()?)
            .map_err(|error| Error::new(error.to_string()))?;
        let name = checked_name(ctx.args.try_get("name")?.string()?)
            .map_err(|error| Error::new(error.to_string()))?;
        let person = PersonEntity::find_by_id(id)
            .one(transaction)
            .await?
            .ok_or_else(|| Error::new("Person not found."))?;
        let mut person = person.into_active_model();
        person.name = Set(name);
        Ok(PreparedModelWrite::new(ModelWrite::Update(person), ()))
    }
}

pub(crate) fn register(builder: &mut Builder) {
    register_restricted_model_mutation::<PersonEntity, PersonActiveModel, _>(
        builder,
        RestrictedMutationField::new("update_person", OperationType::Update)
            .argument(string_argument("id"))
            .argument(string_argument("name")),
        UpdatePerson,
        ViewSerializers::default(),
    );
}
