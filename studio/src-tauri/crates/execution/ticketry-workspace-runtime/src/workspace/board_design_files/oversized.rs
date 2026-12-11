//! A design file over the board size limit stays on this Mac. Record it
//! once per ticket, path and Mac in ticket history.

use sea_orm::{ActiveModelTrait, DatabaseConnection, EntityTrait};
use serde_json::json;
use ticketry_entities::{TicketHistoryActiveModel, TicketHistoryEntity, TicketHistoryEntry};
use ticketry_runs::{NewStatusEvent, RunsServices};
use ticketry_settings::BoardActor;

pub(super) async fn record(
    database: &DatabaseConnection,
    actor: &BoardActor,
    project: &str,
    ticket: &str,
    path: &str,
    size: u64,
) -> Result<(), sea_orm::DbErr> {
    let key = json!(["oversized-design-file", ticket, path, actor.mac_id]);
    let id = uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_OID, key.to_string().as_bytes())
        .simple()
        .to_string();
    if TicketHistoryEntity::find_by_id(&id)
        .one(database)
        .await?
        .is_some()
    {
        return Ok(());
    }
    let transaction = ticketry_work_management::begin_write(database).await?;
    if TicketHistoryEntity::find_by_id(&id)
        .one(&transaction)
        .await?
        .is_some()
    {
        return Ok(());
    }
    let entry: TicketHistoryActiveModel = TicketHistoryEntry {
        id,
        issue_id: ticket.to_owned(),
        project_id: project.to_owned(),
        kind: "file_too_large".into(),
        occurred_at: chrono::Utc::now().to_rfc3339(),
        field: format!("design_file:{path}"),
        winning_value: json!(size),
        replaced_value: serde_json::Value::Null,
        winning_mac_id: Some(actor.mac_id.clone()),
        replaced_mac_id: None,
        winning_mac_name: Some(actor.mac_name.clone()),
        replaced_mac_name: None,
        winning_person_label: Some(actor.person_name.clone()),
        replaced_person_label: None,
    }
    .into();
    entry.reset_all().insert(&transaction).await?;
    let services = RunsServices::new(database.clone());
    let events = services.outbox().events();
    events.append(&transaction, NewStatusEvent {
        event_id: &uuid::Uuid::new_v4().simple().to_string(),
        project_id: project,
        event_kind: "work_item.changed",
        payload_version: 1,
        subject_kind: "work_item",
        subject_id: ticket,
        agent_run_id: None,
        automation_attempt_id: None,
        work_item_id: Some(ticket),
        payload: &json!({ "workItemId": ticket, "projectId": project, "historyChanged": true }),
    }).await.map_err(|error| sea_orm::DbErr::Custom(error.to_string()))?;
    transaction.commit().await?;
    events.wake_committed();
    Ok(())
}
