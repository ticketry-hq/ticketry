//! Receiver side of initial snapshot replacement. The sync applier's permit
//! keeps these classified model writes below the public write seam.

use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, DbErr, Statement, Value};

use crate::{
    apply::ApplyPermit,
    classification::{LINK_PRESENT, TABLES},
    JoinSnapshot,
};

pub(super) async fn validate(
    tx: &DatabaseTransaction,
    local: &str,
    peer: &str,
    snapshot: &JoinSnapshot,
) -> Result<(), DbErr> {
    if snapshot.source_mac != peer
        || snapshot.recipient_mac != local
        || peer == local
        || snapshot.protocol != crate::session::PROTOCOL
        || !valid_mac(peer)
        || !valid_mac(local)
        || uuid::Uuid::parse_str(&snapshot.offer_generation).is_err()
        || snapshot.through < 0
        || !valid_clock(snapshot.clock)
        || snapshot.migrations != crate::migration_ledger::applied(tx).await?
    {
        return Err(invalid());
    }
    if snapshot.rows.len()
        != TABLES
            .values()
            .filter(|table| !table.identity.is_empty())
            .count()
    {
        return Err(invalid());
    }
    for (name, rows) in &snapshot.rows {
        let table = TABLES
            .get(name.as_str())
            .filter(|table| !table.identity.is_empty())
            .ok_or_else(invalid)?;
        for row in rows {
            let fields = row.as_object().ok_or_else(invalid)?;
            let identity = table
                .identity
                .iter()
                .map(|key| row[*key].as_str().ok_or_else(invalid))
                .collect::<Result<Vec<_>, _>>()?;
            if fields.len() != table.fields.len()
                || !table.valid_identity(&identity, row)
                || !fields
                    .iter()
                    .all(|(key, value)| table.valid_value(key, value))
                || (name == "board_macs" && row["id"] == local)
                || (matches!(
                    name.as_str(),
                    "board_worktree_presence" | "board_module_folder_presence"
                ) && row["board_mac_id"] == local)
            {
                return Err(invalid());
            }
            crate::workspace_presence::validate_row(name, row)?;
        }
    }
    if snapshot.rows[crate::membership::TABLE]
        .iter()
        .any(|row| row["target_mac_id"] == local || row["target_mac_id"] == peer)
    {
        return Err(invalid());
    }
    if !snapshot.rows["board_macs"]
        .iter()
        .any(|row| row["id"] == peer)
    {
        return Err(invalid());
    }
    crate::journal_retention::validate_receipts(&snapshot.replay_receipts, &snapshot.journal)?;
    let mut previous = 0;
    for change in &snapshot.journal {
        if change.sequence <= previous
            || change.sequence > snapshot.through
            || change.mac_id == local
        {
            return Err(invalid());
        }
        crate::apply::validate(change)?;
        crate::workspace_presence::validate(change)?;
        crate::run_presence::validate(change)?;
        previous = change.sequence;
    }
    if snapshot
        .frontier
        .iter()
        .any(|(mac, stamp)| !valid_mac(mac) || !valid_clock(*stamp) || *stamp > snapshot.clock)
    {
        return Err(invalid());
    }
    if snapshot.reclaimed_cut.iter().any(|(mac, stamp)| {
        !valid_clock(*stamp) || snapshot.frontier.get(mac).is_none_or(|frontier| stamp >= frontier)
    }) {
        return Err(invalid());
    }
    for stamp in &snapshot.stamps {
        let table = TABLES.get(stamp.table.as_str()).ok_or_else(invalid)?;
        let clock = [stamp.physical, stamp.logical];
        if !valid_mac(&stamp.mac)
            || !valid_clock(clock)
            || clock > snapshot.clock
            || stamp.row.is_empty()
            || !(table.mutable_fields().any(|field| field == stamp.field)
                || table.is_link() && stamp.field == LINK_PRESENT
                || crate::sprint_start::valid_marker(&stamp.table, &stamp.row, &stamp.field))
        {
            return Err(invalid());
        }
    }
    Ok(())
}

pub(super) async fn restore(
    permit: &ApplyPermit<'_>,
    snapshot: &JoinSnapshot,
) -> Result<(), DbErr> {
    let tx = permit.transaction();
    let prior_workflows = super::workflow_policy::local_revisions(tx).await?;
    clear_old_board(tx).await?;
    crate::join_enrollment::record(tx, &snapshot.source_mac, &snapshot.offer_generation).await?;
    for (name, rows) in &snapshot.rows {
        let table = &TABLES[name.as_str()];
        for row in rows {
            super::classified_write::insert_snapshot_row(permit, table, row).await?;
        }
    }
    super::workflow_policy::advance_replaced_revisions(tx, prior_workflows).await?;
    for name in ["worktracker_issue_blocked_by", "worktracker_issue_labels"] {
        let table = &TABLES[name];
        for row in &snapshot.rows[name] {
            let identity = table
                .identity
                .iter()
                .map(|key| Value::from(row[*key].as_str().expect("validated row identity")))
                .collect::<Vec<_>>();
            super::classified_write::validate_link(tx, name, &identity).await?;
        }
    }
    crate::journal_retention::restore_receipts(tx, &snapshot.replay_receipts).await?;
    restore_causality(tx, snapshot).await
}

