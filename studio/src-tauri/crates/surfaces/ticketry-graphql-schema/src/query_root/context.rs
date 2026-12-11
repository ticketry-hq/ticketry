use std::sync::Arc;

use sea_orm::EntityTrait;
use seaography::{
    async_graphql::dynamic::FieldValue, BuilderContext, ColumnOptions, EntityColumnId,
    LifecycleHooks, MultiLifecycleHooks,
};
use uuid::Uuid;

use ticketry_entities as entities;
use ticketry_entities::session as terminal_session;
use ticketry_entities::worktree;

pub(super) fn builder_context() -> BuilderContext {
    let mut context = BuilderContext::default();

    let default_entity_type_name = std::mem::replace(
        &mut context.entity_object.type_name,
        Box::new(|_| unreachable!("the default entity type namer was replaced")),
    );
    context.entity_object.type_name = Box::new(move |entity_name| {
        if entity_name == "app_settings" {
            "KeybindingSetting".to_owned()
        } else if entity_name == "ticketry_shiprecords" {
            "ShipRecords".to_owned()
        } else {
            default_entity_type_name(entity_name)
        }
    });
    let default_column_name = std::mem::replace(
        &mut context.entity_object.column_name,
        Box::new(|_, _| unreachable!("the default column namer was replaced")),
    );
    context.entity_object.column_name = Box::new(move |entity_name, column_name| {
        if entity_name == "KeybindingSetting" {
            column_name.to_owned()
        } else {
            default_column_name(entity_name, column_name)
        }
    });

    add_uuid_columns::<entities::project::Entity>(&mut context, [entities::project::Column::Id]);
    add_uuid_columns::<entities::state::Entity>(
        &mut context,
        [
            entities::state::Column::Id,
            entities::state::Column::ProjectId,
        ],
    );
    add_uuid_columns::<entities::issue_type::Entity>(
        &mut context,
        [
            entities::issue_type::Column::Id,
            entities::issue_type::Column::ProjectId,
            entities::issue_type::Column::StartStateId,
        ],
    );
    add_uuid_columns::<entities::issue::Entity>(
        &mut context,
        [
            entities::issue::Column::Id,
            entities::issue::Column::ProjectId,
            entities::issue::Column::IssueTypeId,
            entities::issue::Column::ParentId,
            entities::issue::Column::ModuleId,
            entities::issue::Column::StateId,
            entities::issue::Column::SprintId,
        ],
    );
    add_uuid_columns::<entities::agent_execution::Entity>(
        &mut context,
        [entities::agent_execution::Column::SprintId],
    );
    add_uuid_columns::<entities::sprint::Entity>(
        &mut context,
        [
            entities::sprint::Column::Id,
            entities::sprint::Column::ProjectId,
        ],
    );
    add_uuid_columns::<entities::sprint_goal::Entity>(
        &mut context,
        [
            entities::sprint_goal::Column::Id,
            entities::sprint_goal::Column::SprintId,
        ],
    );
    add_uuid_columns::<entities::sprint_suggestion::Entity>(
        &mut context,
        [
            entities::sprint_suggestion::Column::Id,
            entities::sprint_suggestion::Column::SprintId,
            entities::sprint_suggestion::Column::GoalId,
            entities::sprint_suggestion::Column::IssueId,
            entities::sprint_suggestion::Column::ProposedEpicId,
        ],
    );
    add_uuid_columns::<entities::module_presentation::Entity>(
        &mut context,
        [entities::module_presentation::Column::ModuleId],
    );
    add_uuid_columns::<entities::issue_blocker::Entity>(
        &mut context,
        [
            entities::issue_blocker::Column::FromIssueId,
            entities::issue_blocker::Column::ToIssueId,
        ],
    );
    add_uuid_columns::<entities::attachment::Entity>(
        &mut context,
        [
            entities::attachment::Column::Id,
            entities::attachment::Column::IssueId,
        ],
    );
    add_uuid_columns::<entities::issue_type_transition::Entity>(
        &mut context,
        [
            entities::issue_type_transition::Column::IssueTypeId,
            entities::issue_type_transition::Column::FromStateId,
            entities::issue_type_transition::Column::ToStateId,
        ],
    );
    add_uuid_columns::<entities::launch_binding::Entity>(
        &mut context,
        [
            entities::launch_binding::Column::IssueTypeId,
            entities::launch_binding::Column::StateId,
            entities::launch_binding::Column::ModelId,
            entities::launch_binding::Column::ReasoningId,
        ],
    );
    add_uuid_columns::<entities::provider::Entity>(&mut context, [entities::provider::Column::Id]);
    add_uuid_columns::<entities::agent_model::Entity>(
        &mut context,
        [
            entities::agent_model::Column::Id,
            entities::agent_model::Column::ProviderId,
        ],
    );
    add_uuid_columns::<entities::agent_model_reasoning_level::Entity>(
        &mut context,
        [
            entities::agent_model_reasoning_level::Column::AgentModelId,
            entities::agent_model_reasoning_level::Column::ReasoningLevelId,
        ],
    );
    add_uuid_columns::<entities::reasoning_level::Entity>(
        &mut context,
        [entities::reasoning_level::Column::Id],
    );
    add_uuid_columns::<worktree::Entity>(
        &mut context,
        [
            worktree::Column::Id,
            worktree::Column::TaskId,
            worktree::Column::ProjectId,
            worktree::Column::ModuleId,
        ],
    );
    add_uuid_columns::<terminal_session::Entity>(
        &mut context,
        [
            terminal_session::Column::ProjectId,
            terminal_session::Column::ModuleId,
            terminal_session::Column::TaskId,
        ],
    );
    add_uuid_columns::<ticketry_entities::ship_record::Entity>(
        &mut context,
        [
            ticketry_entities::ship_record::Column::Id,
            ticketry_entities::ship_record::Column::ModuleId,
            ticketry_entities::ship_record::Column::TaskId,
        ],
    );
    add_uuid_columns::<ticketry_entities::graph_run::Entity>(
        &mut context,
        [
            ticketry_entities::graph_run::Column::RootId,
            ticketry_entities::graph_run::Column::ModuleId,
            ticketry_entities::graph_run::Column::ProjectId,
        ],
    );
    add_uuid_columns::<ticketry_entities::stage_pipeline_run::Entity>(
        &mut context,
        [
            ticketry_entities::stage_pipeline_run::Column::IssueId,
            ticketry_entities::stage_pipeline_run::Column::IssueTypeId,
            ticketry_entities::stage_pipeline_run::Column::StateId,
            ticketry_entities::stage_pipeline_run::Column::WorktreeId,
        ],
    );
    add_uuid_columns::<ticketry_entities::BoardModuleFolderPresenceEntity>(
        &mut context,
        [ticketry_entities::BoardModuleFolderPresenceColumn::ModuleId],
    );
    add_uuid_columns::<ticketry_entities::BoardWorktreePresenceEntity>(
        &mut context,
        [
            ticketry_entities::BoardWorktreePresenceColumn::TaskId,
            ticketry_entities::BoardWorktreePresenceColumn::ModuleId,
        ],
    );
    add_app_setting_value_column(&mut context);
    add_ticket_number_column(&mut context);
    add_launch_binding_stage_skills_column(&mut context);
    // Derived, Git-owned, and server-owned Worktree columns are never part of
    // a generated input, whatever the entity's mutation registration is.
    ticketry_workspace_runtime::apply_worktree_column_policy(&mut context);
    // Design Document roots and provenance leave the contract on the entity
    // itself; every remaining adopted column is skipped in generated inputs.
    ticketry_documents::apply_column_policy(&mut context);
    // Terminal writes remain private, but the generated inputs are still
    // denylisted centrally so later registration cannot expose lifecycle data.
    ticketry_terminal::apply_terminal_column_policy(&mut context);
    ticketry_work_management::apply_generated_input_policy(&mut context);
    context.hooks = LifecycleHooks::new(
        MultiLifecycleHooks::default()
            .add(ticketry_terminal::TerminalReadScope)
            .add(ticketry_agent_execution::GraphRunReadScope)
            .add(ticketry_workspace_runtime::ShipRecordReadScope),
    );

    context
}

