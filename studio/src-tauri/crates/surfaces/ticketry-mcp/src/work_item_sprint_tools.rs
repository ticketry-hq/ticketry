//! Sprint argument presence and the committed WorkItem membership projection.

use super::{public_id::hyphenate, tool_surface::PatchInput, work_facts::work_facts};
use sea_orm::{DatabaseConnection, EntityTrait};
use serde_json::{json, Value};
use ticketry_entities::{issue, sprint};
use ticketry_work_management::{update_work_item_sprint, CommandError, PatchValue, SprintSelector};

pub(super) fn selector(input: PatchInput<String>) -> Option<SprintSelector> {
    match input {
        PatchInput::Omitted | PatchInput::Null => None,
        PatchInput::Value(value) if value == "current" => Some(SprintSelector::Current),
        PatchInput::Value(value) if value == "next" => Some(SprintSelector::Next),
        PatchInput::Value(value) => Some(SprintSelector::Explicit(value)),
    }
}

pub(super) async fn update_sprint(
    database: &DatabaseConnection,
    task_id: &str,
    key: &str,
    input: PatchInput<String>,
) -> Result<Value, CommandError> {
    let patch = match input {
        PatchInput::Omitted => PatchValue::Unset,
        PatchInput::Null => PatchValue::Null,
        value => PatchValue::Value(selector(value).expect("a sprint value has a selector")),
    };
    update_work_item_sprint(
        database,
        task_id,
        patch,
        work_facts(database).await.as_ref(),
    )
    .await?;
    Ok(
        json!({"ok": true, "task_id": task_id, "key": key, "updated_fields": ["sprint"],
        "sprint": assigned_sprint(database, task_id).await?}),
    )
}

pub(super) async fn assigned_sprint(
    database: &DatabaseConnection,
    task_id: &str,
) -> Result<Value, CommandError> {
    let (_, sprint) = issue::Entity::find_by_id(task_id.replace('-', ""))
        .find_also_related(sprint::Entity)
        .one(database)
        .await?
        .ok_or_else(|| CommandError::NotFound("Work item not found.".into()))?;
    Ok(sprint.map_or(Value::Null, |sprint| {
        json!({
            "id": hyphenate(&sprint.id), "name": sprint.name, "status": sprint.status,
        })
    }))
}
