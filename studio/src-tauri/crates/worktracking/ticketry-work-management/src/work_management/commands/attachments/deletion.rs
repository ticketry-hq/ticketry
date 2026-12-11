use sea_orm::{DatabaseTransaction, EntityTrait};
use ticketry_entities::{attachment, issue};

use super::{database_uuid, CommandError};
use crate::work_management::commands::status_facts::WorkFactRecorder;

/// Prepare the removal of one attachment record inside the caller's write
/// transaction, and record its `attachments.changed` fact there.
///
/// The record owns its reference, not the bytes: other records can point at
/// the same digest, and a ticket deleted on this Mac can be restored by a peer
/// that had not seen the delete, so removal never unlinks a blob. Board sync
/// captures the row delete as a tombstone from the same transaction.
///
/// An attachment that no longer exists prepares nothing.
pub(crate) async fn prepare_delete(
    transaction: &DatabaseTransaction,
    id: &str,
    facts: Option<&WorkFactRecorder>,
) -> Result<Option<attachment::Model>, CommandError> {
    let id = database_uuid(id, "id")?;
    let Some(row) = attachment::Entity::find_by_id(&id).one(transaction).await? else {
        return Ok(None);
    };
    let ticket = issue::Entity::find_by_id(&row.issue_id)
        .one(transaction)
        .await?
        .ok_or_else(|| CommandError::NotFound("Work item not found.".into()))?;
    if let Some(facts) = facts {
        facts
            .record_attachment_change(transaction, &ticket.project_id, &ticket.id)
            .await?;
    }
    Ok(Some(row))
}