fn add_ticket_number_column(context: &mut BuilderContext) {
    use sea_orm::sea_query::ValueType;
    use ticketry_entities::{issue, TicketNumber};
    let mut options = ColumnOptions::default();
    options.input_conversion = Some(Arc::new(|value| {
        if value.is_null() {
            return Ok(sea_orm::Value::String(None));
        }
        let number = value.string()?.parse::<TicketNumber>()
            .map_err(|_| seaography::async_graphql::Error::new("Expected a decimal ticket number"))?;
        Ok(number.into())
    }));
    options.output_conversion = Some(Arc::new(|value| {
        <TicketNumber as ValueType>::try_from(value.clone())
            .map(|number| Some(FieldValue::value(number.to_string())))
            .map_err(|_| seaography::async_graphql::Error::new("Invalid stored ticket number"))
    }));
    context.types.column_options.insert(
        EntityColumnId::of::<issue::Entity>(&issue::Column::SequenceId), options,
    );
}

fn add_launch_binding_stage_skills_column(context: &mut BuilderContext) {
    use ticketry_entities::launch_binding;

    let mut options = ColumnOptions::default();
    options.output_type = Some(
        seaography::async_graphql::dynamic::TypeRef::named_nn_list_nn(
            seaography::async_graphql::dynamic::TypeRef::STRING,
        ),
    );
    options.output_conversion = Some(Arc::new(|value| match value {
        sea_orm::Value::Json(Some(value)) => {
            let values = value
                .as_array()
                .ok_or_else(|| seaography::async_graphql::Error::new("expected a JSON array"))?
                .iter()
                .map(|item| {
                    item.as_str().map(str::to_owned).ok_or_else(|| {
                        seaography::async_graphql::Error::new(
                            "expected stage_skills to contain strings",
                        )
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Some(FieldValue::list(
                values.into_iter().map(FieldValue::value),
            )))
        }
        sea_orm::Value::Json(None) => Ok(None),
        value => Err(seaography::async_graphql::Error::new(format!(
            "expected a JSON stage-skills column, received {value:?}"
        ))),
    }));
    context.types.column_options.insert(
        EntityColumnId::of::<launch_binding::Entity>(&launch_binding::Column::StageSkills),
        options,
    );
}

fn add_app_setting_value_column(context: &mut BuilderContext) {
    use ticketry_entities::app_settings;

    let mut options = ColumnOptions::default();
    options.output_type = Some(seaography::async_graphql::dynamic::TypeRef::named_nn(
        context.types.json_type.clone(),
    ));
    options.output_conversion = Some(Arc::new(|value| match value {
        sea_orm::Value::String(Some(value)) => {
            let value = serde_json::from_str(value)
                .map_err(|error| seaography::async_graphql::Error::new(error.to_string()))?;
            let value = seaography::async_graphql::Value::from_json(value)
                .map_err(|error| seaography::async_graphql::Error::new(error.to_string()))?;
            Ok(Some(FieldValue::value(value)))
        }
        sea_orm::Value::String(None) => Ok(None),
        value => Err(seaography::async_graphql::Error::new(format!(
            "expected a JSON string column, received {value:?}"
        ))),
    }));
    context.types.column_options.insert(
        EntityColumnId::of::<app_settings::Entity>(&app_settings::Column::Value),
        options,
    );
}

fn add_uuid_columns<T>(context: &mut BuilderContext, columns: impl IntoIterator<Item = T::Column>)
where
    T: EntityTrait,
{
    for column in columns {
        context
            .types
            .column_options
            .insert(EntityColumnId::of::<T>(&column), uuid_column_options());
    }
}

fn uuid_column_options() -> ColumnOptions {
    let mut options = ColumnOptions::default();
    options.input_conversion = Some(Arc::new(|value| {
        if value.is_null() {
            return Ok(sea_orm::Value::String(None));
        }
        let value = value.string()?;
        let compact = Uuid::parse_str(value)
            .map(|uuid| uuid.simple().to_string())
            .unwrap_or_else(|_| value.to_owned());
        Ok(sea_orm::Value::String(Some(compact)))
    }));
    options.output_conversion = Some(Arc::new(|value| match value {
        sea_orm::Value::String(Some(value)) => {
            let public = Uuid::parse_str(value)
                .map(|uuid| uuid.hyphenated().to_string())
                .unwrap_or_else(|_| value.clone());
            Ok(Some(FieldValue::value(public)))
        }
        sea_orm::Value::String(None) => Ok(None),
        value => Err(seaography::async_graphql::Error::new(format!(
            "expected a string UUID column, received {value:?}"
        ))),
    }));
    options
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_uuid_codec_for_public_worktracker_ids() {
        let context = builder_context();
        let id = EntityColumnId::of::<entities::project::Entity>(&entities::project::Column::Id);

        assert!(context.types.column_options.contains_key(&id));
    }
}
