use sea_orm::{DatabaseTransaction, DbErr, EntityTrait};
use serde_json::json;
use ticketry_entities::issue;
use ticketry_runs::{NewStatusEvent, StatusEventRepository};

/// The one `attachments.changed` status fact, shared by local attachment
/// writes and the sync applier. Studio reads the attachment collection via the
/// existing generated query, so neither file paths nor bytes enter the feed.
const ATTACHMENTS_CHANGED: &str = "attachments.changed";
const PAYLOAD_VERSION: i32 = 1;

/// Append the fact for one ticket inside the caller's transaction.
pub async fn append_attachments_changed(
    transaction: &DatabaseTransaction,
    events: &StatusEventRepository,
    project: &str,
    ticket: &str,
) -> Result<(), DbErr> {
    events
        .append(
            transaction,
            NewStatusEvent {
                event_id: &uuid::Uuid::new_v4().simple().to_string(),
                project_id: project,
                event_kind: ATTACHMENTS_CHANGED,
                payload_version: PAYLOAD_VERSION,
                subject_kind: "work_item",
                subject_id: ticket,
                agent_run_id: None,
                automation_attempt_id: None,
                work_item_id: Some(ticket),
                payload: &json!({ "workItemId": ticket }),
            },
        )
        .await
        .map(|_| ())
        .map_err(|error| DbErr::Custom(error.to_string()))
}

/// One fact per affected ticket received from another Mac.
pub(crate) async fn publish(
    transaction: &DatabaseTransaction,
    events: &StatusEventRepository,
    ticket: &str,
) -> Result<(), DbErr> {
    let Some(ticket) = issue::Entity::find_by_id(ticket).one(transaction).await? else {
        // A ticket delete already publishes its own ordinary status fact.
        return Ok(());
    };
    append_attachments_changed(transaction, events, &ticket.project_id, &ticket.id).await
}
