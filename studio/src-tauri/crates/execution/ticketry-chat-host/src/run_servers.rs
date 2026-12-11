//! The per-run T3 MCP servers (`ticketry-r<n>` on the built-in server,
//! `tk<tag>r<n>` on the user's own; [`RunServerNames`]): allocated in the launch
//! transaction, registered disabled environment-wide, switched on for one
//! thread by `thread.create`, and removed at cleanup.
//!
//! Names come from `t3_run_servers`' AUTOINCREMENT sequence and are never
//! handed out twice. Because T3's settings file can outlive Ticketry's
//! database, nothing is allocated until a reconcile has read T3's settings
//! and tombstoned every name found there, and every name a thread in T3's
//! store still switches on ([`NamesReconciled`]). The grant is
//! sent once, as a sensitive environment entry, and never stored or logged.

use std::sync::atomic::{AtomicBool, Ordering};

use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, DbErr, Statement};
use serde_json::{Map, Value, json};
use ticketry_launch::{McpServerSpec, RunHostError};
use ticketry_runs::{RunsPersistenceError, RunsPersistenceErrorCode};

use crate::launch_send::{pending, storage};
use crate::rpc_connection::{RpcConnection, RpcError};
use crate::run_grant::RunGrant;
use crate::run_server_names::RunServerNames;
use crate::settings_patch::UPDATE_SETTINGS;

pub(crate) const GET_SETTINGS: &str = "server.getSettings";
const AUTHORIZATION_VARIABLE: &str = "TICKETRY_MCP_AUTHORIZATION";

/// This host's naming scheme, and whether its names are reconciled: set
/// once a reconcile's tombstones commit; cleared at process start and when
/// the host stops being Ready. Allocation is refused while clear. The scheme
/// comes from the host's `HostAccess` variant and never changes.
#[derive(Debug, Default)]
pub(crate) struct NamesReconciled {
    reconciled: AtomicBool,
    scheme: RunServerNames,
}

impl NamesReconciled {
    pub(crate) fn new(scheme: RunServerNames) -> Self {
        Self {
            reconciled: AtomicBool::new(false),
            scheme,
        }
    }

    pub(crate) fn scheme(&self) -> &RunServerNames {
        &self.scheme
    }

    pub(crate) fn is_set(&self) -> bool {
        self.reconciled.load(Ordering::SeqCst)
    }

    pub(crate) fn set(&self) {
        self.reconciled.store(true, Ordering::SeqCst);
    }

    pub(crate) fn clear(&self) {
        self.reconciled.store(false, Ordering::SeqCst);
    }
}

/// A run's server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RunServer {
    pub(crate) name: String,
    pub(crate) agent_run_id: String,
}

/// What one reconcile did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Reconciled {
    pub(crate) tombstoned: usize,
    pub(crate) removed: usize,
    pub(crate) failed: usize,
}

