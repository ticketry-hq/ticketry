//! One read of T3's shell snapshot: every thread's id, project and enabled
//! tool servers, archived threads included.
//!
//! `GET /api/orchestration/shell` with the bearer and
//! `x-t3-orchestration-protocol: 2`, sent without `omitIdleSubagents` or
//! `omitOlderSettled`, answers `{snapshotSequence, threads, archivedThreads,
//! projects, …}` (orchestrationV2.ts:2686-2706; the web client's read,
//! environmentHttp.ts:777). Only `threads` and `archivedThreads` are read;
//! an answer wrapped in `snapshot` is read the same way. There is no
//! subscription: the RPC client has no streaming reader for `subscribeShell`.

use std::time::Duration;

use serde_json::Value;

use crate::pin::{PROTOCOL_HEADER, T3_PIN};
use crate::secret::BearerToken;

const SHELL_TIMEOUT: Duration = Duration::from_secs(5);

/// One thread as the shell snapshot lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ShellThread {
    pub(crate) id: String,
    pub(crate) project_id: Option<String>,
    /// The MCP servers its `toolOverrides` switch on.
    pub(crate) enabled_servers: Vec<String>,
    /// Every MCP server its `toolOverrides` name, switched on or off.
    pub(crate) named_servers: Vec<String>,
    pub(crate) archived: bool,
}

/// The shell could not be read, or its answer could not be understood.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ShellUnreadable;

/// Every thread in the host's shell snapshot, archived ones included.
pub(crate) async fn fetch_shell(
    origin: &str,
    bearer: &BearerToken,
) -> Result<Vec<ShellThread>, ShellUnreadable> {
    let client = reqwest::Client::builder()
        .timeout(SHELL_TIMEOUT)
        .build()
        .map_err(|_| ShellUnreadable)?;
    let response = client
        .get(format!("{origin}/api/orchestration/shell"))
        .bearer_auth(bearer.expose_for_header())
        .header(PROTOCOL_HEADER, T3_PIN.protocol_text())
        .send()
        .await
        .map_err(|_| ShellUnreadable)?;
    if !response.status().is_success() {
        return Err(ShellUnreadable);
    }
    let body = response.bytes().await.map_err(|_| ShellUnreadable)?;
    shell_from_body(&body)
}

/// Parses one shell answer.
pub(crate) fn shell_from_body(body: &[u8]) -> Result<Vec<ShellThread>, ShellUnreadable> {
    let answer: Value = serde_json::from_slice(body).map_err(|_| ShellUnreadable)?;
    let shell = answer.get("snapshot").unwrap_or(&answer);
    let live = shell.get("threads").ok_or(ShellUnreadable)?;
    let mut threads = listed(live, false)?;
    if let Some(archived) = shell.get("archivedThreads") {
        threads.extend(listed(archived, true)?);
    }
    Ok(threads)
}

fn listed(list: &Value, archived: bool) -> Result<Vec<ShellThread>, ShellUnreadable> {
    list.as_array()
        .ok_or(ShellUnreadable)?
        .iter()
        .map(|thread| {
            let id = thread["id"].as_str().ok_or(ShellUnreadable)?.to_owned();
            let overrides = thread["toolOverrides"]["mcpServers"].as_object();
            let enabled_servers = overrides
                .into_iter()
                .flatten()
                .filter(|(_, enabled)| enabled.as_bool() == Some(true))
                .map(|(name, _)| name.clone())
                .collect();
            let named_servers = overrides
                .into_iter()
                .flatten()
                .map(|(name, _)| name.clone())
                .collect();
            Ok(ShellThread {
                id,
                project_id: thread["projectId"].as_str().map(str::to_owned),
                enabled_servers,
                named_servers,
                archived: archived || !thread["archivedAt"].is_null(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_answer_lists_live_and_archived_threads_with_their_servers() {
        let body = br#"{"schemaVersion":1,"snapshotSequence":431,
            "threads":[
              {"id":"thread-a","projectId":"p1","status":"running","archivedAt":null,
               "toolOverrides":{"mcpServers":{"ticketry-r1":true,"ticketry-r2":false}}},
              {"id":"mcp:child","projectId":"p1","status":"idle"}],
            "archivedThreads":[
              {"id":"thread-old","projectId":"p2","archivedAt":"2026-12-07T10:00:00.000Z",
               "toolOverrides":{"mcpServers":{"ticketry-r1":true}}}],
            "projects":[],"olderSettled":null}"#;
        let threads = shell_from_body(body).unwrap();
        assert_eq!(
            threads,
            [
                ShellThread {
                    id: "thread-a".into(),
                    project_id: Some("p1".into()),
                    enabled_servers: vec!["ticketry-r1".into()],
                    named_servers: vec!["ticketry-r1".into(), "ticketry-r2".into()],
                    archived: false,
                },
                ShellThread {
                    id: "mcp:child".into(),
                    project_id: Some("p1".into()),
                    enabled_servers: Vec::new(),
                    named_servers: Vec::new(),
                    archived: false,
                },
                ShellThread {
                    id: "thread-old".into(),
                    project_id: Some("p2".into()),
                    enabled_servers: vec!["ticketry-r1".into()],
                    named_servers: vec!["ticketry-r1".into()],
                    archived: true,
                },
            ]
        );
    }

    #[test]
    fn a_wrapped_answer_reads_the_same_and_garbage_is_unreadable() {
        let wrapped = br#"{"snapshot":{"threads":[{"id":"t"}]}}"#;
        assert_eq!(shell_from_body(wrapped).unwrap()[0].id, "t");
        assert_eq!(shell_from_body(b"{}"), Err(ShellUnreadable));
        assert_eq!(shell_from_body(b"not json"), Err(ShellUnreadable));
    }
}
