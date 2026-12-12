mod classified_write;
mod domain_facts;
mod field_merge;
mod snapshot_install;
pub(crate) mod ticket_contents;
mod ticket_delete;
mod validation;
mod workflow_policy;
mod workflow_slots;

pub(crate) use validation::validate;
pub(crate) use workflow_policy::discard_legacy_stamps;

use std::collections::BTreeSet;

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, DbErr,
    SqliteTransactionMode, Statement, TransactionOptions, TransactionTrait,
};
use ticketry_runs::StatusEventRepository;

use crate::{change::Change, history};

/// Only this module can issue a permit, after capture suppression is active.
pub(crate) struct ApplyPermit<'a>(&'a DatabaseTransaction);

impl ApplyPermit<'_> {
    pub(crate) fn transaction(&self) -> &DatabaseTransaction {
        self.0
    }
}

/// Replace shared rows in a reserved join transaction. The caller checks live
/// work, saves a backup and installs the receiver's grant before committing.
/// The link already authenticated the peer identity.
pub async fn replace_board_in(
    transaction: &DatabaseTransaction,
    local_mac: &str,
    peer_mac: &str,
    snapshot: &crate::JoinSnapshot,
) -> Result<(), DbErr> {
    snapshot_install::validate(transaction, local_mac, peer_mac, snapshot).await?;
    crate::schema::initialize_clock_in(transaction, local_mac).await?;
    crate::identity::install(transaction).await?;
    crate::order::install(transaction).await?;
    crate::classification::verify(transaction).await?;
    transaction
        .execute_unprepared(
            "PRAGMA defer_foreign_keys = ON;
         UPDATE board_sync_clock SET applying = 1 WHERE singleton = 1",
        )
        .await?;
    snapshot_install::restore(&ApplyPermit(transaction), snapshot).await?;
    transaction
        .execute_unprepared("UPDATE board_sync_clock SET applying = 0 WHERE singleton = 1")
        .await?;
    Ok(())
}

pub(crate) async fn batch(
    database: &DatabaseConnection,
    events: &StatusEventRepository,
    peer: &str,
    accepts_remote_launches: bool,
    acknowledgement: crate::acknowledgement::Acknowledgement,
    provenance: Option<&crate::join_enrollment::JoinProvenance>,
    changes: &[Change],
) -> Result<(), DbErr> {
    let transaction = database
        .begin_with_options(TransactionOptions {
            sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
            ..Default::default()
        })
        .await?;
    let mac = ticketry_settings::local_board_mac_id(&transaction)
        .await?
        .ok_or_else(|| DbErr::Custom("Board capture is unavailable".into()))?;
    crate::membership::require_active(&transaction, &mac, peer).await?;
    crate::join_admission::admit(&transaction, &mac, peer, provenance).await?;
    transaction
        .execute_unprepared(
            "PRAGMA defer_foreign_keys = ON;
             UPDATE board_sync_clock SET applying = 1 WHERE singleton = 1",
        )
        .await?;
    let permit = ApplyPermit(&transaction);
    let mut affected = history::AffectedFields::new();
    let mut design_files = BTreeSet::new();
    let mut preferences = crate::apply_preferences::Changes::default();
    let mut runs = BTreeSet::new();
    ticketry_runs::mark_board_run_reachability_in(
        &transaction,
        events,
        peer,
        Some(accepts_remote_launches),
    )
    .await?;
    for change in changes {
        if !apply(&permit, events, change).await? {
            continue;
        }
        preferences.record(change);
        if change.table_name == crate::design_file_identity::TABLE {
            let ticket = change.row["task_id"]
                .as_str()
                .expect("validated board design ticket");
            let path = change.row["relative_path"]
                .as_str()
                .expect("validated board design path");
            design_files.insert((change.row_id.as_str(), ticket, path));
        }
        if change.table_name == crate::run_presence::TABLE {
            if let Some(id) = change.row["run_id"].as_str() {
                runs.insert((change.mac_id.as_str(), id));
            }
        }
        if change.table_name == "worktracker_issue" {
            crate::apply_work_item::record_received_state_move(&permit, change).await?;
            affected.entry(change.row_id.clone()).or_default().extend(
                change
                    .fields
                    .iter()
                    .filter(|field| history::records_field(field))
                    .cloned(),
            );
        }
    }
    history::refresh_settlements(&permit, events, affected).await?;
    for (file, ticket, path) in design_files {
        history::design_files::refresh(&permit, events, file, ticket, path).await?;
    }
    for (owner_mac, run_id) in runs {
        ticketry_runs::publish_board_run_in(&transaction, events, owner_mac, Some(run_id)).await?;
    }
    preferences.publish(&permit, events).await?;
    crate::acknowledgement::remember(&transaction, peer, acknowledgement).await?;
    crate::join_pin::release_if_enrolled(&transaction, peer, acknowledgement.received_through)
        .await?;
    crate::join_enrollment::complete_if_acknowledged(
        &transaction,
        &mac,
        peer,
        acknowledgement.received_through,
    )
    .await?;
    // An empty batch was read after its sender observed its head. A gap
    // through that head contains only reclaimed rows.
    let received = changes
        .last()
        .map_or(acknowledgement.drain_through, |last| last.sequence);
    transaction
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO board_sync_peers(peer_id, received_through) VALUES (?, ?)
             ON CONFLICT(peer_id) DO UPDATE SET received_through = MAX(received_through, excluded.received_through)",
            [peer.into(), received.into()],
        ))
        .await?;
    crate::acknowledgement::promote(&transaction, peer).await?;
    crate::join_pin::lapse_expired(&transaction).await?;
    if !ticketry_settings::has_departed(&transaction, &mac).await? {
        crate::journal_retention::compact(&transaction, &mac).await?;
    }
    transaction
        .execute_unprepared("UPDATE board_sync_clock SET applying = 0 WHERE singleton = 1")
        .await?;
    transaction.commit().await?;
    events.wake_committed();
    Ok(())
}

