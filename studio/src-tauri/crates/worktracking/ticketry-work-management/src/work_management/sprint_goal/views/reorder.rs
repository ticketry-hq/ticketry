//! Prepare a complete sprint goal ordering using the existing model set seam.

use std::collections::HashMap;

use sea_orm::{ColumnTrait, DatabaseTransaction, EntityTrait, IntoActiveModel, QueryFilter, Set};
use seaography::{
    async_graphql::{
        dynamic::{InputValue, ResolverContext, TypeRef},
        Result,
    },
    Builder, OperationType,
};
use seaolim::{
    register_restricted_model_set_mutation, string_argument, ModelSetWrite, PreparedModelSet,
    RestrictedModelSetMutation, RestrictedMutationField, ViewSerializers,
};
use ticketry_entities::sprint_goal;

use super::goal_write::prepare_sprint;
use crate::work_management::{
    commands::{database_uuid, CommandError},
    graphql::{command_error, require_command_database},
    write_reservation::ReservedWrite,
};

struct ReorderSprintGoals;

#[sea_orm::prelude::async_trait::async_trait]
impl RestrictedModelSetMutation<sprint_goal::Entity, sprint_goal::ActiveModel>
    for ReorderSprintGoals
{
    async fn prepare(
        &self,
        ctx: &ResolverContext<'_>,
        transaction: &DatabaseTransaction,
    ) -> Result<PreparedModelSet<sprint_goal::ActiveModel, sprint_goal::Model>> {
        require_command_database(ctx)?;
        let sprint_id = database_uuid(ctx.args.try_get("sprint_id")?.string()?, "sprint_id")
            .map_err(command_error)?;
        let ids = ctx
            .args
            .try_get("ordered_ids")?
            .list()?
            .iter()
            .map(|value| database_uuid(value.string()?, "ordered_ids").map_err(command_error))
            .collect::<Result<Vec<_>>>()?;
        prepare_sprint(transaction, &sprint_id)
            .await
            .map_err(command_error)?;
        let mut current = sprint_goal::Entity::find()
            .filter(sprint_goal::Column::SprintId.eq(&sprint_id))
            .all(transaction)
            .await?
            .into_iter()
            .map(|row| (row.id.clone(), row))
            .collect::<HashMap<_, _>>();
        let invalid = || {
            command_error(CommandError::field(
                "ordered_ids",
                "Choose each goal belonging to this sprint exactly once.",
            ))
        };
        if ids.len() != current.len() {
            return Err(invalid());
        }
        let mut writes = Vec::with_capacity(ids.len());
        for (index, id) in ids.into_iter().enumerate() {
            let model = current.remove(&id).ok_or_else(invalid)?;
            let position = i32::try_from(index + 1).map_err(|_| invalid())?;
            let mut active_model = model.clone().into_active_model();
            active_model.position = Set(position);
            writes.push(ModelSetWrite::Update {
                model,
                active_model,
            });
        }
        ticketry_board_sync::stage_integer_order(
            transaction,
            ticketry_board_sync::IntegerOrder::SprintGoals,
            writes.len(),
        )
        .await?;
        Ok(PreparedModelSet::new(writes, ()))
    }
}

pub(super) fn register(builder: &mut Builder) {
    register_restricted_model_set_mutation::<sprint_goal::Entity, sprint_goal::ActiveModel, _>(
        builder,
        RestrictedMutationField::new("reorder_sprint_goals", OperationType::Update)
            .argument(string_argument("sprint_id"))
            .argument(InputValue::new(
                "ordered_ids",
                TypeRef::named_nn_list_nn(TypeRef::STRING),
            ))
            .hook_owns_authorization(),
        ReservedWrite(ReorderSprintGoals),
        ViewSerializers::default(),
    );
}
