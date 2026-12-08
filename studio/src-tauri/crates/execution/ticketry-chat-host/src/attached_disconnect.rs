//! Disconnect from the user's own T3 server (plan S6). The caller has
//! already made the D17 check.
//!
//! While the host is Ready, and within five seconds, this install's
//! `tk<tag>r<n>` entries are removed from the server's MCP settings; every
//! other entry, another install's included, is left alone. The record is
//! deleted whether or not that worked. No session is revoked: the spike
//! found that the root sign-in cannot revoke itself (`403
//! current_session_revoke_not_allowed`) and that chat-view session ids are
//! never returned, so the page asks the person to remove "Ticketry" under
//! Authorized clients.

use std::io;
use std::path::Path;
use std::time::Duration;

use sea_orm::{ConnectionTrait, DbBackend, Statement};
use serde_json::{json, Map, Value};

use crate::attached_auth_http::{read_descriptor, DescriptorRead};
use crate::attached_host::AttachedHost;
use crate::attached_server_record::delete_record;
use crate::chat_endpoint::ChatEndpoint;
use crate::host_status::ChatHostStatus;
use crate::rpc_connection::RpcConnection;
use crate::run_servers::{found_names, GET_SETTINGS};
use crate::settings_patch::UPDATE_SETTINGS;

const CLEANUP_LIMIT: Duration = Duration::from_secs(5);

/// What a Disconnect did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Disconnected {
    /// True when this install's run-server entries were removed from the
    /// server; false when the host was not Ready or the removal failed.
    pub removed_run_servers: bool,
}

/// Removes this install's entries (while Ready), then deletes the record and
/// polls, so the host reads Off.
pub async fn disconnect_attached_server(
    data_dir: &Path,
    host: Option<&AttachedHost>,
) -> io::Result<Disconnected> {
    let removed_run_servers = match host {
        Some(host) if host.status() == ChatHostStatus::Ready => {
            tokio::time::timeout(CLEANUP_LIMIT, remove_install_entries(host))
                .await
                .unwrap_or(false)
        }
        _ => false,
    };
    delete_record(data_dir)?;
    if let Some(host) = host {
        host.check_now();
    }
    Ok(Disconnected {
        removed_run_servers,
    })
}

/// Removes every `tk<tag>r<n>` entry in one settings patch, after the
/// descriptor answered with the record's environment (plan D20).
async fn remove_install_entries(host: &AttachedHost) -> bool {
    let Some(endpoint) = host.endpoint() else {
        return false;
    };
    match read_descriptor(endpoint.origin()).await {
        DescriptorRead::Answered(descriptor)
            if descriptor.environment_id == endpoint.environment_id() => {}
        _ => return false,
    }
    let Ok(connection) = RpcConnection::open(endpoint.origin(), &endpoint.bearer_token()).await
    else {
        return false;
    };
    let Ok(settings) = connection.call(GET_SETTINGS, json!({})).await else {
        return false;
    };
    let names: Vec<String> = found_names(&settings, &host.run_server_names())
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    if names.is_empty() {
        return true;
    }
    let removals: Map<String, Value> = names
        .iter()
        .map(|name| (name.clone(), Value::Null))
        .collect();
    if connection
        .call(UPDATE_SETTINGS, json!({"patch": {"mcpServers": removals}}))
        .await
        .is_err()
    {
        return false;
    }
    if let Some(store) = host.run_store() {
        for name in &names {
            let _ = store
                .execute_raw(Statement::from_sql_and_values(
                    DbBackend::Sqlite,
                    "UPDATE t3_run_servers SET removed_at = CURRENT_TIMESTAMP
                     WHERE server_name = ? AND removed_at IS NULL",
                    [name.clone().into()],
                ))
                .await;
        }
    }
    true
}

#[cfg(test)]
#[path = "attached_disconnect_tests.rs"]
mod tests;
