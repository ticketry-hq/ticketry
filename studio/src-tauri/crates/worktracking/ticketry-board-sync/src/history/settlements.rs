//! Derive the settled field values from the replicated authored journal.

use std::collections::{BTreeMap, BTreeSet};

use sea_orm::{prelude::DateTimeUtc, ConnectionTrait, DbBackend, DbErr, Statement};
use serde_json::{json, Value};
use ticketry_entities::TicketHistoryEntry;
use uuid::Uuid;

use crate::{apply::ApplyPermit, change::Author};

use super::{parse, required};

pub(crate) type AffectedFields = BTreeMap<String, BTreeSet<String>>;

pub(crate) struct Write {
    pub(crate) id: String,
    pub(crate) mac: String,
    pub(crate) stamp: [i64; 2],
    seen: BTreeMap<String, [i64; 2]>,
    pub(crate) fields: BTreeSet<String>,
    row: Value,
    author: Option<Author>,
}

impl Write {
    pub(crate) fn knows(&self, mac: &str, stamp: [i64; 2]) -> bool {
        (self.mac == mac && stamp < self.stamp)
            || self.seen.get(mac).is_some_and(|seen| *seen >= stamp)
    }
}

#[derive(Default)]
struct Episode<'a> {
    latest_by_mac: BTreeMap<&'a str, &'a Write>,
}

impl<'a> Episode<'a> {
    fn include(&mut self, write: &'a Write) {
        self.latest_by_mac
            .entry(&write.mac)
            .and_modify(|latest| {
                if latest.stamp < write.stamp {
                    *latest = write;
                }
            })
            .or_insert(write);
    }

    fn observed_by(&self, write: &Write) -> bool {
        self.latest_by_mac
            .values()
            .all(|previous| write.knows(&previous.mac, previous.stamp))
    }

    fn join(&mut self, other: Self) {
        for write in other.latest_by_mac.into_values() {
            self.include(write);
        }
    }

    fn entries(self, issue: &str, field: &str) -> Result<Vec<TicketHistoryEntry>, DbErr> {
        let mut heads: Vec<_> = self
            .latest_by_mac
            .values()
            .copied()
            .filter(|head| {
                !self
                    .latest_by_mac
                    .values()
                    .any(|other| other.knows(&head.mac, head.stamp))
            })
            .collect();
        heads.sort_by(|a, b| (a.stamp, &a.mac).cmp(&(b.stamp, &b.mac)));
        let Some(winner) = heads.pop() else {
            return Ok(Vec::new());
        };
        heads
            .into_iter()
            .filter(|head| head.row[field] != winner.row[field])
            .map(|loser| project_entry(issue, field, winner, loser))
            .collect()
    }
}

/// An episode is a connected component of incomparable writes. HLC order
/// extends causality, so a sorted incoming write can only join components it
/// has not fully observed. Using the entire durable journal keeps the result
/// independent of frame boundaries and reconnect order.
fn episodes<'a>(writes: &'a [Write], field: &str) -> Vec<Episode<'a>> {
    let mut episodes: Vec<Episode<'a>> = Vec::new();
    let mut observed = Episode::default();
    for write in writes.iter().filter(|write| write.fields.contains(field)) {
        let mut episode = Episode::default();
        if !observed.observed_by(write) {
            let mut index = episodes.len();
            while index > 0 {
                index -= 1;
                if !episodes[index].observed_by(write) {
                    episode.join(episodes.swap_remove(index));
                }
            }
        }
        episode.include(write);
        episodes.push(episode);
        observed.include(write);
    }
    episodes
}

pub(super) async fn project(
    permit: &ApplyPermit<'_>,
    issue: &str,
    fields: &BTreeSet<String>,
) -> Result<Vec<TicketHistoryEntry>, DbErr> {
    let writes = load_writes(permit.transaction(), "worktracker_issue", issue).await?;
    let mut entries = Vec::new();
    for field in fields {
        for episode in episodes(&writes, field) {
            entries.extend(episode.entries(issue, field)?);
        }
    }
    Ok(entries)
}