fn statement(sql: &str, values: Vec<sea_orm::Value>) -> Statement {
    Statement::from_sql_and_values(DbBackend::Sqlite, sql, values)
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// Allocates the run's server name inside the launch transaction.
pub(crate) async fn allocate_in(
    transaction: &DatabaseTransaction,
    agent_run_id: &str,
    names: &NamesReconciled,
) -> Result<RunServer, RunsPersistenceError> {
    if !names.is_set() {
        return Err(RunsPersistenceError::new(
            RunsPersistenceErrorCode::ChatHostUnavailable,
            "The chat host has not reconciled its run servers yet.".to_owned(),
        ));
    }
    let failed = |error: DbErr| {
        RunsPersistenceError::new(RunsPersistenceErrorCode::Storage, error.to_string())
    };
    let seq: i64 = transaction
        .query_one_raw(statement(
            "INSERT INTO t3_run_servers (agent_run_id, server_name)
             VALUES (?, 'allocating:' || ?) RETURNING seq",
            vec![agent_run_id.into(), agent_run_id.into()],
        ))
        .await
        .map_err(failed)?
        .ok_or_else(|| failed(DbErr::RecordNotInserted))?
        .try_get("", "seq")
        .map_err(failed)?;
    let name = names.scheme().name(seq);
    transaction
        .execute_raw(statement(
            "UPDATE t3_run_servers SET server_name = ? WHERE seq = ?",
            vec![name.clone().into(), seq.into()],
        ))
        .await
        .map_err(failed)?;
    Ok(RunServer {
        name,
        agent_run_id: agent_run_id.to_owned(),
    })
}

/// The run's server name, if it has one.
pub(crate) async fn server_for_run<C: ConnectionTrait>(
    connection: &C,
    agent_run_id: &str,
) -> Result<Option<String>, DbErr> {
    match connection
        .query_one_raw(statement(
            "SELECT server_name FROM t3_run_servers WHERE agent_run_id = ?",
            vec![agent_run_id.into()],
        ))
        .await?
    {
        Some(row) => Ok(Some(row.try_get("", "server_name")?)),
        None => Ok(None),
    }
}

/// The settings patch that registers `name`, disabled, with `grant`.
pub(crate) fn registration(name: &str, spec: &McpServerSpec, grant: &str) -> Value {
    json!({"patch": {"mcpServers": {name: {
        "enabled": false,
        "transport": {
            "type": "stdio",
            "command": spec.command,
            "args": spec.args,
            "env": [{"name": AUTHORIZATION_VARIABLE, "value": grant, "sensitive": true}],
        },
    }}}})
}

fn rpc_error(error: RpcError) -> RunHostError {
    match error {
        RpcError::Rejected { tag, message } => RunHostError::Rejected {
            message: format!("{tag}: {message}"),
        },
        other => pending(other),
    }
}

/// Registers the run's server, disabled for every thread, then records it.
pub(crate) async fn register<C: ConnectionTrait>(
    connection: &RpcConnection,
    database: &C,
    name: &str,
    spec: &McpServerSpec,
    grant: &RunGrant,
) -> Result<(), RunHostError> {
    connection
        .call(
            UPDATE_SETTINGS,
            registration(name, spec, grant.expose_for_environment()),
        )
        .await
        .map_err(rpc_error)?;
    database
        .execute_raw(statement(
            "UPDATE t3_run_servers SET registered_at = ?, removed_at = NULL WHERE server_name = ?",
            vec![now().into(), name.into()],
        ))
        .await
        .map_err(storage)?;
    Ok(())
}

/// Removes the server from T3's settings, then records it.
pub(crate) async fn remove<C: ConnectionTrait>(
    connection: &RpcConnection,
    database: &C,
    name: &str,
) -> Result<(), RunHostError> {
    connection
        .call(
            UPDATE_SETTINGS,
            json!({"patch": {"mcpServers": {name: Value::Null}}}),
        )
        .await
        .map_err(rpc_error)?;
    database
        .execute_raw(statement(
            "UPDATE t3_run_servers SET removed_at = ? WHERE server_name = ?",
            vec![now().into(), name.into()],
        ))
        .await
        .map_err(storage)?;
    Ok(())
}

/// This scheme's names in a settings answer; every other entry is left alone.
pub(crate) fn found_names(settings: &Value, scheme: &RunServerNames) -> Vec<(String, i64)> {
    let servers = settings
        .get("mcpServers")
        .or_else(|| settings.pointer("/settings/mcpServers"))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_else(Map::new);
    servers
        .keys()
        .filter_map(|name| scheme.sequence_of(name).map(|seq| (name.clone(), seq)))
        .collect()
}

/// The run-server names the threads' `toolOverrides` name, switched on or
/// off (cleanup switches the run thread's off), from T3's shell snapshot.
/// Such a thread outlives its server's removal, so its name must never go to
/// a new run, which would adopt the thread as its child.
pub(crate) fn thread_names(
    threads: &[crate::shell_snapshot::ShellThread],
    scheme: &RunServerNames,
) -> Vec<String> {
    let mut names: Vec<String> = threads
        .iter()
        .flat_map(|thread| thread.named_servers.iter())
        .filter(|name| scheme.sequence_of(name).is_some())
        .cloned()
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Reads T3's settings first and the table second; tombstones every name
/// found that the table does not hold, and every one of `thread_names`, sets
/// `names`, then removes every found server the table does not know or whose
/// run has ended. A failed removal is retried on the next pass and never
/// holds the flag back.
pub(crate) async fn reconcile(
    connection: &RpcConnection,
    database: &sea_orm::DatabaseConnection,
    names: &NamesReconciled,
    thread_names: &[String],
    environment: Option<&str>,
) -> Result<Reconciled, RunHostError> {
    let settings = connection
        .call(GET_SETTINGS, json!({}))
        .await
        .map_err(rpc_error)?;
    let found = found_names(&settings, names.scheme());
    let mut reconciled = Reconciled::default();
    let transaction = sea_orm::TransactionTrait::begin(database)
        .await
        .map_err(storage)?;
    let mut stale = Vec::new();
    for (name, seq) in &found {
        let known = transaction
            .query_one_raw(statement(
                "SELECT s.agent_run_id, r.t3_environment_id,
                        s.agent_run_id IS NOT NULL AND (
                            r.ended_at IS NULL OR
                            (r.scope = 'board_move_pending' AND r.status = 'board_move_prepared')
                        ) AS retained
                 FROM t3_run_servers s LEFT JOIN agent_runs r ON r.id = s.agent_run_id
                 WHERE s.server_name = ?",
                vec![name.clone().into()],
            ))
            .await
            .map_err(storage)?;
        if let (Some(expected), Some(row)) = (environment, known.as_ref()) {
            let run: Option<String> = row.try_get("", "agent_run_id").map_err(storage)?;
            let owner: Option<String> = row.try_get("", "t3_environment_id").map_err(storage)?;
            if run.is_some() && owner.as_deref() != Some(expected) {
                continue;
            }
        }
        match known {
            Some(row) if row.try_get::<bool>("", "retained").map_err(storage)? => {}
            Some(_) => stale.push(name.clone()),
            None => {
                let inserted = transaction
                    .execute_raw(statement(
                        "INSERT OR IGNORE INTO t3_run_servers
                         (seq, agent_run_id, server_name, registered_at, tombstone)
                         VALUES (?, NULL, ?, ?, 1)",
                        vec![(*seq).into(), name.clone().into(), now().into()],
                    ))
                    .await
                    .map_err(storage)?;
                reconciled.tombstoned += inserted.rows_affected() as usize;
                stale.push(name.clone());
            }
        }
    }
    for name in thread_names {
        let Some(seq) = names.scheme().sequence_of(name) else {
            continue;
        };
        let inserted = transaction
            .execute_raw(statement(
                "INSERT OR IGNORE INTO t3_run_servers
                 (seq, agent_run_id, server_name, registered_at, tombstone)
                 VALUES (?, NULL, ?, ?, 1)",
                vec![seq.into(), name.clone().into(), now().into()],
            ))
            .await
            .map_err(storage)?;
        reconciled.tombstoned += inserted.rows_affected() as usize;
    }
    transaction.commit().await.map_err(storage)?;
    names.set();
    for name in stale {
        match remove(connection, database, &name).await {
            Ok(()) => reconciled.removed += 1,
            Err(error) => {
                reconciled.failed += 1;
                eprintln!("[chat-host] run server {name} was not removed: {error}");
            }
        }
    }
    Ok(reconciled)
}

/// A name attached to another or unidentified run cannot be cleaned here.
pub(crate) async fn belongs_to_other_environment(
    database: &sea_orm::DatabaseConnection,
    name: &str,
    environment: &str,
) -> Result<bool, DbErr> {
    Ok(database
        .query_one_raw(statement(
            "SELECT 1 FROM t3_run_servers s LEFT JOIN agent_runs r ON r.id = s.agent_run_id
         WHERE s.server_name = ? AND s.agent_run_id IS NOT NULL AND r.t3_environment_id IS NOT ?",
            vec![name.into(), environment.into()],
        ))
        .await?
        .is_some())
}

#[cfg(test)]
#[path = "run_servers_tests.rs"]
mod tests;
