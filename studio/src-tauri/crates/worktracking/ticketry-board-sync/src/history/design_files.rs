//! Project file conflicts using the same causal episodes as ticket fields.

use std::collections::BTreeSet;

use sea_orm::{ConnectionTrait, DbBackend, DbErr, EntityTrait, Statement};
use ticketry_entities::issue;
use ticketry_runs::StatusEventRepository;

use crate::{apply::ApplyPermit, blob_store::valid_digest};

pub(crate) async fn refresh(
    permit: &ApplyPermit<'_>,
    events: &StatusEventRepository,
    file_id: &str,
    ticket_id: &str,
    relative_path: &str,
) -> Result<(), DbErr> {
    let Some(ticket) = issue::Entity::find_by_id(ticket_id)
        .one(permit.transaction())
        .await?
    else {
        return Ok(());
    };
    let field = format!("design_file:{relative_path}");
    let entries = super::settlements::project_file(permit, &ticket, file_id, &field).await?;
    for entry in &entries {
        let Some(digest) = entry
            .replaced_value
            .as_str()
            .filter(|digest| valid_digest(digest))
        else {
            continue;
        };
        // The first observation starts the retention period. A re-delivered
        // or recomputed entry cannot extend it on every later exchange.
        permit.transaction().execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            format!(
                "INSERT OR IGNORE INTO board_design_file_retention(entry_id, content_digest, retain_until)
                 SELECT ?, ?, ({wall} / 1000) + {retention} FROM board_sync_clock WHERE singleton = 1",
                wall = crate::clock::WALL_MILLIS,
                retention = crate::expire_design_files::RETENTION_SECONDS,
            ),
            [entry.id.as_str().into(), digest.into()],
        )).await?;
    }
    super::replace_projection(permit, events, &ticket.id, BTreeSet::from([field]), entries).await
}