pub(super) async fn project_file(
    permit: &ApplyPermit<'_>,
    ticket: &ticketry_entities::issue::Model,
    file: &str,
    display_field: &str,
) -> Result<Vec<TicketHistoryEntry>, DbErr> {
    let mut writes = load_writes(permit.transaction(), crate::design_file_identity::TABLE, file).await?;
    for write in &mut writes {
        write.row["project_id"] = json!(ticket.project_id);
    }
    let field = "content_digest";
    let mut entries = Vec::new();
    for episode in episodes(&writes, field) {
        entries.extend(episode.entries(&ticket.id, field)?);
    }
    for entry in &mut entries {
        entry.field = display_field.to_owned();
    }
    Ok(entries)
}

/// Every held write to one row, in stamp order.
pub(crate) async fn load_writes(
    db: &impl ConnectionTrait,
    table: &str,
    row_id: &str,
) -> Result<Vec<Write>, DbErr> {
    let rows = db
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT change_id, mac_id, physical_ms, logical, seen_json, fields, row_json, author_json
             FROM board_sync_changes
             WHERE table_name = ? AND row_id = ? AND present = 1
             ORDER BY physical_ms, logical, mac_id, change_id",
            [table.into(), row_id.into()],
        ))
        .await?;
    rows.into_iter()
        .map(|row| {
            let author: Option<String> = row.try_get("", "author_json")?;
            Ok(Write {
                id: row.try_get("", "change_id")?,
                mac: row.try_get("", "mac_id")?,
                stamp: [row.try_get("", "physical_ms")?, row.try_get("", "logical")?],
                seen: parse(&row.try_get::<String>("", "seen_json")?)?,
                fields: parse(&row.try_get::<String>("", "fields")?)?,
                row: parse(&row.try_get::<String>("", "row_json")?)?,
                author: author.as_deref().map(parse).transpose()?,
            })
        })
        .collect()
}

fn project_entry(
    issue: &str,
    field: &str,
    winner: &Write,
    loser: &Write,
) -> Result<TicketHistoryEntry, DbErr> {
    let key = json!(["ticket-settlement", issue, field, winner.id, loser.id]);
    let recorded = DateTimeUtc::from_timestamp_millis(winner.stamp[0])
        .ok_or_else(|| DbErr::Custom("invalid settlement stamp time".into()))?;
    let winning_actor = winner.author.as_ref();
    let replaced_actor = loser.author.as_ref();
    Ok(TicketHistoryEntry {
        id: Uuid::new_v5(&Uuid::NAMESPACE_OID, key.to_string().as_bytes())
            .simple()
            .to_string(),
        issue_id: issue.to_owned(),
        project_id: required(&winner.row, "project_id")?,
        kind: "settlement".into(),
        occurred_at: recorded.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string(),
        field: field.to_owned(),
        winning_value: winner.row[field].clone(),
        replaced_value: loser.row[field].clone(),
        winning_mac_id: Some(winner.mac.clone()),
        replaced_mac_id: Some(loser.mac.clone()),
        winning_mac_name: winning_actor.map(|actor| actor.mac_name.clone()),
        replaced_mac_name: replaced_actor.map(|actor| actor.mac_name.clone()),
        winning_person_label: winning_actor.map(|actor| actor.person_name.clone()),
        replaced_person_label: replaced_actor.map(|actor| actor.person_name.clone()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_final_contender_keeps_its_provenance_against_the_same_winner() {
        let write = |mac: &str, stamp, name: &str, seen| Write {
            id: name.to_owned(),
            mac: mac.to_owned(),
            stamp: [stamp, 0],
            seen,
            fields: BTreeSet::from(["name".to_owned()]),
            row: json!({"project_id": "project", "name": name}),
            author: None,
        };
        let writes = [
            write("b", 1, "Early B", BTreeMap::new()),
            write("a", 2, "A", BTreeMap::new()),
            write("c", 3, "C", BTreeMap::new()),
            write(
                "b",
                4,
                "Final B",
                BTreeMap::from([("b".to_owned(), [1, 0])]),
            ),
        ];
        let components = episodes(&writes, "name");
        assert_eq!(components.len(), 1);
        let lines = components
            .into_iter()
            .next()
            .unwrap()
            .entries("ticket", "name")
            .unwrap();
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|line| line.winning_value == "Final B"));
        assert_eq!(lines[0].replaced_value, "A");
        assert_eq!(lines[1].replaced_value, "C");
    }
}
