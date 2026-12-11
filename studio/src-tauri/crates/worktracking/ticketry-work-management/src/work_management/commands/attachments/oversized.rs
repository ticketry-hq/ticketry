//! The history line for an attachment that stays on this Mac.
//!
//! A file over the board file limit is not synced. Like an oversized design
//! file, it gets one `file_too_large` line naming the file, its size, and the
//! Mac and Person it stayed with; the line itself is board history and syncs.

use sea_orm::{ActiveModelTrait, DatabaseTransaction, EntityTrait};
use serde_json::json;
use ticketry_entities::{
    attachment, TicketHistoryActiveModel, TicketHistoryEntity, TicketHistoryEntry,
};

use super::CommandError;

/// The field prefix Studio reads to name an attachment in a history line.
const FIELD_PREFIX: &str = "attachment:";

/// Record the line once per attachment and Mac. Returns whether a line was
/// added. Without a shared board nothing syncs, so nothing is recorded; the
/// startup backfill records it once the board is shared.
pub(super) async fn record(
    transaction: &DatabaseTransaction,
    row: &attachment::Model,
    project: &str,
    size: u64,
) -> Result<bool, CommandError> {
    let Some(actor) = ticketry_settings::local_board_actor(transaction).await? else {
        return Ok(false);
    };
    let key = json!(["oversized-attachment", row.id, actor.mac_id]);
    let id = uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_OID, key.to_string().as_bytes())
        .simple()
        .to_string();
    if TicketHistoryEntity::find_by_id(&id)
        .one(transaction)
        .await?
        .is_some()
    {
        return Ok(false);
    }
    let entry: TicketHistoryActiveModel = TicketHistoryEntry {
        id,
        issue_id: row.issue_id.clone(),
        project_id: project.to_owned(),
        kind: "file_too_large".into(),
        occurred_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        field: format!("{FIELD_PREFIX}{}", row.filename),
        winning_value: json!(size),
        replaced_value: serde_json::Value::Null,
        winning_mac_id: Some(actor.mac_id),
        replaced_mac_id: None,
        winning_mac_name: Some(actor.mac_name),
        replaced_mac_name: None,
        winning_person_label: Some(actor.person_name),
        replaced_person_label: None,
    }
    .into();
    entry.reset_all().insert(transaction).await?;
    Ok(true)
}
