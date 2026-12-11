//! Ticket and design-file writes feed History, so only a write that forms a
//! singleton episode is released.
//!
//! A write is a singleton when, for every field it carries, each other held
//! write of that field on the same row is causally comparable with it. Its
//! episode then yields no History entry, every later write already knows it,
//! and removing it never changes which writes join an episode. Writes in a
//! genuinely concurrent episode stay.

use std::collections::BTreeMap;

use sea_orm::{ConnectionTrait, DbErr};

use crate::{change::Change, history::Write};

/// The row each write belongs to: its table and its journal row id.
type RowKey = (String, String);

/// Held writes per row, loaded once per round.
#[derive(Default)]
pub(super) struct Rows(BTreeMap<RowKey, Option<Vec<Write>>>);

impl Rows {
    /// Whether `change` can be released without changing History.
    pub(super) async fn releasable(
        &mut self,
        db: &impl ConnectionTrait,
        change: &Change,
    ) -> Result<bool, DbErr> {
        let key = (change.table_name.clone(), change.row_id.clone());
        if !self.0.contains_key(&key) {
            let writes = if present(db, change).await? {
                Some(crate::history::load_writes(db, &change.table_name, &change.row_id).await?)
            } else {
                // History is never refreshed for an absent ticket.
                None
            };
            self.0.insert(key.clone(), writes);
        }
        let Some(writes) = &self.0[&key] else {
            return Ok(true);
        };
        let stamp = [change.physical_ms, change.logical];
        Ok(writes
            .iter()
            .filter(|other| other.id != change.change_id)
            .filter(|other| other.fields.iter().any(|field| change.fields.contains(field)))
            .all(|other| {
                other.knows(&change.mac_id, stamp) || knows(change, &other.mac, other.stamp)
            }))
    }

    /// Forget a released write so later candidates on the row see the
    /// journal as it now is.
    pub(super) fn released(&mut self, change: &Change) {
        if let Some(Some(writes)) = self
            .0
            .get_mut(&(change.table_name.clone(), change.row_id.clone()))
        {
            writes.retain(|write| write.id != change.change_id);
        }
    }
}

fn knows(change: &Change, mac: &str, stamp: [i64; 2]) -> bool {
    (change.mac_id == mac && stamp < [change.physical_ms, change.logical])
        || change.seen.get(mac).is_some_and(|seen| *seen >= stamp)
}

/// Whether the ticket the write feeds History for still exists.
async fn present(db: &impl ConnectionTrait, change: &Change) -> Result<bool, DbErr> {
    let ticket = if change.table_name == "worktracker_issue" {
        change.row_id.as_str()
    } else {
        change.row["task_id"].as_str().unwrap_or_default()
    };
    Ok(db
        .query_one_raw(sea_orm::Statement::from_sql_and_values(
            sea_orm::DbBackend::Sqlite,
            "SELECT 1 FROM worktracker_issue WHERE id = ?",
            [ticket.into()],
        ))
        .await?
        .is_some())
}