async fn clear_old_board(tx: &DatabaseTransaction) -> Result<(), DbErr> {
    // Local rows below depend on the old board's identities. Independent
    // installation settings, migration receipts, and sign-ins stay put.
    const BOARD_BOUND: &[&str] = &[
        "t3_cleanup_journal",
        "t3_thread_commands",
        "t3_run_servers",
        "agent_run_viewer_leases",
        "agent_terminal_sessions",
        "agent_executions",
        "terminal_cleanup_effects",
        "terminal_launch_requests",
        "terminal_launch_material",
        "launch_policy_effects",
        "launched_tasks",
        "runs_launch_effects",
        "merge_turns",
        "stage_pipeline_step_attempts",
        "stage_pipeline_runs",
        "automation_attempts",
        "graph_runs",
        "ticketry_launchpolicydecision",
        "ticketry_launchpolicyrejection",
        "runs_status_events",
        "runs_project_compaction_watermarks",
        "workspace_operations",
        "worktrees",
        "module_links",
        "design_documents",
        "ticketry_shiprecords",
        "worktracker_transitionoccurrence",
        "board_chat_move_receipts",
        "agent_runs",
        "board_number_bands",
        "board_number_grants",
        "board_number_local",
        "board_number_overflow_cursors",
        "board_number_ranges",
        "board_number_refill_requests",
        "board_number_refill_rotation",
        "board_number_remainders",
        "board_sync_changes",
        "board_sync_field_stamps",
        "board_sync_frontier",
        "board_sync_peers",
        "board_sync_peer_acks",
        "board_sync_join_pins",
        "board_sync_join_fences",
        "board_sync_join_enrollment",
        "board_sync_reclaimed_cut",
        "board_sync_retention_scan",
        "board_sync_replay_receipts",
        "board_sync_order_group",
    ];
    for table in BOARD_BOUND {
        tx.execute_unprepared(&format!("DELETE FROM \"{table}\""))
            .await?;
    }
    tx.execute_unprepared("DELETE FROM app_settings WHERE scope GLOB 'person:*'")
        .await?;
    for table in TABLES
        .values()
        .filter(|table| !table.identity.is_empty() && table.name != "app_settings")
    {
        tx.execute_unprepared(&format!("DELETE FROM \"{}\"", table.name))
            .await?;
    }
    Ok(())
}

async fn restore_causality(tx: &DatabaseTransaction, snapshot: &JoinSnapshot) -> Result<(), DbErr> {
    for change in &snapshot.journal {
        let text = |value: serde_json::Value| Value::from(value.to_string());
        exec(tx, "INSERT INTO board_sync_changes(sequence,change_id,mac_id,physical_ms,logical,table_name,row_id,fields,row_json,seen_json,present,author_json)
            VALUES(?,?,?,?,?,?,?,?,?,?,?,?)", [change.sequence.into(), change.change_id.clone().into(), change.mac_id.clone().into(),
            change.physical_ms.into(), change.logical.into(), change.table_name.clone().into(), change.row_id.clone().into(),
            text(serde_json::json!(change.fields)), text(change.row.clone()), text(serde_json::json!(change.seen)),
            change.present.into(), change.author.as_ref().map(|actor| serde_json::json!(actor).to_string()).into()]).await?;
    }
    for (mac, [physical, logical]) in &snapshot.frontier {
        exec(
            tx,
            "INSERT INTO board_sync_frontier(mac_id,physical_ms,logical) VALUES(?,?,?)",
            [mac.clone().into(), (*physical).into(), (*logical).into()],
        )
        .await?;
    }
    for (mac, [physical, logical]) in &snapshot.reclaimed_cut {
        exec(
            tx,
            "INSERT INTO board_sync_reclaimed_cut(mac_id,physical_ms,logical) VALUES(?,?,?)",
            [mac.as_str().into(), (*physical).into(), (*logical).into()],
        ).await?;
    }
    for stamp in &snapshot.stamps {
        exec(tx, "INSERT INTO board_sync_field_stamps(table_name,row_id,field,mac_id,physical_ms,logical) VALUES(?,?,?,?,?,?)",
            [stamp.table.clone().into(), stamp.row.clone().into(), stamp.field.clone().into(), stamp.mac.clone().into(),
                stamp.physical.into(), stamp.logical.into()]).await?;
    }
    tx.execute_unprepared("DELETE FROM sqlite_sequence WHERE name = 'board_sync_changes'")
        .await?;
    exec(
        tx,
        "INSERT INTO sqlite_sequence(name,seq) VALUES('board_sync_changes',?)",
        [snapshot.through.into()],
    )
    .await?;
    exec(
        tx,
        "INSERT INTO board_sync_peers(peer_id,received_through) VALUES(?,?)",
        [snapshot.source_mac.clone().into(), snapshot.through.into()],
    )
    .await?;
    exec(
        tx,
        "UPDATE board_sync_clock SET physical_ms=?,logical=? WHERE singleton=1",
        snapshot.clock.map(Value::from),
    )
    .await
}

async fn exec<const N: usize>(
    tx: &DatabaseTransaction,
    statement: &str,
    params: [Value; N],
) -> Result<(), DbErr> {
    tx.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        statement,
        params,
    ))
    .await?;
    Ok(())
}

fn valid_mac(id: &str) -> bool {
    uuid::Uuid::parse_str(id).is_ok()
}

fn valid_clock(clock: [i64; 2]) -> bool {
    clock[0] >= 0 && (0..i64::MAX).contains(&clock[1])
}

fn invalid() -> DbErr {
    DbErr::Custom("Invalid shared board snapshot".into())
}