async fn apply(
    permit: &ApplyPermit<'_>,
    events: &StatusEventRepository,
    change: &Change,
) -> Result<bool, DbErr> {
    let table = validate(change)?;
    crate::workspace_presence::validate(change)?;
    crate::run_presence::validate(change)?;
    let transaction = permit.transaction();
    if !crate::journal_retention::admit_change(transaction, change).await? {
        return Ok(false);
    }
    // Local association and workspace facts are authored by their Mac. A
    // legitimate relay back to the owner was already recognized as a replay.
    let authored_mac = if table.owns_mac_association() {
        Some(change.row_id.as_str())
    } else if crate::workspace_presence::is_workspace_fact(change)
        || table.name == crate::run_presence::TABLE
    {
        Some(change.mac_id.as_str())
    } else {
        None
    };
    if let Some(authored_mac) = authored_mac {
        if ticketry_settings::local_board_mac_id(transaction)
            .await?
            .as_deref()
            == Some(authored_mac)
        {
            let error = if table.owns_mac_association() {
                "peer cannot assign this Board Mac"
            } else {
                "peer cannot publish facts for this Board Mac"
            };
            return Err(DbErr::Custom(error.into()));
        }
    }
    let mut ignore = false;
    let mut kept = Vec::new();
    for issue in ticket_contents::affected_issues(change) {
        let (obsolete, mut settlements) =
            ticket_delete::before_edit(permit, events, issue, change).await?;
        ignore |= obsolete;
        kept.append(&mut settlements);
    }
    if !ignore {
        match table.name {
            history::TABLE_NAME => history::adopt(permit, events, change).await?,
            "worktracker_issue" if !change.present => {
                kept = ticket_delete::apply(permit, events, change).await?;
            }
            "worktracker_issuetype" => {
                workflow_policy::apply_issue_type(permit, events, table, change).await?;
            }
            name if crate::identity::slot_columns(name).is_some() => {
                workflow_slots::apply(permit, events, table, change).await?;
            }
            _ => field_merge::apply_fields(permit, events, table, change).await?,
        }
    }
    for entry in kept {
        history::publish_kept(permit, events, &entry).await?;
    }
    // Receive before a subsequent local write: even a slow wall clock must
    // advance past every observed remote stamp, including a losing change.
    transaction.execute_raw(Statement::from_sql_and_values(DbBackend::Sqlite,
        "UPDATE board_sync_clock SET
            logical = CASE WHEN physical_ms < ? THEN ? WHEN physical_ms = ? THEN MAX(logical, ?) ELSE logical END,
            physical_ms = MAX(physical_ms, ?) WHERE singleton = 1",
        [change.physical_ms.into(), change.logical.into(), change.physical_ms.into(), change.logical.into(), change.physical_ms.into()],
    )).await?;
    transaction.execute_raw(Statement::from_sql_and_values(DbBackend::Sqlite,
        "INSERT INTO board_sync_changes(change_id, mac_id, physical_ms, logical, table_name, row_id, fields, row_json, seen_json, present, author_json) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        [change.change_id.clone().into(), change.mac_id.clone().into(), change.physical_ms.into(), change.logical.into(),
            table.name.into(), change.row_id.clone().into(), serde_json::to_string(&change.fields).unwrap().into(), change.row.to_string().into(), serde_json::json!(change.seen).to_string().into(), change.present.into(), change.author.as_ref().map(|author| serde_json::json!(author).to_string()).into()],
    )).await?;
    for (origin, [physical, logical]) in &change.seen {
        advance_frontier(transaction, origin, *physical, *logical).await?;
    }
    advance_frontier(
        transaction,
        &change.mac_id,
        change.physical_ms,
        change.logical,
    )
    .await?;
    Ok(true)
}

async fn advance_frontier(
    transaction: &DatabaseTransaction,
    origin: &str,
    physical: i64,
    logical: i64,
) -> Result<(), DbErr> {
    transaction.execute_raw(Statement::from_sql_and_values(DbBackend::Sqlite,
        "INSERT INTO board_sync_frontier(mac_id, physical_ms, logical) VALUES (?, ?, ?)
         ON CONFLICT(mac_id) DO UPDATE SET physical_ms = excluded.physical_ms, logical = excluded.logical
         WHERE (excluded.physical_ms, excluded.logical) > (physical_ms, logical)",
        [origin.into(), physical.into(), logical.into()],
    )).await?;
    Ok(())
}
